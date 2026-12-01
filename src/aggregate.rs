use crate::data::Record;
use rayon::prelude::*;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub struct PhaseStats {
    pub aggregation: Duration,
    pub merging: Duration,
    pub partial_maps: usize,
    pub partial_entries: usize,
}

pub fn aggregate_sequential(records: &[Record]) -> HashMap<u32, i64> {
    let mut totals = HashMap::new();

    for record in records {
        let sum = totals.entry(record.group_id).or_insert(0_i64);
        *sum = sum.wrapping_add(record.val);
    }

    totals
}

pub fn aggregate_parallel(records: &[Record]) -> HashMap<u32, i64> {
    records
        .par_iter()
        .fold(HashMap::new, |mut local_map, record| {
            let sum = local_map.entry(record.group_id).or_insert(0_i64);
            *sum = sum.wrapping_add(record.val);
            local_map
        })
        .reduce(HashMap::new, merge_maps)
}

fn merge_maps(mut map_a: HashMap<u32, i64>, map_b: HashMap<u32, i64>) -> HashMap<u32, i64> {
    for (key, value) in map_b {
        let sum = map_a.entry(key).or_insert(0);
        *sum = sum.wrapping_add(value);
    }

    map_a
}

pub fn aggregate_parallel_profiled(
    records: &[Record],
    chunk_size: usize,
) -> (HashMap<u32, i64>, PhaseStats) {
    assert!(chunk_size > 0);

    // Phase 1: Construct independent partial hash maps.
    let start = Instant::now();

    let maps: Vec<HashMap<u32, i64>> = records
        .par_chunks(chunk_size)
        .map(aggregate_sequential)
        .collect();

    let aggregation = start.elapsed();

    let partial_maps = maps.len();
    let partial_entries = maps.iter().map(|map| map.len()).sum();

    // Phase 2: Merge partial hash maps in parallel.
    let start = Instant::now();

    let totals = maps.into_par_iter().reduce(HashMap::new, merge_maps);

    let merging = start.elapsed();

    let stats = PhaseStats {
        aggregation,
        merging,
        partial_maps,
        partial_entries,
    };

    (totals, stats)
}
