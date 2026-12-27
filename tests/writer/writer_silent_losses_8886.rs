//! C2-W-088, C2-W-117: each node that a line comment takes has a report, and a lost field of a block leaves the escapes
//! below it in place (carve#8886, carve#8887, carve#8888).
use crate::tree_losses::{FIELD, NODE, block, check, comment, soft, text};
use carve::api::{
    Carve, Error, ParseOptions, TreeReadOptions, WriteOptions, decode_tree, parse_with_layout,
};
use serde_json::{Value, json};

fn image() -> Value {
    json!({"type": "image", "src": "u", "alt": "a"})
}

fn raw(value: &str) -> Value {
    json!({"type": "raw_inline", "format": "html", "value": value})
}

fn code(value: &str) -> Value {
    json!({"type": "code", "value": value})
}

fn paragraph(inlines: &[Value]) -> Value {
    block("paragraph", &json!(inlines))
}

fn titled(kind: &str, title: &[Value], blocks: &[Value]) -> Value {
    json!({"type": kind, "title": title, "children": blocks})
}

#[test]
fn a_node_behind_a_comment_that_starts_the_paragraph_is_reported() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "u", "children": [text("a")]});
    let taken = [(NODE, "/0/0"), (NODE, "/0/1")];
    let with_text = [taken[0], taken[1], (FIELD, "/0/1/0/value")];
    for (node, source, losses) in [
        (image(), "%% q![a](u)\n", &taken[..]),
        (raw("<b>"), "%% q`<b>`{=html}\n", &taken),
        (link, "%% q[a](u)\n", &with_text),
    ] {
        check(&[paragraph(&[comment("line", "q"), node])], source, losses)?;
    }
    Ok(())
}

#[test]
fn a_backtick_in_front_of_a_comment_pairs_with_none_that_it_takes() -> Result<(), Error> {
    let strong = block("strong", &json!([text("a")]));
    let nodes = [
        text("`x`"),
        image(),
        comment("line", "q"),
        code("b"),
        strong,
    ];
    let losses = [
        (FIELD, "/0/2/value"),
        (NODE, "/0/3"),
        (NODE, "/0/4"),
        (FIELD, "/0/4/0/value"),
    ];
    check(&[paragraph(&nodes)], "\\`x\\`![a](u) %% q`b`*a*\n", &losses)
}

#[test]
fn a_lost_title_keeps_the_escape_below_it() -> Result<(), Error> {
    let body = paragraph(&[text("`}"), raw("a")]);
    let title = [(FIELD, "/0/title"), (FIELD, "/0/title/0/value")];
    let written = "\\`}`a`{=html}\n:::\n";
    let div = titled("div", &[text("a\n")], std::slice::from_ref(&body));
    check(&[div], &format!(":::\n{written}"), &title)?;
    let mut note = titled("admonition", &[text("a\nb")], std::slice::from_ref(&body));
    note["kind"] = json!("note");
    check(&[note], &format!("::: note\n{written}"), &title)?;
    let broken = [text("x"), soft()];
    let div = titled("div", &broken, std::slice::from_ref(&body));
    check(&[div], &format!(":::\n{written}"), &title[..1])?;
    let labeled = json!({"type": "div", "groupLabel": "a]b", "children": [body]});
    check(
        &[labeled],
        &format!(":::\n{written}"),
        &[(FIELD, "/0/groupLabel")],
    )
}

#[test]
fn a_lost_title_leaves_the_escapes_of_each_pair() -> Result<(), Error> {
    let nodes = [raw("a"), text("`x`"), image(), text("`x`")];
    let div = titled("div", &[text("a\n")], &[paragraph(&nodes)]);
    check(
        &[div],
        ":::\n`a`{=html}\\`x\\`![a](u)\\`x\\`\n:::\n",
        &[(FIELD, "/0/title"), (FIELD, "/0/title/0/value")],
    )
}

#[test]
fn a_loss_below_a_lost_title_has_its_own_report() -> Result<(), Error> {
    let broken = paragraph(&[soft(), text("x")]);
    let nested = titled("div", &[text("b\n")], &[broken]);
    let div = titled("div", &[text("a\n")], &[nested]);
    check(
        &[div],
        "::::\n:::\n\nx\n:::\n::::\n",
        &[
            (FIELD, "/0/title"),
            (FIELD, "/0/title/0/value"),
            (FIELD, "/0/0/title"),
            (FIELD, "/0/0/title/0/value"),
            (NODE, "/0/0/0/0"),
        ],
    )
}

#[test]
fn a_lost_title_names_each_text_with_a_line_feed() -> Result<(), Error> {
    let strong = block("strong", &json!([text("y\nz")]));
    let title = [text("a\n"), comment("line", "q"), text("r"), strong];
    check(
        &[titled("div", &title, &[paragraph(&[text("x")])])],
        ":::\nx\n:::\n",
        &[
            (FIELD, "/0/title"),
            (FIELD, "/0/title/0/value"),
            (FIELD, "/0/title/3/0/value"),
        ],
    )
}

#[test]
fn a_block_that_reads_back_as_another_one_leaves_the_escapes_behind_it() -> Result<(), Error> {
    let lost = json!({"type": "raw_block", "format": "=1", "value": "a\n"});
    let link = json!({"type": "link", "href": "u", "children": [text("`y`{=html}")]});
    for (nodes, source) in [
        (vec![text("a`b"), raw("x")], "a\\`b`x`{=html}"),
        (vec![text("...")], "\\..."),
        (vec![link, raw("<b>")], "[\\`y\\`{=html}](u)`<b>`{=html}"),
    ] {
        let div = block("div", &json!([lost, paragraph(&nodes)]));
        let source = format!(":::\n\\```==1\na\n\\```\n\n{source}\n:::\n");
        check(&[div], &source, &[(FIELD, "/0/0/format")])?;
    }
    Ok(())
}

#[test]
fn a_fallback_that_reads_back_keeps_the_report_of_a_lost_field() -> Result<(), Error> {
    let body = [paragraph(&[text("<===>")])];
    let mut options = WriteOptions::default();
    options.layout = Some(parse_with_layout("", &ParseOptions::default())?.layout);
    let heading = json!({"type": "heading", "level": 77, "children": [text("<===>")]});
    for (node, lost) in [
        (titled("div", &[text("a\n")], &body), "/children/0/title"),
        (heading, "/children/0/level"),
    ] {
        let tree = json!({"type": "document", "astVersion": "3.0", "children": [node]});
        let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
        let written = Carve::new().write_with_diagnostics(&tree, &options)?;
        let paths: Vec<_> = written
            .diagnostics
            .iter()
            .filter_map(|d| d.path.as_deref())
            .collect();
        assert_eq!(paths.first(), Some(&lost));
    }
    Ok(())
}

#[test]
fn a_lone_cr_at_the_end_keeps_the_escapes_beside_a_lost_field() -> Result<(), Error> {
    let code = json!({"type": "code_block", "value": "a"});
    let nodes = [code, paragraph(&[text("<===>")]), paragraph(&[text("y\r")])];
    check(
        &[block("div", &json!(nodes))],
        ":::\n```\na\n```\n\n\\<\\=\\=\\=\\>\n\ny\r\n:::\n",
        &[(FIELD, "/0/0/value"), (FIELD, "/0/2/0/value")],
    )
}
