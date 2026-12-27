//! C2-W-088, C2-W-117: a text that a line comment takes in is no text of the source, so no node in front of the comment
//! takes a backslash for it (carve#8883).
use crate::tree_losses::{FIELD, NODE, block, check, comment, row, soft, text};
use carve::api::Error;
use serde_json::{Value, json};

fn link(children: &[Value]) -> Value {
    json!({"type": "link", "href": "u", "children": children})
}

fn image(alt: &str) -> Value {
    json!({"type": "image", "src": "u", "alt": alt})
}

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn line() -> Value {
    comment("line", "q")
}

/// Writes `inlines` as one paragraph with a loss of the value of each node at `lost`.
fn written(inlines: &[Value], source: &str, lost: &[usize]) -> Result<(), Error> {
    let paths: Vec<_> = lost.iter().map(|at| format!("/0/{at}/value")).collect();
    let losses: Vec<_> = paths.iter().map(|path| (FIELD, path.as_str())).collect();
    check(&[paragraph(inlines)], source, &losses)
}

#[test]
fn a_link_stays_in_front_of_a_comment_that_takes_a_link_text() -> Result<(), Error> {
    let nodes = [link(&[text("[a](u)")]), line(), text("[z](u)")];
    written(&nodes, "[\\[a\\](u)](u) %% q[z](u)\n", &[1, 2])?;
    let heading = json!({"type": "heading", "level": 1, "children": nodes});
    let losses = [(FIELD, "/0/1/value"), (FIELD, "/0/2/value")];
    check(&[heading], "= [\\[a\\](u)](u) %% q[z](u)\n", &losses)?;
    let losses = [(FIELD, "/0/0/0/0/0/1/value"), (FIELD, "/0/0/0/0/0/2/value")];
    let cell = row(&[json!(nodes)]);
    check(&[cell], "| [\\[a\\](u)](u) %% q[z](u) |\n", &losses)
}

#[test]
fn other_nodes_stay_in_front_of_the_comment() -> Result<(), Error> {
    let raw = json!({"type": "raw_inline", "format": "html", "value": "<b>"});
    let code = json!({"type": "code", "value": "a", "attrs": {"classes": ["x"]}});
    let emphasis = block("emphasis", &json!([link(&[text("a")])]));
    for (node, taken, source) in [
        (image("a"), "![z](u)", "![a](u) %% q![z](u)\n"),
        (raw, "`x`{=html}", "`<b>`{=html} %% q`x`{=html}\n"),
        (code, "{.x}", "`a`{.x} %% q{.x}\n"),
        (emphasis, "<u>", "/[a](u)/ %% q<u>\n"),
    ] {
        written(&[node, line(), text(taken)], source, &[1, 2])?;
    }
    Ok(())
}

#[test]
fn a_text_that_no_comment_takes_stays_a_text() -> Result<(), Error> {
    let a = || link(&[text("a")]);
    let split = [a(), line(), text("z\n[y](u)")];
    written(&split, "[a](u) %% qz\n\\[y](u)\n", &[1, 2])?;
    let below = [a(), line(), text("[z](u)"), soft(), text("[y](u)")];
    let braced = [text("[z](u)"), comment("braced", "[b](u)"), a()];
    written(&braced, "\\[z](u){% [b](u) %}[a](u)\n", &[])?;
    written(&below, "[a](u) %% q[z](u)\n\\[y](u)\n", &[1, 2])
}

#[test]
fn an_empty_text_keeps_the_comment_behind_it() -> Result<(), Error> {
    let nodes = [
        link(&[text("a")]),
        text(""),
        line(),
        text("[z](u)"),
        soft(),
        text("x"),
    ];
    written(&nodes, "[a](u) %% q[z](u)\nx\n", &[1, 2, 3])
}

#[test]
fn a_text_below_a_taken_link_stays_a_text() -> Result<(), Error> {
    let nodes = [text("A"), line(), link(&[text("a")]), text("\n[!](u)")];
    let losses = [
        (FIELD, "/0/1/value"),
        (NODE, "/0/2"),
        (FIELD, "/0/2/0/value"),
        (FIELD, "/0/3/value"),
    ];
    let source = "A %% q[a](u)\n\\[!](u)\n";
    check(&[paragraph(&nodes)], source, &losses)
}

#[test]
fn a_comment_that_a_text_completes_takes_no_link() -> Result<(), Error> {
    let nodes = [link(&[text("a")]), comment("line", "<u"), text("v>")];
    written(&nodes, "[a](u) %% <uv>\n", &[1, 2])
}

#[test]
fn a_comment_that_starts_the_paragraph_takes_the_text_too() -> Result<(), Error> {
    let nodes = [line(), text("[z](u)"), soft(), link(&[text("!")])];
    let losses = [(NODE, "/0/0"), (FIELD, "/0/1/value")];
    check(&[paragraph(&nodes)], "%% q[z](u)\n[!](u)\n", &losses)
}

#[test]
fn a_block_comment_in_a_paragraph_takes_a_text_like_a_line_comment() -> Result<(), Error> {
    let nodes = [
        link(&[text("a")]),
        comment("block", "q"),
        text("[z](u)"),
        soft(),
        text("x"),
    ];
    let losses = [
        (FIELD, "/0/1/form"),
        (FIELD, "/0/1/value"),
        (FIELD, "/0/2/value"),
    ];
    check(&[paragraph(&nodes)], "[a](u) %% q\\[z](u)\nx\n", &losses)
}
