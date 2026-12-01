use crate::data::Record;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};

pub fn aggregate_sequential_vector(records: &[Record], groups: u32) -> HashMap<u32, i64> {
    let mut totals: Vec<Option<i64>> = vec![None; groups as usize];

    for record in records {
        let index = record.group_id as usize;
        let total = totals[index].get_or_insert(0);
        *total = total.wrapping_add(record.val);
    }

    let mut result = HashMap::new();
    for (index, value) in totals.into_iter().enumerate() {
        if let Some(sum) = value {
            result.insert(index as u32, sum);
        }
    }
    result
}

pub fn aggregate_atomic(records: &[Record], groups: u32, chunk_size: usize) -> HashMap<u32, i64> {
    let totals: Vec<AtomicI64> = (0..groups).map(|_| AtomicI64::new(0)).collect();

    let seen: Vec<AtomicBool> = (0..groups).map(|_| AtomicBool::new(false)).collect();

    records.par_chunks(chunk_size).for_each(|chunk| {
        for record in chunk {
            let index = record.group_id as usize;
            totals[index].fetch_add(record.val, Ordering::Relaxed);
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

pub fn aggregate_parallel_vector(
    records: &[Record],
    groups: u32,
    chunk_size: usize,
) -> HashMap<u32, i64> {
    let totals = records
        .par_chunks(chunk_size)
        .map(|chunk| {
            let mut local: Vec<Option<i64>> = vec![None; groups as usize];

            for record in chunk {
                let index = record.group_id as usize;
                let total = local[index].get_or_insert(0);
                *total = total.wrapping_add(record.val);
            }
            local
        })
        .reduce_with(|mut left, right| {
            for (index, value) in right.into_iter().enumerate() {
                if let Some(sum) = value {
                    let total = left[index].get_or_insert(0);
                    *total = total.wrapping_add(sum);
                }
            }
            left
        });

    let mut result = HashMap::new();
    if let Some(totals) = totals {
        for (index, value) in totals.into_iter().enumerate() {
            if let Some(sum) = value {
                result.insert(index as u32, sum);
            }
        }
    }
    result
}
