//! C2-W-117: a caption below a lost section or extension has the reports that it has outside of it.
use crate::tree_losses::{FIELD, NODE, block, check, comment, hard, row, soft, text};
use carve::api::{Carve, Error, TreeReadOptions, WriteOptions, decode_tree};
use serde_json::{Value, json};

fn ruby() -> Value {
    json!({"type": "ruby", "pairs": []})
}

fn paragraph(content: &[Value]) -> Value {
    block("paragraph", &json!(content))
}

/// A paragraph with an id, which a caption cannot hold.
fn named(content: &[Value]) -> Value {
    json!({"type": "paragraph", "attrs": {"id": "x"}, "children": content})
}

fn section(blocks: &[Value]) -> Value {
    block("section", &json!(blocks))
}

fn captioned(mut host: Value, blocks: &[Value]) -> Value {
    if let Some(fields) = host.as_object_mut() {
        fields.insert("caption".into(), block("caption", &json!(blocks)));
    }
    host
}

fn table(blocks: &[Value]) -> Value {
    captioned(row(&[json!([text("a")])]), blocks)
}

fn code(blocks: &[Value]) -> Value {
    captioned(json!({"type": "code_block", "value": "x\n"}), blocks)
}

fn hardbreaks(blocks: &[Value]) -> Value {
    json!({"type": "div", "attrs": {"classes": ["hardbreaks"]}, "children": blocks})
}

fn item(blocks: &[Value]) -> Value {
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [block("list_item", &json!(blocks))]})
}

/// The source of `block`, and the code and path of each report below the caption at `host`, from there on.
fn caption_reports(block: &Value, host: &str) -> Result<(String, Vec<(String, String)>), Error> {
    let tree = json!({"type": "document", "astVersion": "3.0", "children": [block]});
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let below = format!("{host}/caption");
    let reports = written.diagnostics.iter().filter_map(|loss| {
        let path = loss.path.as_deref()?.strip_prefix(&below)?;
        Some((loss.code.to_string(), path.to_string()))
    });
    Ok((written.source, reports.collect()))
}

/// The first tree of the ticket: the id and the last break had no report.
#[test]
fn a_lost_id_and_a_lost_last_break_are_reported() -> Result<(), Error> {
    let content = [named(&[soft(), comment("line", "q"), soft()])];
    let source = "| a |\n^ %% q\n";
    check(
        &[table(&content)],
        source,
        &[
            (FIELD, "/0/caption/0/attrs"),
            (NODE, "/0/caption/0/0"),
            (NODE, "/0/caption/0/2"),
        ],
    )?;
    check(
        &[section(&[table(&content)])],
        source,
        &[
            (NODE, "/0"),
            (FIELD, "/0/0/caption/0/attrs"),
            (NODE, "/0/0/caption/0/0"),
            (NODE, "/0/0/caption/0/2"),
        ],
    )
}

/// The second tree of the ticket: the caption reads back as a paragraph, which had no report.
#[test]
fn a_caption_that_reads_back_as_a_paragraph_is_reported() -> Result<(), Error> {
    let content = [paragraph(&[soft(), ruby(), soft(), text("b"), soft()])];
    let source = "| a |\n^\n  b\n";
    check(
        &[section(&[table(&content)])],
        source,
        &[
            (NODE, "/0"),
            (NODE, "/0/0/caption"),
            (NODE, "/0/0/caption/0/0"),
            (NODE, "/0/0/caption/0/1"),
            (NODE, "/0/0/caption/0/4"),
        ],
    )?;
    check(
        &[table(&content)],
        source,
        &[
            (NODE, "/0/caption"),
            (NODE, "/0/caption/0/0"),
            (NODE, "/0/caption/0/1"),
            (NODE, "/0/caption/0/4"),
        ],
    )
}

#[test]
fn the_attributes_of_a_caption_paragraph_are_reported_beside_other_losses() -> Result<(), Error> {
    let german = json!({"type": "paragraph", "lang": "de", "children": [ruby(), text("b")]});
    check(
        &[table(&[named(&[ruby(), text("a")]), german])],
        "| a |\n^ a\n\n  b\n",
        &[
            (FIELD, "/0/caption/0/attrs"),
            (NODE, "/0/caption/0/0"),
            (FIELD, "/0/caption/1/lang"),
            (NODE, "/0/caption/1/0"),
        ],
    )
}

