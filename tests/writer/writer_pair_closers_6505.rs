//! C2-W-069, C2-W-117 (carve-rs#6505): a pair keeps its braces where its content holds a mark before a brace.
use crate::tree_losses::{FIELD, NODE, block, check, comment, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::{Value, json};

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn cited(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn strong(nodes: &[Value]) -> Value {
    block("paragraph", &json!([block("strong", &json!(nodes))]))
}

/// The reader takes each mark here as part of another form, so it ends no pair.
#[test]
fn a_raw_mark_inside_another_form_leaves_the_braces() -> Result<(), Error> {
    for raw in [
        "{% *} %} z",
        "`*}` z",
        "{# *} #} z",
        "{#a b=\"*}\"}",
        "{*z*} z",
    ] {
        for before in ["", "b "] {
            let mut nodes = vec![text(before), cited(raw), code("y"), text("*a")];
            let lost = if before.is_empty() {
                nodes.remove(0)
            } else {
                json!(null)
            };
            let path = if lost.is_null() { "/0/0/1" } else { "/0/0/0" };
            let source = format!("{{*{before}{raw}`y`*a*}}\n");
            check(&[strong(&nodes)], &source, &[(NODE, path)])?;
            assert_eq!(
                Carve::new().format(&source, &FormatOptions::default())?,
                source
            );
        }
    }
    Ok(())
}

/// A bare pair would end at the mark of the raw value too, and lose the strong without a report.
#[test]
fn a_live_raw_mark_keeps_the_braces() -> Result<(), Error> {
    let nodes = [cited("z *} z"), code("y"), text("*a")];
    check(
        &[strong(&nodes)],
        "{*z *} z`y`\\*a*}\n",
        &[(NODE, "/0/0/0")],
    )
}

/// C2-W-059: the text behind the closer in a comment value.
#[test]
fn a_mark_that_a_comment_value_exposes_keeps_the_strong() -> Result<(), Error> {
    let exposed = comment("braced", "a%} `*}`");
    let tail = [code("y"), text("*a")];
    let first = [&[exposed.clone()], &tail[..]].concat();
    check(
        &[strong(&first)],
        "{*{% a%} `*}` %}`y`\\*a*}\n",
        &[(FIELD, "/0/0/0/value")],
    )?;
    let behind = [&[text("b"), exposed], &tail[..]].concat();
    check(
        &[strong(&behind)],
        "{*b{% a%} `*}` %}`y`\\*a*}\n",
        &[(FIELD, "/0/0/1/value")],
    )
}
