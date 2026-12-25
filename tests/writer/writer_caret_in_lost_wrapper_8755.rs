//! C2-W-125 case five, C2-A-175 (carve#8755): a caret at the start of link text takes its backslash also in a ruby, small
//! caps or an extension fallback, which are written as their content.
use crate::tree_losses::{FIELD, NODE, block, check, comment, extension, text};
use carve::api::Error;
use serde_json::{Value, json};

fn ruby(base: &Value) -> Value {
    json!({"type": "ruby", "pairs": [{"type": "ruby_pair", "base": [base], "annotation": [text("y")]}]})
}

fn caps(value: &str) -> Value {
    block("small_caps", &json!([text(value)]))
}

fn link(children: &Value) -> Value {
    json!({"type": "link", "href": "/u", "children": children})
}

fn paragraph(node: &Value) -> Value {
    block("paragraph", &json!([node]))
}

#[test]
fn the_caret_takes_a_backslash() -> Result<(), Error> {
    for (children, label, lost) in [
        (json!([ruby(&text("^[n"))]), "\\^\\[n(y)", "/0/0/0"),
        (
            json!([ruby(&text("^a")), text(" z")]),
            "\\^a(y) z",
            "/0/0/0",
        ),
        (json!([caps("^a")]), "\\^a", "/0/0/0"),
        (json!([text(""), ruby(&text("^a"))]), "\\^a(y)", "/0/0/1"),
        (json!([ruby(&text("a^b"))]), "a^b(y)", "/0/0/0"),
        (
            json!([extension(&json!([]), &json!([text("^a")]))]),
            "\\^a",
            "/0/0/0",
        ),
    ] {
        let source = format!("[{label}](/u)\n");
        check(&[paragraph(&link(&children))], &source, &[(NODE, lost)])?;
    }
    Ok(())
}

/// C2-I-089: in a note the caret stays bare, also where another node of the note is lost.
#[test]
fn a_note_keeps_the_caret_bare() -> Result<(), Error> {
    let lost = link(&json!([ruby(&text("^a"))]));
    let note = block("inline_footnote", &json!([lost]));
    check(
        &[paragraph(&note)],
        "^[[^a(y)](/u)]\n",
        &[(NODE, "/0/0/0/0")],
    )?;
    let note = block(
        "inline_footnote",
        &json!([link(&json!([text("^a")])), caps("z")]),
    );
    check(&[paragraph(&note)], "^[[^a](/u)z]\n", &[(NODE, "/0/0/1")])
}

/// C2-I-077: a line comment that takes the closer of the note leaves the caret its backslash.
#[test]
fn a_note_that_does_not_form_keeps_the_backslash() -> Result<(), Error> {
    let children = json!([link(&json!([text("^a")])), caps("x"), comment("line", "z")]);
    check(
        &[paragraph(&block("inline_footnote", &children))],
        "^[[\\^a](/u)x %% z]\n",
        &[(NODE, "/0/0"), (NODE, "/0/0/1"), (FIELD, "/0/0/2/value")],
    )
}
