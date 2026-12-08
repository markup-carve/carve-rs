use super::probe_chain::batch_candidates_taken;
use super::*;

#[test]
fn across_closer_rejects_an_earlier_caret_pair_candidate() {
    let nodes = [
        serde_json::json!({"type":"text","value":"["}),
        serde_json::json!({"type":"text","value":"^["}),
        serde_json::json!({"type":"text","value":"["}),
    ];
    let candidates = [
        (V::Json(&nodes[0]), 0),
        (V::Json(&nodes[1]), 1),
        (V::Json(&nodes[2]), 0),
    ];
    let mut own = AddrSet::default();
    own.insert(id(V::Json(&nodes[1])));
    let across = Takes::Across {
        closer: 0,
        word: 0,
        own,
        mark: None,
        note: true,
    };
    assert!(!batch_candidates_taken(&across, &candidates, 2));
    assert!(batch_candidates_taken(&Takes::All, &candidates, 2));
}
