use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use rand::{Rng, SeedableRng};

pub struct Record {
    pub group_id: u32,
    pub val: i64,
}

pub enum Distribution {
    Uniform,
    Skewed,
    HeavyHitter { percent: u8, hot_key: u32 },
}

pub fn generate_dataset(
    n: usize,
    group: u32,
    distribution: Distribution,
    seed: u64,
) -> Vec<Record> {
    let mut rng = StdRng::seed_from_u64(seed);

    let mut records = Vec::with_capacity(n);
    assert!(group > 0);
    assert!(group as usize <= n);

    match distribution {
        Distribution::Uniform => {
            for i in 0..n {
                let value: i64 = rng.random_range(-100..=1000);
                records.push(Record {
                    group_id: (i % group as usize) as u32,
                    val: value,
                })
            }
        }
        Distribution::Skewed => {
            let cutoff = if group == 1 { n } else { n * 4 / 5 };
            assert!(n - cutoff >= (group - 1) as usize);
            for _ in 0..cutoff {
                let value: i64 = rng.random_range(-100..=1000);

                records.push(Record {
                    group_id: 0,
                    val: value,
                })
            }
            for i in cutoff..n {
                let value: i64 = rng.random_range(-100..=1000);

                records.push(Record {
                    group_id: (i % (group - 1) as usize + 1) as u32,
                    val: value,
                })
            }
        }
        Distribution::HeavyHitter { percent, hot_key } => {
            assert!(percent <= 100);
            assert!(hot_key < group);

            let cutoff = if group == 1 {
                n
            } else {
                n * percent as usize / 100
            };

            assert!(cutoff > 0);
            assert!(n - cutoff >= (group - 1) as usize);

            for _ in 0..cutoff {
                let value: i64 = rng.random_range(-100..=1000);

                records.push(Record {
                    group_id: hot_key,
                    val: value,
                });
            }

            for i in 0..(n - cutoff) {
                let value: i64 = rng.random_range(-100..=1000);

                let mut key = (i % (group - 1) as usize) as u32;

                if key >= hot_key {
                    key += 1;
                }

                records.push(Record {
                    group_id: key,
                    val: value,
                });
            }
        }
    }

    records.shuffle(&mut rng);
    records
}
