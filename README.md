# Parallel GROUP BY Aggregation in Rust

For my final project, I built a small in-memory aggregation engine in Rust. I wanted to understand when parallel execution actually improves database performance and when the overhead of parallelism makes it slower. I was also interested in how databases adapt their execution strategies to different workloads after reading Daniel Xue and Ryan Marcus's paper, [*Global Hash Tables Strike Back!*](https://www.vldb.org/pvldb/vol19/p523-marcus.pdf).

The engine performs the equivalent of the following SQL query:

```sql
SELECT group_id, SUM(val)
FROM records
GROUP BY group_id;
```

Each record contains a `u32` group ID and an `i64` value. The input is a borrowed slice of records (`&[Record]`), and the output is a `HashMap<u32, i64>` containing the sum for each group. The project focuses on the aggregation operator of a database execution engine, rather than implementing a full database or SQL parser.

I initially planned to compare sequential and parallel hash aggregation, but extended the project to compare six aggregation strategies and an adaptive selector. I wanted to see how input size, cardinality (the number of distinct groups), data skew and thread count affect which strategy performs best.

## Running the project

From the root of the repository, with Cargo and a Rust toolchain that supports edition 2024:

```bash
cargo run --locked --quiet
cargo test --locked
```

The example in `src/main.rs` aggregates the records `(1, 20)`, `(2, 10)` and `(1, 30)`. The expected output is:

```text
Sequential: {1: 50, 2: 10}
Parallel: {1: 50, 2: 10}
```

The order of the keys may differ because a `HashMap` does not guarantee iteration order. The current test suite contains 21 tests (19 correctness tests and 2 adaptive selector tests). All should pass. The tests cover uniform and skewed datasets, reproducibility, empty inputs, single groups, unique keys, negative values, zero sums, integer overflow, multiple chunk sizes and adaptive selection, including unavailable worker counts.

## Implementation

### Aggregation strategies

| Strategy | How it works | Main tradeoff |
| --- | --- | --- |
| Sequential hash (`seq_hash`) | Iterates through the records and updates one hash map using the `entry` API. | Simple baseline, but every record requires hashing. |
| Parallel hash (`par_hash`) | Rayon builds independently owned partial hash maps using `fold` and combines them using `reduce`. | Avoids shared-map contention, but duplicates entries and adds merging costs. |
| Sequential vector (`seq_vector`) | Uses each group ID directly as an index into a vector of optional sums. | Avoids hashing during updates, but requires a bounded key domain. |
| Shared atomic (`atomic`) | Workers update a shared `Vec<AtomicI64>` using `fetch_add`. | Avoids duplicate aggregate vectors and merging, but workers can compete for the same cache lines. |
| Local vectors (`local_vector`) | Each chunk builds its own vector of sums. Partial vectors are merged by adding corresponding indices. | Avoids hashing and shared-update contention, but allocates and merges multiple full-sized vectors. |
| Hybrid (`hybrid`) | Detects a frequent key, accumulates its values locally within each chunk, and flushes the partial sum to a shared atomic vector. Other keys use atomic updates directly. | Reduces contention on a hot key without allocating full local vectors; requires sampling and an extra branch. |

The hash-based implementations support arbitrary `u32` keys. The vector-based implementations require a known key domain, with all IDs in `0..groups`. `groups` specifies the size of that domain, not necessarily the number of groups actually present. `Option<i64>` and separate atomic presence flags allow the engine to distinguish an absent group from a group whose sum is zero. All six strategies use wrapping `i64` addition so that overflow has consistent semantics regardless of how the work is split or merged.

### Hybrid aggregation

One issue discussed in Xue and Marcus's paper is the tradeoff between shared atomic updates and local aggregation. If a large percentage of records belong to one key (a heavy hitter), repeatedly updating the same atomic integer can become a bottleneck. On the other hand, creating a full local vector for each chunk can be expensive when there are many groups.

My approach was to sample the first 1,024 records and identify the most frequent key. If it accounts for at least 20% of the sample, each chunk maintains a private sum for that key and performs at most one atomic addition for it at the end of the chunk. All other keys are updated directly in the shared vector. If no key qualifies, the engine falls back to shared atomic aggregation. An inaccurate sample can affect performance, but it does not change the result.

