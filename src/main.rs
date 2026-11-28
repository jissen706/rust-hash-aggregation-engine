use hash_aggregation_engine::aggregate::{aggregate_parallel, aggregate_sequential};
use hash_aggregation_engine::data::Record;

fn main() {
    let records = vec![
        Record {
            group_id: 1,
            val: 20,
        },
        Record {
            group_id: 2,
            val: 10,
        },
        Record {
            group_id: 1,
            val: 30,
        },
    ];

    println!("Sequential: {:?}", aggregate_sequential(&records));
    println!("Parallel: {:?}", aggregate_parallel(&records));
}
