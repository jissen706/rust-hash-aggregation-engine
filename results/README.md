# Experimental Results

## Raw Data

| Dataset | Description |
|---|---|
| [Timings](timings.csv) | All benchmark measurements and statistical estimates |
| [Workloads](workloads.csv) | Experimental workload configurations |
| [Winners](winners.csv) | Fastest measured configuration per workload |
| [Phase profiling](phases.csv) | Aggregation time, merging time and partial entries |
| [Held-out evaluation](heldout.csv) | Adaptive selector performance |
| [Selected strategies](selected.csv) | Strategies selected for held-out workloads |
| [Calibration data](selector.csv) | Measured plans used to calibrate the selector |
| [Hardware](hardware.txt) | Experimental environment |
| [Raw Criterion measurements](criterion_raw/) | Individual benchmark samples and estimates |

## 1. Impact of Dataset Size

![Dataset Size](figures/size.png)

## 2. Impact of Cardinality

![Cardinality](figures/cardinality.png)

## 3. Impact of Data Skew

![Skew](figures/skew.png)

## 4. Thread Scaling — High Cardinality

![Thread Scaling](figures/threads_cal_high.png)

## 5. Thread Scaling — 80% Heavy Hitter

![Thread Scaling with Skew](figures/threads_cal_skew80.png)

## 6. Aggregation and Merging Overhead

![Phase Profiling](figures/phases.png)

## 7. Adaptive Strategy Selection

![Adaptive Selection](figures/adaptive.png)

