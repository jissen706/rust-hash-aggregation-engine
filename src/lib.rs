//! Group sums use wrapping `i64` addition, matching atomic addition and
//! keeping results independent of how Rayon partitions and merges the input.

pub mod adaptive;
pub mod aggregate;
pub mod data;
pub mod dense;
pub mod hybrid;
