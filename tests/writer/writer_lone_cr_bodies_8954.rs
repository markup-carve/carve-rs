//! C2-W-016, C2-W-057 (carve#8954): the line ending takes a lone CR, so an item, a description or a term that holds nothing
//! else is empty, and the list around it reads back.
use crate::tree_losses::{FIELD, NODE, block, check, extension, soft, text};
use carve::api::{Carve, Error, FormatOptions, ParseOptions, WriteOptions};
use serde_json::{Value, json};

type Losses<'a> = &'a [(&'a str, &'a str)];

fn paragraph(content: &[Value]) -> Value {
    block("paragraph", &json!(content))
}

fn heading(content: &[Value]) -> Value {
    json!({"type": "heading", "level": 2, "children": content})
}

fn cr() -> Value {
    text("\r")
}

fn a() -> Value {
    paragraph(&[text("a")])
}

fn list(items: &[Vec<Value>]) -> Value {
    let items: Vec<_> = (items.iter())
        .map(|blocks| block("list_item", &json!(blocks)))
        .collect();
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight", "children": items})
}

/// A list of the paragraph `content` and the item `a`.
fn beside_a(content: &[Value]) -> Value {
    list(&[vec![paragraph(content)], vec![a()]])
}

fn footnote(blocks: &[Value]) -> Value {
    json!({"type": "footnote", "namespace": "footnote", "key": "n", "children": blocks})
}

fn format(source: &str) -> Result<String, Error> {
    Carve::new().format(source, &FormatOptions::default())
}

/// [`check`] of one block whose source `fmt` keeps.
fn check_stable(block: Value, source: &str, losses: Losses<'_>) -> Result<(), Error> {
    check(&[block], source, losses)?;
    assert_eq!(format(source)?, source);
    Ok(())
}

/// Each way to hold only lines of one CR, with the paths below the body that are lost.
fn contents() -> Vec<(Vec<Value>, Vec<&'static str>)> {
    let caps = block("small_caps", &json!([cr()]));
    let named = json!({"type": "paragraph", "attrs": {"id": "x"}, "children": [cr()]});
    vec![
        (vec![paragraph(&[cr()])], vec!["/0/0"]),
        (vec![paragraph(&[text(" \r ")])], vec!["/0/0"]),
        (vec![paragraph(&[cr(), text("")])], vec!["/0/0"]),
        (vec![paragraph(&[cr(), soft()])], vec!["/0/0", "/0/1"]),
        (vec![paragraph(&[soft(), cr()])], vec!["/0/0", "/0/1"]),
        (
            vec![paragraph(&[cr(), soft(), cr()])],
            vec!["/0/0", "/0/1", "/0/2"],
        ),
        (
            vec![paragraph(&[cr()]), paragraph(&[cr()])],
            vec!["/0/0", "/1/0"],
        ),
        (vec![paragraph(&[caps])], vec!["/0/0", "/0/0/0"]),
        (
            vec![block("section", &json!([paragraph(&[cr()])]))],
            vec!["/0", "/0/0/0"],
        ),
        (vec![heading(&[cr()])], vec!["/0"]),
        // As for a soft break, the loss of the paragraph covers the text.
        (vec![named], vec!["/0"]),
    ]
}

#[test]
fn an_item_or_a_description_of_a_lone_cr_is_a_comment() -> Result<(), Error> {
    for (content, held) in contents() {
        let check_at = |block: Value, source: &str, path: &str| {
            let below: Vec<_> = held.iter().map(|below| format!("{path}{below}")).collect();
            let mut losses = vec![(NODE, path)];
            losses.extend(below.iter().map(|path| (NODE, path.as_str())));
            check_stable(block, source, &losses)
        };
        let full = || vec![a()];
        check_at(list(&[content.clone(), full()]), "- %%\n- a\n", "/0/0")?;
        check_at(list(&[full(), content.clone()]), "- a\n- %%\n", "/0/1")?;
        check_at(
            list(&[full(), content.clone(), full()]),
            "- a\n- %%\n- a\n",
            "/0/1",
        )?;
        check_at(list(std::slice::from_ref(&content)), "- %%\n", "/0/0")?;
        let nested = list(&[vec![a(), list(&[content.clone(), full()])], full()]);
        check_at(nested, "- a\n  - %%\n  - a\n- a\n", "/0/0/1/0")?;
        let quote = block("block_quote", &json!([list(&[content.clone(), full()])]));
        check_at(quote, "> - %%\n> - a\n", "/0/0/0")?;
        let mut ordered = list(&[content.clone(), full()]);
        ordered["marker"] = json!({"kind": "ordered", "style": "1", "delimiter": ")", "start": 2});
        check_at(ordered, "2) %%\n3) a\n", "/0/0")?;
        let entries = json!([
            block("definition_term", &json!([text("t")])),
            block("definition_description", &json!(content)),
            block("definition_term", &json!([text("u")]))
        ]);
        check_at(
            block("definition_list", &entries),
            ":: t\n: %%\n:: u\n",
            "/0/1",
        )?;
    }
    Ok(())
}

