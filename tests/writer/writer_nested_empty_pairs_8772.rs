//! carve#8772: a pair around a pair without content has no content either, and a pair that is left out takes its
//! attributes with it (C2-W-117).
use crate::tree_losses::{NODE, block, check, text};
use carve::api::Error;
use serde_json::{Value, json};

fn pair(kind: &str, content: &[Value]) -> Value {
    block(kind, &json!(content))
}

fn french(mut node: Value) -> Value {
    node["lang"] = json!("fr");
    node
}

fn empty() -> Value {
    pair("emphasis", &[text("")])
}

/// The paragraph `content` is written as `source`, with a lost node at each path below it.
fn written(content: &[Value], source: &str, losses: &[&str]) -> Result<(), Error> {
    let paths: Vec<_> = losses.iter().map(|at| format!("/0/{at}")).collect();
    let losses: Vec<_> = paths.iter().map(|at| (NODE, at.as_str())).collect();
    check(&[pair("paragraph", content)], source, &losses)
}

#[test]
fn a_pair_of_empty_pairs_is_left_out() -> Result<(), Error> {
    let bare = pair("emphasis", &[]);
    for inner in [
        vec![empty()],
        vec![bare.clone()],
        vec![empty(), bare],
        vec![pair("strike", &[empty()])],
        vec![pair("small_caps", &[empty()])],
        vec![french(empty())],
    ] {
        for kind in ["strong", "insert", "superscript", "highlight"] {
            let outer = pair(kind, &inner);
            written(&[text("a"), outer.clone(), text("b")], "ab\n", &["1"])?;
            written(&[text("a"), french(outer.clone())], "a\n", &["1"])?;
            written(&[outer], "\n", &["0"])?;
        }
    }
    written(
        &[pair("strong", &[text("x"), pair("strike", &[empty()])])],
        "*x*\n",
        &["0/1"],
    )
}

#[test]
fn the_attributes_of_an_empty_pair_go_with_it() -> Result<(), Error> {
    let x = pair("strong", &[text("x")]);
    written(
        &[pair("strong", &[text("x"), french(empty())])],
        "*x*\n",
        &["0/1"],
    )?;
    written(&[x.clone(), french(empty())], "*x*\n", &["1"])?;
    written(&[x, french(empty()), text("b")], "{*x*}b\n", &["1"])?;
    let mut classed = empty();
    classed["attrs"] = json!({"classes": ["k"]});
    written(&[text("a"), classed, text("b")], "ab\n", &["1"])
}

#[test]
fn other_leaves_hold_no_marks_of_empty_pairs() -> Result<(), Error> {
    let nested = pair("strong", &[empty()]);
    let heading = json!({"type": "heading", "level": 1, "children": [text("a"), nested]});
    check(&[heading], "= a\n", &[(NODE, "/0/1")])?;
    let caption = block("caption", &json!([pair("paragraph", &[nested])]));
    let quote = json!({"type": "block_quote", "children": [pair("paragraph", &[text("q")])], "caption": caption});
    let losses = [(NODE, "/0/caption"), (NODE, "/0/caption/0/0")];
    check(&[quote], "> q\n", &losses)
}
