use hash_aggregation_engine::adaptive::{chunk_size, make_pools};
use hash_aggregation_engine::aggregate::{aggregate_parallel_profiled, aggregate_sequential};
use hash_aggregation_engine::data::{Distribution, generate_dataset};
use std::{fs, hint::black_box, time::Duration};

fn median(mut values: Vec<Duration>) -> f64 {
    values.sort_unstable();
    values[values.len() / 2].as_secs_f64() * 1000.0
}

fn main() {
    let pools = make_pools();
    let mut csv = String::from(
        "workload,n,groups,threads,chunk_size,partial_maps,partial_entries,aggregation_ms,merging_ms\n",
    );
    for (name, groups, skew) in [
        ("cal_low", 32, 0),
        ("cal_high", 50_000, 0),
        ("cal_skew80", 50_000, 80),
    ] {
        let n = 1_000_000;
        let distribution = if skew == 0 {
            Distribution::Uniform
        } else {
            Distribution::HeavyHitter {
                percent: skew,
                hot_key: 7,
            }
        };
        let records = generate_dataset(n, groups, distribution, 42);
        let expected = aggregate_sequential(&records);
        let size = chunk_size(n);
        for (p, pool) in &pools {
            let mut aggregation = Vec::new();
            let mut merging = Vec::new();
            let mut maps = 0;
            let mut entries = 0;
            for i in 0..9 {
                let (result, stats) = pool
                    .install(|| aggregate_parallel_profiled(black_box(records.as_slice()), size));
                assert_eq!(result, expected);
                if i >= 2 {
                    aggregation.push(stats.aggregation);
                    merging.push(stats.merging);
                    maps = stats.partial_maps;
                    entries = stats.partial_entries;
                }
            }
            csv.push_str(&format!(
                "{name},{n},{groups},{p},{size},{maps},{entries},{:.6},{:.6}\n",
                median(aggregation),
                median(merging)
            ));
        }
    }
    fs::create_dir_all("results").unwrap();
    fs::write("results/phases.csv", csv).unwrap();
    println!("Saved results/phases.csv (median of seven measured runs per configuration)");
}