#[test]
fn a_term_and_a_task_of_a_lone_cr_keep_their_marker() -> Result<(), Error> {
    let entries = json!([
        block("definition_term", &json!([cr()])),
        block("definition_description", &json!([a()]))
    ]);
    check_stable(
        block("definition_list", &entries),
        ":: %%\n: a\n",
        &[(NODE, "/0/0")],
    )?;
    let mut task = list(&[vec![paragraph(&[cr()])]]);
    task["children"][0]["task"] = json!({"mark": "x"});
    check_stable(task, "- [x] %%\n", &[(NODE, "/0/0"), (NODE, "/0/0/0/0")])
}

#[test]
fn a_fallback_of_a_lone_cr_is_empty() -> Result<(), Error> {
    let unspelled = extension(&json!([text("z")]), &json!([cr()]));
    check_stable(
        beside_a(&[unspelled]),
        "- %%\n- a\n",
        &[
            (NODE, "/0/0"),
            (NODE, "/0/0/0/0"),
            (NODE, "/0/0/0/0/fallback/0"),
        ],
    )
}

/// C2-W-117: the first content takes the place behind the marker.
#[test]
fn the_lines_of_a_cr_in_front_of_the_content_are_left_out() -> Result<(), Error> {
    check_stable(
        list(&[vec![paragraph(&[cr()]), a()], vec![a()]]),
        "- a\n- a\n",
        &[(NODE, "/0/0/0"), (NODE, "/0/0/0/0")],
    )?;
    let value = (FIELD, "/0/0/0/0/value");
    check_stable(
        beside_a(&[cr(), soft(), text("b")]),
        "- b\n- a\n",
        &[value, (NODE, "/0/0/0/1")],
    )?;
    check_stable(beside_a(&[text("\r\nb")]), "- b\n- a\n", &[value])?;
    let caps = block("small_caps", &json!([cr(), soft(), text("b")]));
    check_stable(
        beside_a(&[caps]),
        "- b\n- a\n",
        &[(NODE, "/0/0/0/0"), (FIELD, "/0/0/0/0/0/value")],
    )
}

/// The line ending takes one CR only, so a second one on the line is content.
#[test]
fn a_line_of_two_crs_is_kept() -> Result<(), Error> {
    let first = [(FIELD, "/0/0/0/0/value")];
    let source = "- \r\r\n- a\n";
    check(&[beside_a(&[text("\r\r")])], source, &first)?;
    check(
        &[beside_a(&[cr(), cr()])],
        source,
        &[(FIELD, "/0/0/0/1/value")],
    )?;
    check(
        &[beside_a(&[soft(), cr(), cr(), soft(), text("x")])],
        "- \r\r\n  x\n- a\n",
        &[(NODE, "/0/0/0/0"), (FIELD, "/0/0/0/2/value")],
    )
}

/// A CR behind the last line break stands on the line of the content behind it.
#[test]
fn a_cr_with_content_behind_it_is_kept() -> Result<(), Error> {
    let value = (FIELD, "/0/0/0/0/value");
    check(&[beside_a(&[text("\rb")])], "- \rb\n- a\n", &[])?;
    check(
        &[beside_a(&[text("\n\r"), text("b")])],
        "- \rb\n- a\n",
        &[value],
    )?;
    check(
        &[beside_a(&[soft(), cr(), text("b")])],
        "- \rb\n- a\n",
        &[(NODE, "/0/0/0/0")],
    )?;
    let strong = block("strong", &json!([text("b")]));
    check(
        &[beside_a(&[text("\r\n\r"), strong])],
        "- \r*b*\n- a\n",
        &[value],
    )?;
    check(
        &[beside_a(&[text("\n\r"), text("\r\nx")])],
        "- \r\r\n  x\n- a\n",
        &[value, (FIELD, "/0/0/0/1/value")],
    )?;
    // The break in the small caps ends the line of the CR.
    let caps = block("small_caps", &json!([soft(), text("b")]));
    check(
        &[beside_a(&[cr(), caps])],
        "- b\n- a\n",
        &[value, (NODE, "/0/0/0/1")],
    )
}

