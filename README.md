# Adaptive Parallel GROUP BY Aggregation in Rust

An experimental in-memory grouped-summation operator, comparing six execution strategies across dataset size, group cardinality, skew, and worker count. Inspired by Daniel Xue and Ryan Marcus, *Global Hash Tables Strike Back! An Analysis of Parallel GROUP BY Aggregation* (PVLDB), especially the separation of ticketing and aggregate updates and the discussion of hybrid updates.

## Implementations

| Strategy | Aggregation state |
| --- | --- |
| Sequential hash | One standard `HashMap` |
| Parallel hash | Rayon fold/reduce over independent maps |
| Sequential vector | Dense direct-address vector |
| Shared atomic | Shared `AtomicI64` totals and atomic presence flags |
| Local vectors | One dense vector per explicit chunk, followed by reduction |
| Hybrid | Sample one frequent key; sum it privately per chunk; update other keys atomically |
| Adaptive selector | Select one of the six strategies and a worker count using the nearest calibration workload |

All return `HashMap<u32, i64>` and preserve present groups whose sum is zero. The dense strategies require bounded integer IDs in `0..groups`; the key-domain size is provided to the operator. The project does not implement concurrent ticketing, SQL parsing, or persistent storage.

## Reproduce

```bash
cargo test
cargo bench --bench aggregation -- --noplot
python3 scripts/analyze.py calibrate
AGG_PHASE=adaptive cargo bench --bench aggregation -- --noplot
cargo run --release --example profile
python3 scripts/analyze.py report
```

Install `matplotlib` in a Python virtual environment for PNG figures. See `results/workloads.csv`, `results/timings.csv`, `results/heldout.csv`, `results/phases.csv`, `results/summary.md`, and `results/figures/`. Keep `Cargo.lock` and record hardware and Rust version in `results/hardware.txt`.

## Methodology

Criterion 0.5 uses 15 samples, a 500 ms warmup, a 1 s target measurement window, and 10,000 bootstrap resamples. Report median runtime and its confidence interval. Inputs and reusable Rayon pools are constructed outside timed operations. All strategies materialize the same output type; allocation, aggregation, output construction, and result destruction are timed. Parallel strategies include dispatch into a configured pool with 1, 2, 4, or 8 workers (subject to hardware availability). Explicit-chunk strategies use approximately 16 chunks per dataset, held constant across worker counts; the original parallel hash implementation uses Rayon's automatic subdivision. Inputs have deterministic seeds and shuffled group IDs, with one designated heavy hitter in skewed workloads. A sequential reference checks the result of each plan before timing. This is a warm-cache repeated-query microbenchmark, not an end-to-end database query.

The adaptive selector learns the fastest measured plan for each of eight calibration workloads and evaluates on four different held-out workloads. It uses input length, known key-domain size, and maximum observed group frequency in a prefix sample of up to 1,024 shuffled records. Nearest-neighbor distance is the sum of absolute differences in log2 input size and log2 domain size, plus four times absolute difference in observed hot-key frequency. The distance weights, sample size, and hybrid threshold (20%) are fixed in advance. Calibration and pool creation are offline; feature extraction and selection are timed. No held-out timing is used to train the selector. The best measured fixed plan is a retrospective reference, not a usable online oracle.

The phase diagnostic uses an explicit-chunk parallel hash implementation and measures map construction and reduction separately, reporting medians of seven runs following two warmups. It counts partial maps and their entries; these counts are not a measurement of peak memory usage. It is not an exact timing decomposition of the original fused Rayon fold/reduce implementation.

## Results and discussion

See [measured results](results/summary.md) and [figures](results/figures/). Replace this paragraph with a short discussion of the observed crossover, cardinality, skew, scaling, hybrid effectiveness, and selector performance. Do not assert that a hypothesis is confirmed without supporting measurements.

## Limitations

Synthetic workloads, a known bounded key domain, one heavy hitter, a small number of calibration/held-out configurations, one machine, and no hardware counter measurements. Cache coherence and allocation costs are possible explanations, not proven causes without additional profiling. Prefix samples rely on shuffled inputs; real ordered or changing workloads could require different sampling. The selector needs recalibration on other hardware. This is a teaching-oriented exploration inspired by the paper, not a reproduction or a novel concurrent hash table.

## References

- [Xue & Marcus, Global Hash Tables Strike Back!](https://www.vldb.org/pvldb/vol19/p523-marcus.pdf)
- [DuckDB, Parallel Grouped Aggregation](https://duckdb.org/2022/03/07/aggregate-hashtable)
- [Rayon documentation](https://docs.rs/rayon/)
- [Criterion documentation](https://bheisler.github.io/criterion.rs/book/)