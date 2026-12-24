use super::*;
use serde_json::{Value, json};

/// carve#8023: one more round per repetition makes the characters the repairs parse grow with the square of the chain.
#[test]
fn a_closer_chain_takes_linear_repair_work() {
    let work = |chain: &str| {
        let text = |value: &str| json!({"type": "text", "value": value});
        let tree: Value = json!({"astVersion": "3.0", "type": "document", "children": [
            {"type": "paragraph", "children": [{"type": "superscript", "children": [
                {"type": "superscript", "children": [text("^}")]},
                text(chain),
            ]}]},
        ]});
        let pool = Pool::new();
        let mut w = Writer::new(&pool, false);
        write_document(&mut w, V::Json(&tree));
        w.work_chars
    };
    for unit in ["^}x{^^}", "^}{^x^}", "^}x{__}"] {
        let (short, long) = (work(&unit.repeat(64)), work(&unit.repeat(256)));
        assert!(short > 0, "{unit}");
        assert!(long < short * 5, "{unit}: {short} and {long} characters");
    }
}