/// No comment stands in for the content of a note, and the marker of a heading keeps it.
#[test]
fn a_heading_of_a_cr_in_a_note_is_written() -> Result<(), Error> {
    check(
        &[footnote(&[paragraph(&[cr()])])],
        "[^n]: \r\n",
        &[(NODE, "/0"), (NODE, "/0/0/0")],
    )?;
    check(
        &[footnote(&[paragraph(&[]), heading(&[cr()])])],
        "[^n]: == \r\n",
        &[(NODE, "/0/0"), (NODE, "/0/1")],
    )?;
    check(
        &[footnote(&[paragraph(&[cr()]), a()])],
        "[^n]: a\n",
        &[(NODE, "/0/0"), (NODE, "/0/0/0")],
    )
}

/// The marker of a heading holds a line of its own, so only one that opens a body loses the lines in front of its content.
#[test]
fn a_heading_that_starts_with_a_cr_is_opened_in_the_first_place_only() -> Result<(), Error> {
    let broken = || heading(&[cr(), soft(), text("b")]);
    check_stable(
        list(&[vec![broken()], vec![a()]]),
        "- == b\n- a\n",
        &[(FIELD, "/0/0/0/0/value"), (NODE, "/0/0/0/1")],
    )?;
    let lost = [(NODE, "/0/0/1")];
    check(
        &[list(&[vec![a(), broken()]])],
        "- a\n\n  == \r\n     b\n",
        &lost,
    )
}

/// A heading that is taken out in front of the content reports what it held once.
#[test]
fn a_heading_that_is_taken_out_is_reported_once() -> Result<(), Error> {
    let broken = extension(&json!([]), &json!([soft()]));
    check_stable(
        list(&[
            vec![heading(&[broken, cr()]), paragraph(&[text("b")])],
            vec![a()],
        ]),
        "- b\n- a\n",
        &[
            (NODE, "/0/0/0"),
            (NODE, "/0/0/0/0"),
            (NODE, "/0/0/0/0/fallback/0"),
        ],
    )
}

/// A ruby without pairs is not written, so it is no content behind a CR.
#[test]
fn a_ruby_without_pairs_leaves_the_body_empty() -> Result<(), Error> {
    let ruby = || json!({"type": "ruby", "pairs": []});
    check_stable(
        beside_a(&[ruby()]),
        "- %%\n- a\n",
        &[(NODE, "/0/0"), (NODE, "/0/0/0/0")],
    )?;
    check_stable(
        list(&[vec![heading(&[cr()]), paragraph(&[ruby()])], vec![a()]]),
        "- %%\n- a\n",
        &[(NODE, "/0/0"), (NODE, "/0/0/0"), (NODE, "/0/0/1/0")],
    )
}

/// C2-W-012: a caption is one line, where the CR stays in front of the next block.
#[test]
fn a_cr_in_a_list_of_a_caption_is_kept() -> Result<(), Error> {
    let caption = json!({"type": "caption", "children": [beside_a(&[cr()])]});
    let quote = json!({"type": "block_quote", "children": [a()], "caption": caption});
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [quote]});
    let tree = carve::api::decode_tree(&tree.to_string(), &carve::api::TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(written.source, "> a\n^ \r a\n");
    Ok(())
}

#[test]
fn a_paragraph_of_a_cr_outside_a_body_stays() -> Result<(), Error> {
    check(
        &[paragraph(&[cr()]), a()],
        "\r\n\na\n",
        &[(FIELD, "/0/0/value")],
    )
}

/// The write of a parse has no source, so it fills the item. `fmt` keeps what CC-8302 and CC-8304 state.
#[test]
fn a_parsed_item_of_a_cr_is_filled_by_a_write_alone() -> Result<(), Error> {
    let carve = Carve::new();
    let tree = carve.parse("- \r \n- a", &ParseOptions::default())?;
    let written = carve.write_with_diagnostics(&tree, &WriteOptions::default())?;
    assert_eq!(written.source, "- %%\n- a\n");
    for source in [":: x\n: \r", "- [ ] \r"] {
        let written = carve.format_with_diagnostics(source, &FormatOptions::default())?;
        assert_eq!(written.source, format!("{source}\n"));
    }
    Ok(())
}

fn named(content: &[Value]) -> Value {
    json!({"type": "paragraph", "attrs": {"id": "x"}, "children": content})
}

const NAMED: &str = "[^n]: {#x}\n  \r\n";

