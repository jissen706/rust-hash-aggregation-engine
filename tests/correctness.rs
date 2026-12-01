use hash_aggregation_engine::aggregate::{aggregate_parallel, aggregate_sequential};
use hash_aggregation_engine::data::{Distribution, Record, generate_dataset};
use hash_aggregation_engine::dense::{
    aggregate_atomic, aggregate_parallel_vector, aggregate_sequential_vector,
};
use std::collections::HashMap;

use hash_aggregation_engine::hybrid::{aggregate_hybrid, detect_hot_key};

use hash_aggregation_engine::aggregate::aggregate_parallel_profiled;

fn count_groups(records: &[Record]) -> HashMap<u32, usize> {
    let mut counts = HashMap::new();

    for record in records {
        *counts.entry(record.group_id).or_insert(0) += 1;
    }

    counts
}

#[test]
fn test_uniform_distribution() {
    let records = generate_dataset(100, 5, Distribution::Uniform, 42);

    assert_eq!(
        count_groups(&records),
        HashMap::from([(0, 20), (1, 20), (2, 20), (3, 20), (4, 20)])
    );
}

#[test]
fn test_skewed_distribution() {
    let records = generate_dataset(100, 5, Distribution::Skewed, 42);

    assert_eq!(
        count_groups(&records),
        HashMap::from([(0, 80), (1, 5), (2, 5), (3, 5), (4, 5)])
    );
}

#[test]
fn test_single_group_distribution() {
    let records = generate_dataset(100, 1, Distribution::Skewed, 42);

    assert_eq!(count_groups(&records), HashMap::from([(0, 100)]));
}

#[test]
fn test_reproducibility() {
    let a = generate_dataset(1000, 10, Distribution::Uniform, 42);
    let b = generate_dataset(1000, 10, Distribution::Uniform, 42);

    assert_eq!(a.len(), b.len());

    for (x, y) in a.iter().zip(b.iter()) {
        assert_eq!(x.group_id, y.group_id);
        assert_eq!(x.val, y.val);
    }
}

#[test]
fn test_basic_aggregation() {
    let records = vec![
        Record {
            group_id: 1,
            val: 20,
        },
        Record {
            group_id: 2,
            val: 10,
        },
        Record {
            group_id: 1,
            val: 30,
        },
        Record {
            group_id: 3,
            val: 15,
        },
        Record {
            group_id: 2,
            val: 25,
        },
        Record {
            group_id: 1,
            val: -10,
        },
    ];

    let expected = HashMap::from([(1, 40), (2, 35), (3, 15)]);

    assert_eq!(aggregate_sequential(&records), expected);
    assert_eq!(aggregate_parallel(&records), expected);
}

#[test]
fn test_empty_input() {
    assert_eq!(aggregate_sequential(&[]), HashMap::new());
    assert_eq!(aggregate_parallel(&[]), HashMap::new());
}

#[test]
fn test_negative_and_zero_values() {
    let records = vec![
        Record {
            group_id: 0,
            val: -20,
        },
        Record {
            group_id: 0,
            val: -30,
        },
        Record {
            group_id: 1,
            val: 10,
        },
        Record {
            group_id: 1,
            val: -10,
        },
    ];

    let expected = HashMap::from([(0, -50), (1, 0)]);

    assert_eq!(aggregate_sequential(&records), expected);
    assert_eq!(aggregate_parallel(&records), expected);
}

#[test]
fn test_parallel_uniform() {
    let records = generate_dataset(100_000, 100, Distribution::Uniform, 42);

    assert_eq!(aggregate_sequential(&records), aggregate_parallel(&records));
}

#[test]
fn test_parallel_skewed() {
    let records = generate_dataset(100_000, 100, Distribution::Skewed, 42);

    assert_eq!(aggregate_sequential(&records), aggregate_parallel(&records));
}

