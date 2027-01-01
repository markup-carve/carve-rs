//! C2-W-069 (carve-rs#6505): a form that a raw value opens can end in the spelling of a later node, so the pair around
//! both takes the form in which the reader holds its whole content.
use crate::tree_losses::{NODE, block, check, text};
use carve::api::Error;
use serde_json::{Value, json};

fn cited(raw: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "citation_group", "raw": raw, "children": [citation]})
}

fn strong(nodes: &[Value]) -> Value {
    block("paragraph", &json!([block("strong", &json!(nodes))]))
}

/// C2-I-057: a run of marks before a brace is text in a bare pair and ends a braced one.
#[test]
fn a_run_of_a_text_and_a_raw_value_leaves_the_pair_bare() -> Result<(), Error> {
    check(
        &[strong(&[text("x**"), cited("*}"), text("*a")])],
        "*x\\***}\\*a*\n",
        &[(NODE, "/0/0/1")],
    )
}

#[test]
fn a_backtick_in_a_ruby_ends_the_code_span_of_a_raw_value() -> Result<(), Error> {
    let ruby = json!({"type": "ruby", "pairs": [{"type": "ruby_pair",
        "base": [text("*}`b*c")], "annotation": [text("t")]}]});
    check(
        &[strong(&[cited("x`"), ruby])],
        "{*x`*}`b*c(t)*}\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
}

#[test]
fn a_backtick_in_a_destination_ends_the_code_span_of_a_raw_value() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "u`u", "children": [text("x")]});
    check(
        &[strong(&[cited("x**} `*"), link, text("*b")])],
        "*x**} `*[x](u`u)\\*b*\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1")],
    )
}

#[test]
fn an_editorial_comment_ends_the_comment_of_a_raw_value() -> Result<(), Error> {
    let note = json!({"type": "critic_comment", "value": "q"});
    check(
        &[strong(&[cited("x**} {# *a"), note, text("*b")])],
        "*x**} {# *a{#q#}\\*b*\n",
        &[(NODE, "/0/0/0")],
    )
}

/// A mark in a raw value that starts with a bracket pairs as any other.
#[test]
fn a_mark_behind_a_raw_bracket_keeps_the_braces() -> Result<(), Error> {
    let literal = json!({"type": "literal_inline", "value": "q"});
    let autolink = json!({"type": "autolink", "href": "https://a.b/*}"});
    check(
        &[strong(&[
            cited("[*"),
            cited("{% *"),
            literal,
            autolink,
            text("b"),
        ])],
        "{*[*{% *!`q`<https://a.b/*}>b*}\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/1"), (NODE, "/0/0/3")],
    )
}
