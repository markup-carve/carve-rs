//! C2-B-067, C2-W-088, C2-W-117 (carve#8793): each block that starts a description of a list that no term opens keeps
//! its texts, and only the list is reported as lost.
use crate::tree_losses::{FIELD, NODE, block, check, comment, row, soft, text};
use carve::api::{Carve, Error, RenderOptions, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

const LIST: (&str, &str) = (NODE, "/0");

fn paragraph(value: &str) -> Value {
    block("paragraph", &json!([text(value)]))
}

fn heading(value: &str) -> Value {
    json!({"type": "heading", "level": 1, "children": [text(value)]})
}

fn quote(blocks: &[Value]) -> Value {
    block("block_quote", &json!(blocks))
}

fn description(blocks: &[Value]) -> Value {
    block("definition_description", &json!(blocks))
}

fn described(value: &str) -> Value {
    description(&[paragraph(value)])
}

fn list(entries: &[Value]) -> Value {
    block("definition_list", &json!(entries))
}

fn items(marker: &Value, items: &[&[Value]]) -> Value {
    let items: Vec<_> = (items.iter())
        .map(|blocks| block("list_item", &json!(blocks)))
        .collect();
    json!({"type": "list", "marker": marker, "spacing": "tight", "children": items})
}

fn bullets(blocks: &[&[Value]]) -> Value {
    items(&json!({"kind": "bullet", "char": "-"}), blocks)
}

#[test]
fn the_texts_behind_a_heading_or_a_braced_comment_keep_their_escapes() -> Result<(), Error> {
    let entries = [description(&[heading("x")]), described("*b*")];
    check(&[list(&entries)], ": = x\n: \\*b*\n", &[LIST])?;
    let lost = [LIST, (NODE, "/0/1")];
    let entries = [described("x"), comment("braced", "c"), described("*b*")];
    check(&[list(&entries)], ": x\n\n{% c %}\n: \\*b*\n", &lost)?;
    let term = block("definition_term", &json!([text("*t*")]));
    let entries = [comment("braced", "c"), term, described("*b*")];
    let lines = "{% c %}\n:: \\*t*\n: \\*b*\n";
    check(&[list(&entries)], lines, &[LIST, (NODE, "/0/0")])
}

#[test]
fn the_texts_in_and_behind_a_quote_or_a_list_keep_their_escapes() -> Result<(), Error> {
    let lines = block("paragraph", &json!([text("a"), soft(), text("*b*")]));
    let entries = [description(&[quote(&[lines])]), described("*c*")];
    check(&[list(&entries)], ": > a\n  > \\*b*\n: \\*c*\n", &[LIST])?;
    let mut classed = quote(&[paragraph("*b*")]);
    classed["attrs"] = json!({"classes": ["k"]});
    let classed = [list(&[description(&[classed])])];
    check(&classed, ": {.k}\n  > \\*b*\n", &[LIST])?;
    let item = bullets(&[&[paragraph("*b*")]]);
    check(&[list(&[description(&[item])])], ": - \\*b*\n", &[LIST])
}

#[test]
fn a_text_behind_empty_blocks_of_a_quote_keeps_its_escape() -> Result<(), Error> {
    let source = write(&[quote(&[heading(""), paragraph(""), paragraph("*b*")])])?;
    assert_eq!(source, ">\n>\n> \\*b*\n");
    Ok(())
}

/// The attribute line of a blank paragraph takes a block of the parse, a blank paragraph alone takes none.
#[test]
fn a_blank_paragraph_with_a_language_takes_a_block() -> Result<(), Error> {
    let mut blank = paragraph("");
    blank["lang"] = json!("en");
    let source = write(&[quote(&[
        heading(""),
        blank,
        paragraph("x *b*"),
        paragraph(""),
    ])])?;
    assert_eq!(source, "> {:en}\n>\n>\n> x \\*b*\n>\n>\n");
    Ok(())
}

#[test]
fn a_text_beside_a_break_inside_another_node_keeps_its_escape() -> Result<(), Error> {
    let emphasis = block("emphasis", &json!([text("a"), soft(), text("b")]));
    let item = bullets(&[&[block("paragraph", &json!([text("*b* "), emphasis]))]]);
    let term = block("definition_term", &json!([text("a")]));
    let entries = [comment("braced", "c"), term, description(&[item])];
    let source = write(&[list(&entries)])?;
    assert_eq!(source, "{% c %}\n:: a\n: - \\*b* /a\n    b/\n");
    Ok(())
}

#[test]
fn a_line_comment_behind_a_blank_line_is_read_as_a_block() -> Result<(), Error> {
    let content = json!([text("a"), soft(), soft(), comment("line", "c")]);
    let titled = json!({"type": "heading", "level": 1, "children": content});
    let lost = [LIST, (NODE, "/0/0/0/2")];
    let entries = [description(std::slice::from_ref(&titled)), described("*z*")];
    check(&[list(&entries)], ": = a\n\n  %% c\n: \\*z*\n", &lost)?;
    let entries = [description(&[titled, paragraph("*z*")])];
    check(&[list(&entries)], ": = a\n\n  %% c\n\n  \\*z*\n", &lost)
}

#[test]
fn a_blank_line_below_a_language_loses_only_its_break() -> Result<(), Error> {
    let host = json!({"type": "paragraph", "lang": "en", "children": [soft(), text("a")]});
    let lost = [(FIELD, "/0/lang"), (NODE, "/0/0")];
    check(&[host], "{:en}\n\na\n", &lost)
}

#[test]
fn the_attributes_above_a_blank_line_are_read_as_a_paragraph() -> Result<(), Error> {
    let host = json!({"type": "paragraph", "attrs": {"id": "a"}, "children": [soft(), text("a")]});
    let blocks = [paragraph("a"), host];
    let entries = [description(&blocks), described("*b*")];
    let lost = [LIST, (NODE, "/0/0/1/0")];
    let source = ": a\n\n  {#a}\n\n  a\n: \\*b*\n";
    check(&[list(&entries)], source, &lost)?;
    let term = block("definition_term", &json!([text("t")]));
    let bare = description(&[block("paragraph", &json!([soft(), text("b")]))]);
    let lost = [
        (FIELD, "/0/1/1/attrs"),
        (NODE, "/0/1/1/0"),
        (NODE, "/0/2/0/0"),
    ];
    let source = ":: t\n: a\n\n  {#a}\n\n  a\n: b\n";
    check(&[list(&[term, description(&blocks), bare])], source, &lost)
}

#[test]
fn an_empty_text_between_two_breaks_leaves_a_blank_line() -> Result<(), Error> {
    let content = json!([text("a"), soft(), text(""), soft(), text("b")]);
    let titled = json!({"type": "heading", "level": 1, "children": content});
    let entries = [description(&[titled]), described("*z*")];
    let lost = [LIST, (NODE, "/0/0/0/3")];
    check(&[list(&entries)], ": = a\n\n    b\n: \\*z*\n", &lost)
}

fn write(blocks: &[Value]) -> Result<String, Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": blocks});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    Ok(written.source)
}

