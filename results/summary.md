# Measured results

Criterion median time per invocation; milliseconds. Lower is better.

## Fastest fixed plan per workload

| Workload | Strategy | Threads | Median ms | Speedup vs sequential hash |
|---|---|---:|---:|---:|
| cal_small | seq_vector | 1 | 0.005 | 7.85x |
| cal_medium | local_vector | 4 | 0.028 | 13.68x |
| cal_low | local_vector | 4 | 0.147 | 27.67x |
| cal_high | seq_vector | 1 | 1.482 | 4.03x |
| cal_skew20 | seq_vector | 1 | 1.498 | 3.85x |
| cal_skew50 | seq_vector | 1 | 1.866 | 2.95x |
| cal_skew80 | hybrid | 8 | 1.791 | 2.86x |
| cal_unique | seq_hash | 1 | 1.401 | 1.00x |
| hold_small | seq_vector | 1 | 0.014 | 8.68x |
| hold_medium | local_vector | 4 | 0.078 | 25.26x |
| hold_uniform | seq_vector | 1 | 1.054 | 3.71x |
| hold_skew65 | local_vector | 8 | 1.381 | 2.75x |

## Held-out selector evaluation

| Workload | Selected plan | Adaptive ms | Best fixed plan | Best fixed ms | Adaptive / best fixed |
|---|---|---:|---|---:|---:|
| hold_small | seq_vector/1 | 0.018 | seq_vector/1 | 0.014 | 1.34x |
| hold_medium | local_vector/4 | 0.105 | local_vector/4 | 0.078 | 1.34x |
| hold_uniform | seq_vector/1 | 1.076 | seq_vector/1 | 1.054 | 1.02x |
| hold_skew65 | seq_vector/1 | 1.507 | local_vector/8 | 1.381 | 1.09x |

## Geometric mean of held-out runtime ratios to best measured fixed plan

| Plan | Ratio |
|---|---:|
| adaptive | 1.189x |
| local_vector/4 | 1.215x |
| seq_vector/1 | 1.298x |
| local_vector/8 | 1.319x |
| local_vector/2 | 1.544x |
| atomic/1 | 2.293x |
| local_vector/1 | 2.312x |
| hybrid/1 | 2.435x |
| seq_hash/1 | 6.879x |
| par_hash/4 | 10.831x |
| hybrid/4 | 11.106x |
| par_hash/2 | 11.307x |
| hybrid/8 | 11.832x |
| hybrid/2 | 13.017x |
| par_hash/8 | 13.269x |
| par_hash/1 | 13.420x |
| atomic/2 | 17.322x |
| atomic/4 | 18.315x |
| atomic/8 | 21.573x |

The best fixed plan is a retrospective reference, not a deployable oracle. Ratios below 1 can occur due to measurement noise. Adaptive timings include sampling and selection; differences from fixed timings are not a pure measurement of selector overhead.

## Diagnostic phase timings

| Workload | Threads | Partial maps | Partial entries | Build ms | Merge ms |
|---|---:|---:|---:|---:|---:|
| cal_low | 1 | 16 | 512 | 4.262 | 0.005 |
| cal_low | 2 | 16 | 512 | 2.013 | 0.011 |
| cal_low | 4 | 16 | 512 | 1.231 | 0.011 |
| cal_low | 8 | 16 | 512 | 0.809 | 0.015 |
| cal_high | 1 | 16 | 579490 | 15.240 | 5.180 |
| cal_high | 2 | 16 | 579490 | 7.833 | 6.471 |
| cal_high | 4 | 16 | 579490 | 3.972 | 4.851 |
| cal_high | 8 | 16 | 579490 | 3.057 | 3.954 |
| cal_skew80 | 1 | 16 | 182143 | 7.657 | 2.996 |
| cal_skew80 | 2 | 16 | 182143 | 3.945 | 3.782 |
| cal_skew80 | 4 | 16 | 182143 | 2.011 | 2.421 |
| cal_skew80 | 8 | 16 | 182143 | 1.544 | 2.385 |

Each phase is the median of seven repeated measurements. This is the explicit-chunk diagnostic implementation, not the original fused fold/reduce implementation.