/// The report of the caption stands for a break beside nothing that is written.
#[test]
fn the_break_of_an_empty_caption_has_no_report_of_its_own() -> Result<(), Error> {
    check(
        &[code(&[paragraph(&[ruby(), soft()])])],
        "```\nx\n```\n^\n",
        &[(NODE, "/0/caption"), (NODE, "/0/caption/0/0")],
    )
}

#[test]
fn the_reports_are_those_outside_of_the_section() -> Result<(), Error> {
    let emphasis = block("emphasis", &json!([text("x"), soft()]));
    let caps = block("small_caps", &json!([soft()]));
    let contents = [
        vec![named(&[text("b")])],
        vec![paragraph(&[comment("line", "q"), soft()])],
        vec![paragraph(&[ruby()])],
        vec![paragraph(&[ruby(), text("\r")])],
        vec![named(&[text("b\r"), soft()])],
        vec![paragraph(&[caps, text("*k*")])],
        vec![named(&[text("\n"), text("b\r"), soft()])],
        vec![paragraph(&[text("# h"), emphasis])],
        vec![
            paragraph(&[text("a")]),
            named(&[comment("line", "q"), text("b")]),
        ],
        vec![named(&[text("b"), text("{#z}")])],
    ];
    type Hold = fn(&[Value]) -> Value;
    let quote: Hold = |blocks| block("block_quote", &json!(blocks));
    let div: Hold = |blocks| block("div", &json!(blocks));
    let holders: [(Hold, &str); 4] = [
        (quote, "/children/0/children/0"),
        (div, "/children/0/children/0"),
        (item, "/children/0/children/0/children/0"),
        (hardbreaks, "/children/0/children/0"),
    ];
    for content in &contents {
        // An escape that the text does not need can stand in only one of the sources.
        let (_, outside) = caption_reports(&table(content), "/children/0")?;
        let below = section(&[table(content)]);
        let (_, inside) = caption_reports(&below, "/children/0/children/0")?;
        assert_eq!(inside, outside, "{content:?}");
        for (hold, path) in holders {
            let (_, outside) = caption_reports(&hold(&[table(content)]), path)?;
            let nested = format!("{path}/children/0");
            let (_, inside) = caption_reports(&hold(&[below.clone()]), &nested)?;
            assert_eq!(inside, outside, "{path} {content:?}");
        }
    }
    Ok(())
}

/// The losses below a section are no reason to leave out its own.
#[test]
fn a_section_is_reported_beside_the_losses_in_it() -> Result<(), Error> {
    let breaks = || paragraph(&[text("a"), soft(), soft()]);
    check(
        &[section(&[table(&[breaks()])])],
        "| a |\n^ a\n",
        &[
            (NODE, "/0"),
            (NODE, "/0/0/caption/0/1"),
            (NODE, "/0/0/caption/0/2"),
        ],
    )?;
    check(
        &[section(&[section(&[breaks()])])],
        "a\n",
        &[
            (NODE, "/0"),
            (NODE, "/0/0"),
            (NODE, "/0/0/0/1"),
            (NODE, "/0/0/0/2"),
        ],
    )
}

#[test]
fn each_caption_is_reported_at_its_own_place() -> Result<(), Error> {
    let tables = [
        table(&[named(&[text("b")])]),
        table(&[paragraph(&[text("c")])]),
        table(&[named(&[text("d")])]),
    ];
    check(
        &[section(&tables)],
        "| a |\n^ b\n\n| a |\n^ c\n\n| a |\n^ d\n",
        &[
            (NODE, "/0"),
            (FIELD, "/0/0/caption/0/attrs"),
            (FIELD, "/0/2/caption/0/attrs"),
        ],
    )?;
    let extension = json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [table(&[named(&[text("b")])])]});
    check(
        &[extension],
        "| a |\n^ b\n",
        &[(NODE, "/0"), (FIELD, "/0/fallback/0/caption/0/attrs")],
    )
}

#[test]
fn a_caption_that_reads_back_has_no_report() -> Result<(), Error> {
    let strong = block("strong", &json!([text("c")]));
    check(
        &[section(&[table(&[paragraph(&[text("b "), strong])])])],
        "| a |\n^ b *c*\n",
        &[(NODE, "/0")],
    )?;
    // The definition of the note stands outside of the section.
    let note = json!({"type": "footnote_ref", "namespace": "footnote", "key": "n"});
    let definition = json!({"type": "footnote", "namespace": "footnote", "key": "n",
        "children": [paragraph(&[text("d")])]});
    check(
        &[
            section(&[table(&[paragraph(&[text("b"), note])])]),
            definition,
        ],
        "| a |\n^ b[^n]\n\n[^n]: d\n",
        &[(NODE, "/0")],
    )
}