### Adaptive selector

I also implemented a selector that chooses both an aggregation strategy and a worker count. It uses the fastest measured plan from each of eight calibration workloads. For a new workload, it extracts the number of records, the known group-domain size and the estimated hot-key frequency, then finds the closest calibration workload using a weighted distance between these features. Input size and domain size are compared on a logarithmic scale, and skew is given a weight of four.

The selector only considers plans that can run with the available thread pools, falling back to sequential hashing if none qualify. The selector is evaluated on four held-out workloads that were not used to choose the calibration plans.

### Dataset generation and profiling

The generator creates reproducible synthetic datasets with configurable size, group count, seed and distribution. It supports uniform data, a fixed 80% heavy hitter and a configurable heavy hitter with an arbitrary valid group ID. It validates that the requested distribution can represent all groups, generates values between -100 and 1,000, and shuffles the records. No external dataset is required.

The profiled hash aggregator builds all partial maps before merging them, allowing the two phases to be measured separately. It also records the number of partial maps and the total number of entries across them.

### Rust concepts and crates

I mainly used [Rayon](https://docs.rs/rayon/) to learn more about data parallelism. Instead of manually creating and joining threads, I used its reusable thread pools, parallel iterators, `fold`, `reduce`, `par_chunks` and `reduce_with`. The partial aggregation states are independently owned, while workers borrow the same input. `Send` and `Sync` are the Rust traits that allow these ownership transfers and shared references across threads.

The atomic implementations also introduced me to `AtomicI64`, `AtomicBool` and `Ordering::Relaxed`. Relaxed ordering is sufficient here because the updates need to be atomic, but the final values are only read after the parallel computation completes. I used `rand` for seeded data generation and [Criterion](https://bheisler.github.io/criterion.rs/book/) for statistical benchmarking.

## Experimental evaluation

The benchmarks were run on a 10-core Apple M5 with 24 GiB of RAM using Rust 1.98.1 in optimized builds. I tested 12 workloads with 1, 2, 4 and 8 workers for the four parallel strategies and one worker for the two sequential strategies. This resulted in 216 fixed-plan benchmark configurations and 4 adaptive configurations. The phase profiler evaluated another 12 configurations separately.

Criterion uses 15 measurement samples, a 500 ms warmup, a one-second target measurement time and 10,000 bootstrap resamples. Dataset generation and thread-pool initialization are outside the timed region. Aggregation, allocations, merging and constructing the result map are included. Each plan is checked against sequential hashing before it is timed. The explicit-chunk algorithms use 16 chunks for these workloads; parallel hashing with `fold` and `reduce` lets Rayon subdivide the input automatically.

### Fastest measured plan for each workload

The following are the median execution times from the saved Criterion results. Speedup is relative to sequential hash aggregation on the same workload.

| Workload | Rows | Groups | Skew | Fastest plan | Workers | Median (ms) | Speedup |
| --- | ---: | ---: | --- | --- | ---: | ---: | ---: |
| Calibration small | 10,000 | 32 | Uniform | Sequential vector | 1 | 0.005 | 7.85x |
| Calibration medium | 100,000 | 32 | Uniform | Local vectors | 4 | 0.028 | 13.68x |
| Low cardinality | 1,000,000 | 32 | Uniform | Local vectors | 4 | 0.147 | 27.67x |
| High cardinality | 1,000,000 | 50,000 | Uniform | Sequential vector | 1 | 1.482 | 4.03x |
| 20% heavy hitter | 1,000,000 | 50,000 | 20% | Sequential vector | 1 | 1.498 | 3.85x |
| 50% heavy hitter | 1,000,000 | 50,000 | 50% | Sequential vector | 1 | 1.866 | 2.95x |
| 80% heavy hitter | 1,000,000 | 50,000 | 80% | Hybrid | 8 | 1.791 | 2.86x |
| Unique keys | 100,000 | 100,000 | Uniform | Sequential hash | 1 | 1.401 | 1.00x |
| Held-out small | 30,000 | 64 | Uniform | Sequential vector | 1 | 0.014 | 8.68x |
| Held-out medium | 500,000 | 512 | Uniform | Local vectors | 4 | 0.078 | 25.26x |
| Held-out uniform | 750,000 | 30,000 | Uniform | Sequential vector | 1 | 1.054 | 3.71x |
| Held-out skew | 750,000 | 30,000 | 65% | Local vectors | 8 | 1.381 | 2.75x |

### 1. Dataset size, cardinality and parallelism

![Impact of dataset size on aggregation throughput](results/figures/size.png)

For small inputs, sequential vector aggregation was faster because there was not enough work to justify parallel overhead. With one million records and only 32 groups, four-worker local-vector aggregation took 0.147 ms compared to 4.065 ms for sequential hashing, a speedup of 27.67x. Sequential vector aggregation alone took 0.456 ms, so a large part of the improvement came from eliminating hashing rather than just adding threads.

Increasing the cardinality to 50,000 groups changed the results. The fastest parallel hash configuration took 11.269 ms compared to 5.970 ms for sequential hashing. Sequential vector aggregation was the fastest overall at 1.482 ms. This shows that adding threads is not always the best optimization, especially when intermediate aggregation states become expensive to construct and merge.

[Cardinality graph](results/figures/cardinality.png) | [Uniform thread scaling](results/figures/threads_cal_high.png)

### 2. Cost of merging partial hash maps

![Time spent building and merging partial hash maps](results/figures/phases.png)

For one million records and eight workers, the separate profiling implementation gave the following results:

| Workload | Partial entries across 16 maps | Build (ms) | Merge (ms) |
| --- | ---: | ---: | ---: |
| 32 groups, uniform | 512 | 0.809 | 0.015 |
| 50,000 groups, uniform | 579,490 | 3.057 | 3.954 |
| 50,000 groups, 80% skew | 182,143 | 1.545 | 2.385 |

With high cardinality, merging accounted for 56.4% of the combined median phase times. Skew reduced the total number of partial entries by approximately 69% because many records were condensed into the same group within each map. This helps explain why parallel hash aggregation performed better with highly skewed data than with uniform high-cardinality data. These are diagnostic measurements from the explicit-chunk implementation, not an exact breakdown of the original `fold`/`reduce` algorithm.

### 3. Skew and hybrid aggregation

![Impact of skew on aggregation throughput](results/figures/skew.png)

For one million records, 50,000 groups and eight workers:

| Hot-key frequency | Shared atomic (ms) | Hybrid (ms) | Local vectors (ms) | Hybrid speedup vs. atomic |
| --- | ---: | ---: | ---: | ---: |
| Uniform | 5.844 | 5.905 | 1.743 | 0.99x |
| 20% | 11.096 | 4.787 | 1.871 | 2.32x |
| 50% | 24.227 | 3.277 | 2.059 | 7.39x |
| 80% | 31.814 | 1.791 | 1.833 | 17.76x |

This was the result I found most interesting. As skew increased, shared atomic aggregation became slower while hybrid aggregation became faster. At 80% skew, the shared atomic version performs 800,000 atomic additions to the hot key, while the hybrid performs at most 16 (one per chunk). The hybrid was 17.76x faster than the shared atomic version with the same worker count, and about 1.51x faster than the fastest atomic configuration across all tested worker counts.

![Thread scaling with an 80 percent heavy hitter](results/figures/threads_cal_skew80.png)

Adding workers actually hurt the shared atomic version under heavy skew. The hybrid avoids much of that contention. However, the hybrid was only about 2.3% faster than eight-worker local vectors at 80% skew, and their confidence intervals overlap. The result supports the hybrid as a way to improve shared atomic aggregation under skew, not as a universally faster alternative to local aggregation.

### 4. Adaptive selector

![Adaptive selector evaluation on held-out workloads](results/figures/adaptive.png)

| Held-out workload | Selected plan | Best measured fixed plan | Adaptive (ms) | Best fixed (ms) |
| --- | --- | --- | ---: | ---: |
| Small | Sequential vector / 1 | Sequential vector / 1 | 0.018 | 0.014 |
| Medium | Local vectors / 4 | Local vectors / 4 | 0.105 | 0.078 |
| Uniform | Sequential vector / 1 | Sequential vector / 1 | 1.076 | 1.054 |
| 65% skew | Sequential vector / 1 | Local vectors / 8 | 1.507 | 1.381 |

The selector chose the fastest measured fixed plan on three of the four held-out workloads. The geometric mean of adaptive runtime divided by the fastest fixed runtime per workload was 1.189x, compared to 1.215x for always using local vectors with four workers (the best single fixed plan on this held-out set). The improvement is small, and the selector's sampling and decision costs are noticeable on small inputs. Four held-out workloads are not enough to establish that the selector generalizes well.

## Reproducing the experiments

The saved results are available in [results/](results/README.md), including all seven graphs, [timings and confidence intervals](results/timings.csv), [workload configurations](results/workloads.csv), [merge profiling](results/phases.csv), [adaptive evaluation](results/heldout.csv), [calibration rules](results/selector.csv), [raw Criterion JSON measurements](results/criterion_raw/) and [hardware information](results/hardware.txt).

The following commands regenerate the experiments from the current source. Run them from the repository root on macOS or Linux with Cargo and Python 3 installed. Matplotlib is used to generate the plots; the calibration and CSV reporting code otherwise uses Python's standard library.

```bash
# Set up the optional plotting dependency
python3 -m venv .venv
.venv/bin/python -m pip install matplotlib

# Verify correctness
cargo test --locked

# Benchmark the six fixed strategies
AGG_PHASE=fixed cargo bench --locked --bench aggregation -- --noplot

# Calibrate using only the eight calibration workloads
.venv/bin/python scripts/analyze.py calibrate

# Evaluate the selector on the four held-out workloads
AGG_PHASE=adaptive cargo bench --locked --bench aggregation -- --noplot

# Measure local aggregation and merging separately
cargo run --locked --release --example profile

# Export the results and regenerate the graphs
.venv/bin/python scripts/analyze.py report
```

Calibration uses seed 42 and the held-out datasets use seed 123. The benchmark creates pools of 1, 2, 4 and 8 workers where available. A smaller machine may therefore produce fewer configurations. Expect the calibration command to write eight rows to `results/selector.csv` (plus the header), the profiling command to write `results/phases.csv`, and the report command to produce `results/timings.csv`, `results/winners.csv`, `results/heldout.csv`, `results/summary.md` and the seven PNG figures. Criterion stores its raw measurements in `target/criterion/`; the repository also preserves the raw JSON from the saved run under `results/criterion_raw/`. Rerunning the benchmarks does not automatically replace that archived raw-data snapshot.

The numbers presented above are from the original saved run, before the final correctness changes for integer overflow and unavailable worker counts. The commands above can be used to benchmark the final code again. Exact timings and the fastest plans can vary depending on hardware and system conditions.

## Limitations and what I learned

The biggest limitation of the project is that the input keys have a known, dense integer domain. This allows the vector-based strategies to avoid the concurrent ticketing step discussed in the paper. I did not implement or evaluate a general-purpose concurrent hash table for arbitrary keys. I also tested only synthetic shuffled datasets, a single heavy hitter, a fixed chunking scheme and one machine. Cache contention is an explanation consistent with the measured runtime, but I did not collect hardware performance counters or measure peak memory usage.

One of my main takeaways was how much performance depends on the data structure and the way the workload is divided. Rayon made the parallel hash implementation relatively simple, but figuring out when it was actually useful was a more interesting problem than parallelizing the loop itself. I would like to explore concurrent ticketing, multiple hot keys, and a more extensive adaptive selection mechanism in the future.

## References

- Daniel Xue and Ryan Marcus, [Global Hash Tables Strike Back! An Analysis of Parallel GROUP BY Aggregation](https://www.vldb.org/pvldb/vol19/p523-marcus.pdf)
- [Parallel Grouped Aggregation in DuckDB](https://duckdb.org/2022/03/07/aggregate-hashtable)
- [Rayon documentation](https://docs.rs/rayon/)
- [Criterion.rs user guide](https://bheisler.github.io/criterion.rs/book/)
- [Rust atomic types and memory ordering](https://doc.rust-lang.org/std/sync/atomic/)
