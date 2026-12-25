//! C2-W-117 (carve#8754): below another entry of its list, a term leaves out its attribute line, which reads back as
//! text or ends the list. The loss is reported once.
use crate::tree_losses::{FIELD, NODE, block, check, comment, text};
use carve::api::Error;
use serde_json::{Value, json};

fn term(value: &str) -> Value {
    block("definition_term", &json!([text(value)]))
}

fn with(mut node: Value, field: &str, value: Value) -> Value {
    node[field] = value;
    node
}

fn attributed(value: &str) -> Value {
    with(term(value), "attrs", json!({"id": "m", "classes": ["c"]}))
}

fn description(value: &str) -> Value {
    let paragraph = block("paragraph", &json!([text(value)]));
    block("definition_description", &json!([paragraph]))
}

fn list(entries: &[Value]) -> Value {
    block("definition_list", &json!(entries))
}

#[test]
fn a_later_term_leaves_out_its_attribute_line() -> Result<(), Error> {
    let plain = ":: t\n: x\n:: u\n: y\n";
    for (field, value) in [
        ("attrs", json!({"id": "m", "classes": ["c"]})),
        ("lang", json!("de")),
        ("dir", json!("rtl")),
    ] {
        let later = with(term("u"), field, value);
        let entries = [term("t"), description("x"), later, description("y")];
        check(
            &[list(&entries)],
            plain,
            &[(FIELD, &format!("/0/2/{field}"))],
        )?;
    }
    let quote = block(
        "block_quote",
        &json!([list(&[term("t"), attributed("u"), description("y")])]),
    );
    check(
        &[quote],
        "> :: t\n> :: u\n> : y\n",
        &[(FIELD, "/0/0/1/attrs")],
    )
}

#[test]
fn a_comment_above_the_term_takes_no_attribute_line() -> Result<(), Error> {
    let entries = [
        term("t"),
        description("x"),
        comment("line", "z"),
        attributed("u"),
        description("y"),
    ];
    check(
        &[list(&entries)],
        ":: t\n: x\n\n%% z\n:: u\n: y\n",
        &[
            (NODE, "/0/1"),
            (NODE, "/0/2"),
            (NODE, "/0/3"),
            (FIELD, "/0/3/attrs"),
        ],
    )
}

#[test]
fn the_opening_term_keeps_its_line_above_the_list() -> Result<(), Error> {
    let nested = list(&[attributed("i"), description("j")]);
    let paragraph = block("paragraph", &json!([text("x")]));
    let body = block("definition_description", &json!([paragraph, nested]));
    check(
        &[list(&[attributed("t"), body, attributed("u")])],
        "{#m .c}\n:: t\n: x\n\n  {#m .c}\n  :: i\n  : j\n:: u\n",
        &[
            (FIELD, "/0/0/attrs"),
            (FIELD, "/0/1/1/0/attrs"),
            (FIELD, "/0/2/attrs"),
        ],
    )
}