/// The blocks that can start a description, with `value` as their texts.
fn starts(value: &str) -> Vec<Value> {
    let own = || paragraph(value);
    let line = block("line", &json!([text(value)]));
    let term = block("definition_term", &json!([text(value)]));
    vec![
        heading(value),
        bullets(&[&[own()], &[own()]]),
        bullets(&[&[own(), bullets(&[&[own()]])]]),
        bullets(&[&[quote(&[own()])]]),
        items(
            &json!({"kind": "ordered", "style": "1", "delimiter": "."}),
            &[&[own()], &[own()]],
        ),
        quote(&[own(), own()]),
        quote(&[quote(&[own()])]),
        quote(&[bullets(&[&[own()]])]),
        row(&[json!([text(value)]), json!([text(value)])]),
        block("div", &json!([own(), own()])),
        block("line_block", &json!([line, line])),
        list(&[term, described(value)]),
        json!({"type": "code_block", "value": "q\n"}),
    ]
}

#[test]
fn a_list_without_a_first_term_holds_only_text() -> Result<(), Error> {
    for value in ["*b*", "[a](u)", "^[n]", "`c"] {
        for start in starts(value) {
            let first = description(std::slice::from_ref(&start));
            let braced = comment("braced", "c");
            for entries in [
                vec![first.clone()],
                vec![first.clone(), described(value)],
                vec![described("x"), first, braced, described(value)],
            ] {
                let source = write(&[list(&entries)])?;
                let html = Carve::new().render(&source, &RenderOptions::default())?;
                let html = html.replace("<pre><code>", "");
                for read in ["<strong", "<a ", "<code"] {
                    assert!(!html.contains(read), "{source}\n{html}");
                }
            }
        }
    }
    Ok(())
}
