# Parallel GROUP BY aggregation in Rust

The input is a vector of records. Each record has a group ID and a value. The goal is the same as `SELECT group_id, SUM(val) FROM records GROUP BY group_id` in SQL. We add up the values for each ID and return a `HashMap<u32, i64>`.

I built six ways to compute that sum to answer one question. When does splitting the work across threads actually help? On one million rows, the fastest version changed from four local-vector workers to a single sequential vector just by increasing the number of groups.

## Run the example

From the repo root, run the following with a Rust toolchain that supports the 2024 edition.

```sh
cargo run --locked --quiet
```

The example in [src/main.rs](src/main.rs) gives group 1 the values 20 and 30, and group 2 the value 10. Both implementations should print these totals. The order of the keys can change between lines or runs.

```text
Sequential: {1: 50, 2: 10}
Parallel: {1: 50, 2: 10}
```

## How the implementations work

| Strategy | How it computes the sum |
| --- | --- |
| Sequential hash (`seq_hash`) | Walk the records once and update one hash map. This is the reference used to check the other versions. |
| Parallel hash (`par_hash`) | Rayon splits the records. Each task builds its own map with `fold`, then `reduce` merges maps by adding totals for matching IDs. |
| Sequential vector (`seq_vector`) | Use the group ID as a vector index. Each slot holds the sum for that group if it appeared. |
| Shared atomic (`atomic`) | Workers add directly to a shared `AtomicI64` for each group. A separate flag records whether the group appeared, even if its values sum to zero. |
| Local vectors (`local_vector`) | Each chunk gets its own vector. After the workers finish adding records, they combine the vectors one slot at a time. |
| Hybrid (`hybrid`) | Sample the input for a frequent key. If one key makes up at least 20% of the sample, sum it locally and update its shared total once per chunk that contains it. Other keys use shared atomics. If no key qualifies, use the shared atomic version. |

All six keep groups whose total is zero and leave out groups that never appeared. The vector and atomic versions take the group count as an input and require IDs in `0..groups`. All versions use wrapping 64-bit addition so the sum is consistent even when an intermediate value overflows.

The **adaptive selector** picks a strategy and worker count. First we save the fastest measured plan for each of eight calibration workloads. For a new input, we look at its length, the group domain size, and the frequency of the most common ID in the first 1,024 records (or the whole input if it's smaller). We pick the closest calibration workload whose plan can run with the available workers. If none qualify, we use sequential hash.

## What the benchmarks showed

These are median times from the saved run on a 10-core Apple M5 with 24 GiB of memory, using Rust 1.98.1. Each row shows the fastest measured strategy and worker count for that input. [Full results](results/summary.md) · [Machine details](results/hardware.txt)

| Rows | Groups | Input | Fastest strategy | Workers | Median time |
| ---: | ---: | --- | --- | ---: | ---: |
| 10,000 | 32 | Uniform | Sequential vector | 1 | 0.005 ms |
| 100,000 | 32 | Uniform | Local vectors | 4 | 0.028 ms |
| 1,000,000 | 32 | Uniform | Local vectors | 4 | 0.147 ms |
| 1,000,000 | 50,000 | Uniform | Sequential vector | 1 | 1.482 ms |
| 1,000,000 | 50,000 | 80% of rows share one key | Hybrid | 8 | 1.791 ms |
| 100,000 | 100,000 | Every key appears once | Sequential hash | 1 | 1.401 ms |

**The number of groups changed where the work went.** With 32 groups, the local vectors had just 32 slots each to combine. The hash profiler shows how much a larger domain can add to the merge. On one million uniform rows with eight workers and 16 chunks, increasing the group count from 32 to 50,000 raised the total entries across the partial maps from 512 to 579,490. Median merge time went from 0.015 ms to 3.954 ms. The profiler times a separate chunked implementation so we can measure building and merging independently. [Phase measurements](results/phases.csv)

**The hybrid helped most when one key dominated.** On the 80% workload, shared atomics took 31.814 ms with eight workers. The hybrid took 1.791 ms with the same eight workers. Both process the same records, but the hybrid combines updates to the busiest counter within each chunk. [Timings and confidence intervals](results/timings.csv)

**The selector picked the fastest measured plan on three of four held-out workloads.** It missed on the 65% skew input, choosing a sequential vector. The whole adaptive run took 1.507 ms, compared with 1.381 ms for eight local-vector workers. Picking the right plan also has a cost on small inputs. On 30,000 rows it picked the winning sequential vector, but the adaptive run took 0.018 ms versus 0.014 ms for calling that plan directly. [Held-out results](results/heldout.csv) · [Figures](results/README.md)

## Reproduce the results

The datasets are generated locally. The generator uses seed 42 for calibration and 123 for held-out inputs, then shuffles the records. Run these commands in order from the repo root with Cargo and Python 3. The benchmark and reporting steps write results under `target/criterion/` and `results/`.

```sh
cargo test --locked
cargo bench --locked --bench aggregation -- --noplot
python3 scripts/analyze.py calibrate
AGG_PHASE=adaptive cargo bench --locked --bench aggregation -- --noplot
cargo run --locked --release --example profile
python3 scripts/analyze.py report
```

The first benchmark checks each plan against sequential hash before timing it. Criterion takes 15 samples per configuration, using pools of 1, 2, 4, or 8 workers where available. Dataset generation and pool setup happen before timing. The adaptive benchmark includes sampling the input, choosing the plan, and producing the result map.

Expect the tests to pass, calibration to write eight rules to `results/selector.csv`, and the final report to list all 12 workloads and the four held-out comparisons in `results/summary.md`. The profiling example writes separate build and merge times to `results/phases.csv`. To regenerate the PNG figures too, install Matplotlib in a Python virtual environment and run the report with that environment's Python.

The timings apply to repeated queries on one machine with synthetic, shuffled inputs. An ordered input could put a group at the start that is rare in the rest of the data, which would make the selector's sample misleading. Recalibrating on another machine can also change which plan wins.

## References

- [Daniel Xue and Ryan Marcus, *Global Hash Tables Strike Back! An Analysis of Parallel GROUP BY Aggregation*](https://www.vldb.org/pvldb/vol19/p523-marcus.pdf) inspired the comparison of local, shared, and hybrid updates.
- [DuckDB's parallel grouped aggregation](https://duckdb.org/2022/03/07/aggregate-hashtable)
- [Rayon documentation](https://docs.rs/rayon/) and [Criterion benchmarking guide](https://bheisler.github.io/criterion.rs/book/)
