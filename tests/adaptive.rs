use hash_aggregation_engine::adaptive::{
    Strategy, aggregate_adaptive, choose, choose_available, features, load_rules, make_pools,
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

#[test]
fn selector_skips_unavailable_worker_counts() {
    let records = generate_dataset(100, 1, Distribution::Uniform, 42);
    let observed = features(&records, 1);
    let rules = load_rules(
        "n,groups,hot_fraction,strategy,threads\n100,1,1,hybrid,8\n200,1,1,seq_vector,1\n",
    );
    assert_eq!(choose_available(observed, &rules, &[]), rules[1].plan);
    assert_eq!(
        choose_available(observed, &rules[..1], &[]).strategy,
        Strategy::SeqHash
    );
    assert_eq!(
        aggregate_adaptive(&records, 1, &rules[..1], &[]),
        aggregate_sequential(&records)
    );
}
