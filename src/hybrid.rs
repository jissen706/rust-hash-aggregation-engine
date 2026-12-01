use crate::data::Record;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

pub fn detect_hot_key(records: &[Record], sample_size: usize, threshold: f64) -> Option<u32> {
    let sample_len = sample_size.min(records.len());
    if sample_len == 0 {
        return None;
    }

    let mut counts: HashMap<u32, usize> = HashMap::new();
    for record in records.iter().take(sample_size) {
        *counts.entry(record.group_id).or_insert(0) += 1;
    }

    let mut best_key = None;
    let mut best_count = 0;
    for (key, count) in counts {
        if count > best_count {
            best_key = Some(key);
            best_count = count;
        }
    }

    let frequency = best_count as f64 / sample_len as f64;
    if frequency >= threshold {
        best_key
    } else {
        None
    }
}

pub fn aggregate_hybrid(
    records: &[Record],
    groups: u32,
    chunk_size: usize,
    sample_size: usize,
    threshold: f64,
) -> HashMap<u32, i64> {
    let Some(hot_key) = detect_hot_key(records, sample_size, threshold) else {
        return crate::dense::aggregate_atomic(records, groups, chunk_size);
    };

    let totals: Vec<AtomicI64> = (0..groups).map(|_| AtomicI64::new(0)).collect();
    let seen: Vec<AtomicBool> = (0..groups).map(|_| AtomicBool::new(false)).collect();

    records.par_chunks(chunk_size).for_each(|chunk| {
        let mut hot_sum = 0_i64;
        let mut saw_hot = false;

        for record in chunk {
            if record.group_id == hot_key {
                hot_sum = hot_sum.wrapping_add(record.val);
                saw_hot = true;
            } else {
                let index = record.group_id as usize;
                totals[index].fetch_add(record.val, Ordering::Relaxed);
                seen[index].store(true, Ordering::Relaxed);
            }
        }

        if saw_hot {
            let index = hot_key as usize;
            totals[index].fetch_add(hot_sum, Ordering::Relaxed);
            seen[index].store(true, Ordering::Relaxed);
        }
    });

    let mut result = HashMap::new();
    for (index, total) in totals.iter().enumerate() {
        if seen[index].load(Ordering::Relaxed) {
            result.insert(index as u32, total.load(Ordering::Relaxed));
        }
    }
    result
}