#[test]
fn the_captions_of_other_blocks_are_reported() -> Result<(), Error> {
    let content = [named(&[text("b")])];
    let quote = captioned(
        block("block_quote", &json!([paragraph(&[text("w")])])),
        &content,
    );
    let losses = [(NODE, "/0"), (FIELD, "/0/0/caption/0/attrs")];
    check(&[section(&[quote])], "> w\n^ b\n", &losses)?;
    check(&[section(&[code(&content)])], "```\nx\n```\n^ b\n", &losses)
}

/// The opener of the div makes a line end a hard break. A soft break in it gives it the form without one.
#[test]
fn the_line_ends_of_a_hardbreaks_div_are_kept() -> Result<(), Error> {
    let content = [comment("line", "q"), hard(), text("b")];
    let kept = code(&[paragraph(&content)]);
    let path = "/children/0/children/0";
    let below = format!("{path}/children/0");
    let (_, reports) =
        caption_reports(&hardbreaks(&[section(std::slice::from_ref(&kept))]), &below)?;
    assert_eq!(reports, []);
    let with_soft = |block: Value| hardbreaks(&[paragraph(&[text("a"), soft(), text("b")]), block]);
    let outside = caption_reports(&with_soft(kept.clone()), "/children/0/children/1")?;
    let inside = caption_reports(
        &with_soft(section(&[kept])),
        "/children/0/children/1/children/0",
    )?;
    assert_eq!(inside, outside);
    Ok(())
}

/// The space behind the text is written as one with it.
#[test]
fn a_text_in_front_of_a_non_breaking_space_is_reported_once() -> Result<(), Error> {
    for value in ["a\nb", "b\n\nc"] {
        let content = [paragraph(&[
            text(value),
            json!({"type": "non_breaking_space"}),
        ])];
        let outside = caption_reports(&code(&content), "/children/0")?;
        let inside = caption_reports(&section(&[code(&content)]), "/children/0/children/0")?;
        assert_eq!(inside, outside, "{value:?}");
    }
    Ok(())
}

/// Outside of the section the second bracket has an escape, so only the write below it loses the link.
#[test]
fn a_loss_that_an_escape_outside_prevents_stays_reported() -> Result<(), Error> {
    let link = json!({"type": "link", "href": "u", "children": [text("b c"), soft()]});
    let content = [paragraph(&[
        text("[a][k]"),
        link,
        json!({"type": "non_breaking_space"}),
    ])];
    let last = "/children/0/children/2".to_string();
    let (source, reports) = caption_reports(&table(&content), "/children/0")?;
    assert_eq!(source, "| a |\n^ \\[a]\\[k][b c\n  ](u)\u{a0}\n");
    assert_eq!(reports, [(NODE.to_string(), last.clone())]);
    let (source, reports) =
        caption_reports(&section(&[table(&content)]), "/children/0/children/0")?;
    assert_eq!(source, "| a |\n^ \\[a][k][b c\n  ](u)\u{a0}\n");
    let link = "/children/0/children/1".to_string();
    assert_eq!(
        reports,
        [(NODE.to_string(), link), (NODE.to_string(), last)]
    );
    Ok(())
}

/// A plain word of a caption reads back as an abbreviation where one is defined, also in a section.
#[test]
fn a_word_that_reads_as_an_abbreviation_is_reported() -> Result<(), Error> {
    for key in ["NASA", "New York"] {
        let term = json!({"type": "abbreviation_def", "namespace": "abbr", "key": key,
            "children": [text("t")]});
        let content = code(&[paragraph(&[text(key)])]);
        let losses = |block: &Value, children: &[Value]| {
            let blocks = json!({"type": "document", "astVersion": "3.0", "children": children});
            let tree = decode_tree(&blocks.to_string(), &TreeReadOptions::default())?;
            let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
            assert!(written.source.contains(&format!("^ {key}")), "{block}");
            Ok::<_, Error>(written.diagnostics.len())
        };
        let outside = losses(&content, &[content.clone(), term.clone()])?;
        let below = section(std::slice::from_ref(&content));
        assert_eq!(outside, 1);
        assert_eq!(losses(&below, &[below.clone(), term.clone()])?, 2);
        let both = section(&[content, term]);
        assert_eq!(losses(&both, std::slice::from_ref(&both))?, 2);
    }
    Ok(())
}

