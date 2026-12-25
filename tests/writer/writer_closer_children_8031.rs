//! C2-W-088: the repair follows the owner's later direct text children (carve#8031).

use crate::written_source::written_as;
use carve::api::json::call;
use serde_json::{Value, json};

fn written(n: usize, sibling: &str, text: &str) -> String {
    let mut children = vec![
        json!({"type":"superscript","children":[{"type":"text","value":"^}"}]}),
        json!({"type":"text","value":"^}"}),
    ];
    for _ in 0..n {
        children.push(json!({"type":sibling,"children":[{"type":"text","value":"x"}]}));
        children.push(json!({"type":"text","value":text}));
    }
    write_children(&children)
}

fn write_children(children: &[Value]) -> String {
    let tree = json!({"astVersion":"3.0","type":"document","children":[{"type":"paragraph","children":[{"type":"superscript","children":children}]}]});
    let reply: Value =
        serde_json::from_str(&call(&json!({"call":"write","tree":tree}).to_string()))
            .expect("JSON reply");
    assert_eq!(reply["ok"]["diagnostics"], json!([]), "{reply}");
    reply["ok"]["output"].as_str().expect("output").to_string()
}

#[test]
fn opaque_sibling_does_not_locate_later_text_inside_its_bytes() {
    let children = vec![
        json!({"type":"superscript","children":[{"type":"text","value":"^}"}]}),
        json!({"type":"text","value":"^}"}),
        json!({"type":"code","value":"{^a^}^}"}),
        json!({"type":"text","value":"{^a^}^}"}),
        json!({"type":"text","value":"^}"}),
    ];
    let expected = "{^{^\\^}^}\\^}`{^a^}^}`\\{^a\\^}\\^}\\^}^}\n";
    assert_eq!(written_as(&write_children(&children), expected), expected);
}

#[test]
fn chain_crosses_direct_text_children() {
    for sibling in ["superscript", "emphasis"] {
        for n in [2, 8, 256] {
            let output = written(n, sibling, "^}");
            let escaped = output.matches("\\^}").count() + output.matches("\\^\\}").count();
            assert_eq!(escaped, n + 2, "{sibling}: {n}");
            if sibling == "superscript" {
                let expected = ["{^{^\\^}^}\\^}", &"{^x^}\\^}".repeat(n), "^}\n"].concat();
                assert_eq!(written_as(&output, &expected), expected);
            }
        }
    }
}

#[test]
fn chain_crosses_glued_nonopening_pairs() {
    for n in [2, 8, 64] {
        let expected = ["{^{^\\^}^}\\^}", &"{^x^}{^^}\\^}".repeat(n), "^}\n"].concat();
        let source = written(n, "superscript", "{^^}^}");
        assert_eq!(written_as(&source, &expected), expected);
    }
}
