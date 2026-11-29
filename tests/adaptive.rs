use hash_aggregation_engine::adaptive::{
    Strategy, aggregate_adaptive, choose, features, load_rules, make_pools,
};
use hash_aggregation_engine::aggregate::aggregate_sequential;
use hash_aggregation_engine::data::{Distribution, generate_dataset};

#[test]
fn selector_uses_measured_plan_and_preserves_result() {
    let records = generate_dataset(1000, 10, Distribution::Uniform, 42);
    let observed = features(&records, 10);
    let rules = load_rules(&format!(
        "n,groups,hot_fraction,strategy,threads\n1000,10,{},seq_vector,1\n1000000,50000,0.8,hybrid,1\n",
        observed.hot_fraction
    ));
    assert_eq!(choose(observed, &rules).strategy, Strategy::SeqVector);
    let pools = make_pools();
    assert_eq!(
        aggregate_adaptive(&records, 10, &rules, &pools),
        aggregate_sequential(&records)
    );
    assert!(aggregate_adaptive(&[], 10, &rules, &pools).is_empty());
}
