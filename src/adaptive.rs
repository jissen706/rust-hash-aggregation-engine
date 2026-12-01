//! A small, offline-calibrated nearest-neighbor execution selector.
use crate::aggregate::{aggregate_parallel, aggregate_sequential};
use crate::data::Record;
use crate::dense::{aggregate_atomic, aggregate_parallel_vector, aggregate_sequential_vector};
use crate::hybrid::aggregate_hybrid;
use rayon::ThreadPool;
use std::collections::HashMap;

pub const SAMPLE_SIZE: usize = 1024;
pub const HOT_THRESHOLD: f64 = 0.20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    SeqHash,
    ParHash,
    SeqVector,
    Atomic,
    LocalVector,
    Hybrid,
}

impl Strategy {
    pub const ALL: [Self; 6] = [
        Self::SeqHash,
        Self::ParHash,
        Self::SeqVector,
        Self::Atomic,
        Self::LocalVector,
        Self::Hybrid,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::SeqHash => "seq_hash",
            Self::ParHash => "par_hash",
            Self::SeqVector => "seq_vector",
            Self::Atomic => "atomic",
            Self::LocalVector => "local_vector",
            Self::Hybrid => "hybrid",
        }
    }

    pub fn is_parallel(self) -> bool {
        !matches!(self, Self::SeqHash | Self::SeqVector)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub strategy: Strategy,
    pub threads: usize,
}

// Hold chunk granularity constant across thread counts for a given input size.
// At most 16 explicit chunks; the original fold/reduce hash strategy is automatic.
pub fn chunk_size(n: usize) -> usize {
    n.div_ceil(16).max(1)
}

pub fn execute(
    plan: Plan,
    records: &[Record],
    groups: u32,
    pools: &[(usize, ThreadPool)],
) -> HashMap<u32, i64> {
    let size = chunk_size(records.len());
    match plan.strategy {
        Strategy::SeqHash => aggregate_sequential(records),
        Strategy::SeqVector => aggregate_sequential_vector(records, groups),
        strategy => {
            let (_, pool) = pools
                .iter()
                .find(|(p, _)| *p == plan.threads)
                .expect("selected thread pool must exist");
            pool.install(|| match strategy {
                Strategy::ParHash => aggregate_parallel(records),
                Strategy::Atomic => aggregate_atomic(records, groups, size),
                Strategy::LocalVector => aggregate_parallel_vector(records, groups, size),
                Strategy::Hybrid => {
                    aggregate_hybrid(records, groups, size, SAMPLE_SIZE, HOT_THRESHOLD)
                }
                _ => unreachable!(),
            })
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Features {
    pub n: usize,
    pub groups: u32,
    pub hot_fraction: f64,
}

pub fn features(records: &[Record], groups: u32) -> Features {
    let sample_len = records.len().min(SAMPLE_SIZE);
    let mut counts = HashMap::<u32, usize>::new();
    for record in records.iter().take(sample_len) {
        *counts.entry(record.group_id).or_insert(0) += 1;
    }
    let hot_fraction = if sample_len == 0 {
        0.0
    } else {
        counts.values().copied().max().unwrap_or(0) as f64 / sample_len as f64
    };
    Features {
        n: records.len(),
        groups,
        hot_fraction,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Rule {
    pub features: Features,
    pub plan: Plan,
}

fn distance(a: Features, b: Features) -> f64 {
    // Scale size and domain logarithmically; assign a fixed weight to skew.
    // These weights are specified in advance, not tuned on the held-out results.
    ((a.n.max(1) as f64).log2() - (b.n.max(1) as f64).log2()).abs()
        + ((a.groups.max(1) as f64).log2() - (b.groups.max(1) as f64).log2()).abs()
        + 4.0 * (a.hot_fraction - b.hot_fraction).abs()
}

fn nearest_plan<'a>(input: Features, rules: impl Iterator<Item = &'a Rule>) -> Plan {
    rules
        .min_by(|a, b| distance(input, a.features).total_cmp(&distance(input, b.features)))
        .map(|rule| rule.plan)
        .unwrap_or(Plan {
            strategy: Strategy::SeqHash,
            threads: 1,
        })
}

pub fn choose(input: Features, rules: &[Rule]) -> Plan {
    nearest_plan(input, rules.iter())
}

/// Select the nearest calibrated plan that can run with the supplied pools.
pub fn choose_available(input: Features, rules: &[Rule], pools: &[(usize, ThreadPool)]) -> Plan {
    nearest_plan(
        input,
        rules.iter().filter(|rule| {
            !rule.plan.strategy.is_parallel()
                || pools
                    .iter()
                    .any(|(threads, _)| *threads == rule.plan.threads)
        }),
    )
}

pub fn aggregate_adaptive(
    records: &[Record],
    groups: u32,
    rules: &[Rule],
    pools: &[(usize, ThreadPool)],
) -> HashMap<u32, i64> {
    // Feature extraction and plan selection intentionally occur on every query.
    let plan = choose_available(features(records, groups), rules, pools);
    execute(plan, records, groups, pools)
}

/// Read the CSV emitted by scripts/analyze.py calibrate.
/// The training file contains numeric fields and fixed, unquoted strategy names.
pub fn load_rules(csv: &str) -> Vec<Rule> {
    let rules: Vec<_> = csv
        .lines()
        .skip(1)
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let fields: Vec<_> = line.trim().split(',').collect();
            assert_eq!(fields.len(), 5, "invalid selector CSV row");
            let strategy = Strategy::ALL
                .into_iter()
                .find(|s| s.name() == fields[3])
                .expect("unknown strategy");
            Rule {
                features: Features {
                    n: fields[0].parse().unwrap(),
                    groups: fields[1].parse().unwrap(),
                    hot_fraction: fields[2].parse().unwrap(),
                },
                plan: Plan {
                    strategy,
                    threads: fields[4].parse().unwrap(),
                },
            }
        })
        .collect();
    assert!(!rules.is_empty(), "calibration file is empty");
    rules
}

pub fn make_pools() -> Vec<(usize, ThreadPool)> {
    let available = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    [1, 2, 4, 8]
        .into_iter()
        .filter(|&p| p <= available)
        .map(|p| {
            (
                p,
                rayon::ThreadPoolBuilder::new()
                    .num_threads(p)
                    .build()
                    .unwrap(),
            )
        })
        .collect()
}
