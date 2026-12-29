use super::compare::{reported_comment_closer, reported_comment_openers};
use super::*;

#[test]
fn comment_opener_split_across_text_nodes_keeps_one_kind() {
    for mark in ["#", "%"] {
        let values = [
            serde_json::json!({"type": "text", "value": "{"}),
            serde_json::json!({"type": "text", "value": mark}),
            serde_json::json!({"type": "soft_break"}),
            serde_json::json!({"type": "text", "value": format!("{mark}}}")}),
        ];
        let nodes: Vec<_> = values.iter().map(V::Json).collect();
        let pool = crate::Arena::new();
        let w = Writer::new(&pool, false);
        let blocks = kinds::KindBlocks::content(&w, &nodes, false);
        let [opener_value, _, _, closer_value] = &values;
        let opener = V::Json(opener_value);
        let closer = V::Json(closer_value);
        let reported = [(opener, 0), (closer, 0)];
        let openers = reported_comment_openers(&blocks, &reported);
        assert!(reported_comment_closer(&openers, 0, closer, 0));
    }
}