/// C2-W-057, C2-W-117 (carve#8959): nothing else keeps the note, so the attribute line is written in front of the CR.
#[test]
fn an_attribute_line_in_front_of_a_cr_keeps_the_note() -> Result<(), Error> {
    let kept = |blocks: &[Value], losses: Losses<'_>| check(&[footnote(blocks)], NAMED, losses);
    let second = [
        (NODE, "/0/0"),
        (NODE, "/0/0/0"),
        (FIELD, "/0/1/attrs"),
        (FIELD, "/0/1/0/value"),
    ];
    let alone = [(FIELD, "/0/0/attrs"), (FIELD, "/0/0/0/value")];
    kept(&[named(&[cr()])], &alone)?;
    kept(&[paragraph(&[soft()]), named(&[cr()])], &second)?;
    kept(&[paragraph(&[cr()]), named(&[cr()])], &second)?;
    kept(
        &[named(&[soft(), cr()])],
        &[
            (FIELD, "/0/0/attrs"),
            (NODE, "/0/0/0"),
            (FIELD, "/0/0/1/value"),
        ],
    )?;
    kept(
        &[block("section", &json!([named(&[cr()])]))],
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/0/0/attrs"),
            (FIELD, "/0/0/0/0/value"),
        ],
    )?;
    kept(
        &[named(&[cr()]), paragraph(&[soft()])],
        &[
            (FIELD, "/0/0/attrs"),
            (FIELD, "/0/0/0/value"),
            (NODE, "/0/1/0"),
        ],
    )?;
    check(
        &[footnote(&[named(&[text("\r\n\r")])])],
        "[^n]: {#x}\n  \r\n  \r\n",
        &alone,
    )?;
    let both = json!({"type": "paragraph", "attrs": {"id": "x"}, "lang": "de", "children": [cr()]});
    check(
        &[footnote(&[both])],
        "[^n]: {#x :de}\n  \r\n",
        &[
            (FIELD, "/0/0/attrs"),
            (FIELD, "/0/0/lang"),
            (FIELD, "/0/0/0/value"),
        ],
    )?;
    let german = json!({"type": "paragraph", "lang": "de", "children": [cr()]});
    check(
        &[footnote(&[paragraph(&[soft()]), german])],
        "[^n]: {:de}\n  \r\n",
        &[
            (NODE, "/0/0"),
            (NODE, "/0/0/0"),
            (FIELD, "/0/1/lang"),
            (FIELD, "/0/1/0/value"),
        ],
    )?;
    let tree = Carve::new().parse(NAMED, &ParseOptions::default())?;
    let tree: Value = serde_json::from_str(&carve::api::encode_tree(&tree)).unwrap_or_default();
    assert_eq!(tree["children"][0]["type"], "footnote");
    Ok(())
}

#[test]
fn an_attribute_line_beside_other_content_of_a_note_is_left_out() -> Result<(), Error> {
    let losses = [(NODE, "/0/0")];
    check(&[footnote(&[named(&[cr()]), a()])], "[^n]: a\n", &losses)
}

/// The fallback of a refused source (C2-X-023) is blank, so the attribute line is all that keeps the note then.
#[test]
fn a_refused_source_leaves_the_attribute_line() -> Result<(), Error> {
    let refused = json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "source": {"form": "fence", "name": "zz", "body": "q"}, "fallback": []});
    check(
        &[footnote(&[named(&[cr()]), refused])],
        NAMED,
        &[
            (FIELD, "/0/0/attrs"),
            (FIELD, "/0/0/0/value"),
            (NODE, "/0/1"),
        ],
    )
}

/// The first write reads the source as content, so only the scan of the fallback finds the line that keeps the note.
#[test]
fn a_line_in_the_fallback_of_a_refused_source_is_reported() -> Result<(), Error> {
    let refused = json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "source": {"form": "fence", "name": "zz", "body": "q"}, "fallback": [named(&[cr()])]});
    check(
        &[footnote(&[block("section", &json!([refused]))])],
        NAMED,
        &[
            (NODE, "/0/0"),
            (NODE, "/0/0/0"),
            (FIELD, "/0/0/0/fallback/0/attrs"),
            (FIELD, "/0/0/0/fallback/0/0/value"),
        ],
    )
}

/// A paragraph that writes no line is lost itself, with its attributes.
#[test]
fn a_paragraph_without_a_line_is_reported_once() -> Result<(), Error> {
    check(
        &[footnote(&[named(&[cr()]), named(&[])])],
        NAMED,
        &[
            (FIELD, "/0/0/attrs"),
            (FIELD, "/0/0/0/value"),
            (NODE, "/0/1"),
        ],
    )
}