#[test]
fn test_parallel_high_cardinality() {
    let records = generate_dataset(100_000, 100_000, Distribution::Uniform, 42);

    assert_eq!(aggregate_sequential(&records), aggregate_parallel(&records));
}

fn verify_all_strategies(records: &[Record], groups: u32) {
    let expected = aggregate_sequential(records);

    assert_eq!(aggregate_parallel(records), expected);
    assert_eq!(aggregate_sequential_vector(records, groups), expected);

    for chunk_size in [1, 64, 1024] {
        assert_eq!(aggregate_atomic(records, groups, chunk_size), expected);

        assert_eq!(
            aggregate_parallel_vector(records, groups, chunk_size),
            expected
        );

        assert_eq!(
            aggregate_hybrid(records, groups, chunk_size, 1000, 0.2),
            expected
        );

        assert_eq!(aggregate_parallel_profiled(records, chunk_size).0, expected);
    }
}

#[test]
fn test_all_strategies_agree_at_integer_limits() {
    let mut records = vec![
        Record {
            group_id: 0,
            val: i64::MAX,
        },
        Record {
            group_id: 0,
            val: 1,
        },
    ];
    assert_eq!(aggregate_sequential(&records)[&0], i64::MIN);
    verify_all_strategies(&records, 1);

    records.push(Record {
        group_id: 0,
        val: -1,
    });
    assert_eq!(aggregate_sequential(&records)[&0], i64::MAX);
    verify_all_strategies(&records, 1);
}

#[test]
fn test_all_strategies_uniform() {
    let records = generate_dataset(10_000, 32, Distribution::Uniform, 42);

    verify_all_strategies(&records, 32);
}

#[test]
fn test_all_strategies_skewed() {
    let records = generate_dataset(10_000, 100, Distribution::Skewed, 42);

    verify_all_strategies(&records, 100);
}

#[test]
fn test_all_strategies_heavy_hitter() {
    let records = generate_dataset(
        10_000,
        100,
        Distribution::HeavyHitter {
            percent: 80,
            hot_key: 42,
        },
        42,
    );

    let counts = count_groups(&records);

    assert_eq!(counts.len(), 100);
    assert_eq!(counts.get(&42), Some(&8000));

    verify_all_strategies(&records, 100);
}

#[test]
fn test_all_strategies_empty() {
    verify_all_strategies(&[], 10);
}

#[test]
fn test_all_strategies_single_group() {
    let records = generate_dataset(1000, 1, Distribution::Skewed, 42);

    verify_all_strategies(&records, 1);
}

#[test]
fn test_absent_groups_and_zero_sums() {
    let records = vec![
        Record {
            group_id: 0,
            val: 10,
        },
        Record {
            group_id: 0,
            val: -10,
        },
        Record {
            group_id: 3,
            val: -20,
        },
        Record {
            group_id: 5,
            val: 0,
        },
    ];

    assert_eq!(
        aggregate_sequential(&records),
        HashMap::from([(0, 0), (3, -20), (5, 0)])
    );

    verify_all_strategies(&records, 10);
}

#[test]
fn test_hot_key_detection() {
    let records = generate_dataset(
        1000,
        10,
        Distribution::HeavyHitter {
            percent: 80,
            hot_key: 7,
        },
        42,
    );

    assert_eq!(detect_hot_key(&records, 1000, 0.5), Some(7));
    assert_eq!(detect_hot_key(&records, 1000, 0.9), None);
    assert_eq!(detect_hot_key(&records, 0, 0.5), None);
    assert_eq!(detect_hot_key(&[], 1000, 0.5), None);
}

#[test]
fn test_hybrid_atomic_fallback() {
    let records = generate_dataset(1000, 100, Distribution::Uniform, 42);

    assert_eq!(detect_hot_key(&records, 1000, 0.5), None);

    assert_eq!(
        aggregate_hybrid(&records, 100, 64, 1000, 0.5),
        aggregate_atomic(&records, 100, 64)
    );
}
