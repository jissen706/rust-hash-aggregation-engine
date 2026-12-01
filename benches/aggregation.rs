use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};
use hash_aggregation_engine::adaptive::{
    Plan, Strategy, aggregate_adaptive, choose_available, chunk_size, execute, features,
    load_rules, make_pools,
};
use hash_aggregation_engine::aggregate::aggregate_sequential;
use hash_aggregation_engine::data::{Distribution, generate_dataset};
use std::{fs, hint::black_box, time::Duration};

#[derive(Clone, Copy)]
struct Workload {
    id: &'static str,
    set: &'static str,
    n: usize,
    groups: u32,
    skew: u8, // zero means uniform
    seed: u64,
}

const WORKLOADS: &[Workload] = &[
    Workload {
        id: "cal_small",
        set: "cal",
        n: 10_000,
        groups: 32,
        skew: 0,
        seed: 42,
    },
    Workload {
        id: "cal_medium",
        set: "cal",
        n: 100_000,
        groups: 32,
        skew: 0,
        seed: 42,
    },
    Workload {
        id: "cal_low",
        set: "cal",
        n: 1_000_000,
        groups: 32,
        skew: 0,
        seed: 42,
    },
    Workload {
        id: "cal_high",
        set: "cal",
        n: 1_000_000,
        groups: 50_000,
        skew: 0,
        seed: 42,
    },
    Workload {
        id: "cal_skew20",
        set: "cal",
        n: 1_000_000,
        groups: 50_000,
        skew: 20,
        seed: 42,
    },
    Workload {
        id: "cal_skew50",
        set: "cal",
        n: 1_000_000,
        groups: 50_000,
        skew: 50,
        seed: 42,
    },
    Workload {
        id: "cal_skew80",
        set: "cal",
        n: 1_000_000,
        groups: 50_000,
        skew: 80,
        seed: 42,
    },
    Workload {
        id: "cal_unique",
        set: "cal",
        n: 100_000,
        groups: 100_000,
        skew: 0,
        seed: 42,
    },
    Workload {
        id: "hold_small",
        set: "hold",
        n: 30_000,
        groups: 64,
        skew: 0,
        seed: 123,
    },
    Workload {
        id: "hold_medium",
        set: "hold",
        n: 500_000,
        groups: 512,
        skew: 0,
        seed: 123,
    },
    Workload {
        id: "hold_uniform",
        set: "hold",
        n: 750_000,
        groups: 30_000,
        skew: 0,
        seed: 123,
    },
    Workload {
        id: "hold_skew65",
        set: "hold",
        n: 750_000,
        groups: 30_000,
        skew: 65,
        seed: 123,
    },
];

fn benchmarks(c: &mut Criterion) {
    let mode = std::env::var("AGG_PHASE").unwrap_or_else(|_| "fixed".to_string());
    assert!(mode == "fixed" || mode == "adaptive");
    let pools = make_pools();
    let thread_list = pools
        .iter()
        .map(|(p, _)| p.to_string())
        .collect::<Vec<_>>()
        .join(";");
    let rules = if mode == "adaptive" {
        load_rules(&fs::read_to_string("results/selector.csv").expect("run calibration first"))
    } else {
        Vec::new()
    };
    fs::create_dir_all("results").unwrap();
    let mut manifest =
        String::from("workload,set,n,groups,skew_percent,seed,hot_fraction,chunk_size,threads\n");
    let mut selected = String::from("workload,strategy,threads\n");

    for w in WORKLOADS.iter().copied() {
        if mode == "adaptive" && w.set != "hold" {
            continue;
        }
        let distribution = if w.skew == 0 {
            Distribution::Uniform
        } else {
            Distribution::HeavyHitter {
                percent: w.skew,
                hot_key: 7,
            }
        };
        let records = generate_dataset(w.n, w.groups, distribution, w.seed);
        let observed = features(&records, w.groups);
        let expected = aggregate_sequential(&records);
        let mut group = c.benchmark_group(w.id);
        group.throughput(Throughput::Elements(w.n as u64));
        if mode == "fixed" {
            manifest.push_str(&format!(
                "{},{},{},{},{},{},{:.12},{},{}\n",
                w.id,
                w.set,
                w.n,
                w.groups,
                w.skew,
                w.seed,
                observed.hot_fraction,
                chunk_size(w.n),
                thread_list
            ));
            for strategy in Strategy::ALL {
                for &(threads, _) in &pools {
                    if !strategy.is_parallel() && threads != 1 {
                        continue;
                    }
                    let plan = Plan { strategy, threads };
                    assert_eq!(execute(plan, &records, w.groups, &pools), expected);
                    group.bench_function(BenchmarkId::new(strategy.name(), threads), |b| {
                        b.iter(|| {
                            black_box(execute(
                                plan,
                                black_box(records.as_slice()),
                                w.groups,
                                &pools,
                            ))
                        })
                    });
                }
            }
        } else {
            let plan = choose_available(observed, &rules, &pools);
            selected.push_str(&format!(
                "{},{},{}\n",
                w.id,
                plan.strategy.name(),
                plan.threads
            ));
            assert_eq!(
                aggregate_adaptive(&records, w.groups, &rules, &pools),
                expected
            );
            group.bench_function(BenchmarkId::new("adaptive", "selected"), |b| {
                b.iter(|| {
                    black_box(aggregate_adaptive(
                        black_box(records.as_slice()),
                        w.groups,
                        &rules,
                        &pools,
                    ))
                })
            });
        }
        group.finish();
    }
    if mode == "fixed" {
        fs::write("results/workloads.csv", manifest).unwrap();
    } else {
        fs::write("results/selected.csv", selected).unwrap();
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(15)
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(1))
        .nresamples(10_000);
    targets = benchmarks
}
criterion_main!(benches);
