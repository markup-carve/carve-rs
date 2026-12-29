//! `is_blank_body` answers for a body that opens with text what its scan answers.

use super::blank_scan::{is_blank_body, scan_blank_body};
use crate::view::V;
use serde_json::{Value, json};

const TEXTS: [&str; 14] = [
    "", " ", "\t", "a", " a", "\ta", "\n", "\na", " \na", "\r", "\ra", " \ra", "\r\na", "\u{a0}",
];

fn inlines() -> Vec<Value> {
    let mut out: Vec<Value> = (TEXTS.iter())
        .map(|value| json!({"type": "text", "value": value}))
        .collect();
    let wrapped: Vec<Value> = (out.iter())
        .flat_map(|text| {
            [
                json!({"type": "strong", "children": [text]}),
                json!({"type": "small_caps", "children": [text]}),
                json!({"type": "inline_extension", "name": "a.b", "children": [text]}),
            ]
        })
        .collect();
    out.extend(wrapped);
    out.push(json!({"type": "soft_break"}));
    out.push(json!({"type": "comment", "form": "braced", "value": ""}));
    out
}

/// The blocks that `inline` opens, each kind of block that a body may start with.
fn blocks(inline: &[Value]) -> Vec<Value> {
    let paragraph = json!({"type": "paragraph", "children": inline});
    let caption = json!({"type": "caption", "children": inline});
    vec![
        json!({"type": "paragraph", "children": inline, "attrs": {"id": "x"}}),
        json!({"type": "paragraph", "children": inline, "caption": caption}),
        json!({"type": "heading", "level": 1, "children": inline}),
        json!({"type": "section", "children": [paragraph]}),
        json!({"type": "block_extension", "name": "a.b", "children": [paragraph]}),
        paragraph,
    ]
}

fn assert_same(body: &Value) -> [bool; 2] {
    [false, true].map(|crs| {
        let node = V::Json(body);
        let scanned = scan_blank_body(node, crs);
        assert_eq!(is_blank_body(node, crs), scanned, "crs {crs}: {body}");
        scanned
    })
}

#[test]
fn a_body_that_opens_with_text_reads_as_its_scan() {
    let inlines = inlines();
    let (mut blank, mut filled) = (0, 0);
    let mut check = |body: &Value| {
        for scanned in assert_same(body) {
            *(if scanned { &mut blank } else { &mut filled }) += 1;
        }
    };
    let mut runs: Vec<Vec<Value>> = vec![vec![]];
    for first in &inlines {
        runs.push(vec![first.clone()]);
        for next in ["", "a", "\n", "\ra"] {
            let next = json!({"type": "text", "value": next});
            runs.push(vec![first.clone(), next]);
        }
    }
    for run in &runs {
        for kind in ["definition_term", "heading", "list_item"] {
            check(&json!({"type": kind, "children": run}));
        }
        for block in blocks(run) {
            for kind in ["list_item", "definition_description", "footnote"] {
                check(&json!({"type": kind, "children": [block]}));
                let behind = json!({"type": "paragraph", "children": []});
                check(&json!({"type": kind, "children": [behind, block]}));
            }
        }
    }
    assert!(blank > 1000 && filled > 1000, "{blank} blank, {filled} not");
}