/// The report of the caption covers a break beside what writes nothing, and no break beside a written ruby.
#[test]
fn the_last_break_is_reported_beside_what_is_written() -> Result<(), Error> {
    let base = json!({"type": "ruby", "pairs": [{"type": "ruby_pair", "base": [text("x")], "annotation": [text("y")]}]});
    let content = paragraph(&[soft(), ruby(), soft(), base, soft()]);
    let (_, reports) = caption_reports(&table(&[content]), "/children/0")?;
    let last = (NODE.to_string(), "/children/0/children/4".to_string());
    assert!(reports.contains(&last), "{reports:?}");
    let empty = paragraph(&[block("emphasis", &json!([])), soft()]);
    let (_, reports) = caption_reports(&table(&[empty]), "/children/0")?;
    assert!(
        !reports
            .iter()
            .any(|(_, path)| path == "/children/0/children/1"),
        "{reports:?}"
    );
    Ok(())
}

fn note(blocks: &[Value]) -> Value {
    json!({"type": "footnote", "namespace": "footnote", "key": "n", "children": blocks})
}

fn classed(mut block: Value) -> Value {
    if let Some(fields) = block.as_object_mut() {
        fields.insert("attrs".into(), json!({"classes": ["c"]}));
    }
    block
}

fn heading(value: &str) -> Value {
    json!({"type": "heading", "level": 1, "children": [text(value)]})
}

/// An attribute line in front of an empty line reads as text, also behind another block that is lost.
#[test]
fn an_attribute_line_in_front_of_an_empty_line_is_reported() -> Result<(), Error> {
    let caps = |inline: Value| block("small_caps", &json!([inline]));
    let blocks = [
        named(&[caps(comment("line", "q"))]),
        named(&[caps(soft()), text("b")]),
    ];
    check(
        &[block("block_quote", &json!(blocks))],
        "> {#x}\n> %% q\n>\n> {#x}\n>\n> b\n",
        &[
            (FIELD, "/0/0/attrs"),
            (NODE, "/0/0/0"),
            (NODE, "/0/0/0/0"),
            (FIELD, "/0/1/attrs"),
            (NODE, "/0/1/0"),
        ],
    )?;
    check(
        &[note(&[heading("\r"), named(&[text("\n"), text("b")])])],
        "[^n]: = \r\n\n  {#x}\n\n  b\n",
        &[
            (NODE, "/0/0"),
            (FIELD, "/0/1/attrs"),
            (FIELD, "/0/1/0/value"),
        ],
    )
}

#[test]
fn an_attribute_line_is_told_from_the_same_line_of_another_block() -> Result<(), Error> {
    let blank = || classed(paragraph(&[text("\n"), text("b")]));
    let code = || json!({"type": "code_block", "value": "{.c}\n\nx\n"});
    let path = |at: usize| format!("/0/{at}/0/value");
    let written = "  {.c}\n\n  b\n";
    let fence = "  ```\n  {.c}\n\n  x\n  ```\n";
    check(
        &[note(&[heading("\r"), blank(), classed(heading("h"))])],
        &format!("[^n]: = \r\n\n{written}\n  {{.c}}\n  = h\n"),
        &[(NODE, "/0/0"), (FIELD, "/0/1/attrs"), (FIELD, &path(1))],
    )?;
    check(
        &[note(&[heading("\r"), code(), blank()])],
        &format!("[^n]: = \r\n\n{fence}\n{written}"),
        &[(NODE, "/0/0"), (FIELD, "/0/2/attrs"), (FIELD, &path(2))],
    )?;
    // An inline comment can end with the same braces.
    let comment = paragraph(&[text("a"), comment("line", "hi {.c}")]);
    check(
        &[note(&[heading("\r"), blank(), comment])],
        &format!("[^n]: = \r\n\n{written}\n  a %% hi {{.c}}\n"),
        &[(NODE, "/0/0"), (FIELD, "/0/1/attrs"), (FIELD, &path(1))],
    )?;
    // The line of the code stands in front of an empty line, and the attribute line does not.
    check(
        &[note(&[
            heading("\r"),
            code(),
            classed(paragraph(&[text("b")])),
        ])],
        &format!("[^n]: = \r\n\n{fence}\n  {{.c}}\n  b\n"),
        &[(NODE, "/0/0")],
    )
}
