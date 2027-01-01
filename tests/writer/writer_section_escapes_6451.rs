//! C2-W-117: a section has no spelling, and what is in it is written as outside of it.
use crate::tree_losses::{NODE, block, check, extension, row, soft, text};
use carve::api::{
    Carve, EncodeOptions, Entry, Error, RenderOptions, SourceLayout, TreeReadOptions, WriteOptions,
    decode_tree, encode_tree_with, parse,
};
use serde_json::{Value, json};

/// Texts that read as something else without their escapes.
const TEXTS: [&str; 8] = [
    "\"q\"", "it's", "'b'", "a -- b", "a --- b", "x...", "[a][k]", "*b* `c`",
];

fn paragraph(content: &[Value]) -> Value {
    block("paragraph", &json!(content))
}

fn section(blocks: &[Value]) -> Value {
    block("section", &json!(blocks))
}

fn list(blocks: &[Value]) -> Value {
    json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
        "children": [block("list_item", &json!(blocks))]})
}

fn heading(content: &Value) -> Value {
    json!({"type": "heading", "level": 2, "children": [content]})
}

fn captioned(content: &[Value]) -> Value {
    let mut table = row(&[json!([text("a")])]);
    if let Some(fields) = table.as_object_mut() {
        fields.insert(
            "caption".into(),
            block("caption", &json!([paragraph(content)])),
        );
    }
    table
}

/// An extension without a source form, which is written as its fallback.
fn fallback(blocks: &[Value]) -> Value {
    json!({"type": "block_extension", "name": "x.y", "version": "1", "props": {"k": "v"},
        "children": [], "fallback": blocks})
}

fn document(blocks: &[Value]) -> Value {
    json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "x.y", "version": "1", "required": false, "slots": []}],
        "children": blocks})
}

/// The source of `blocks` and the paths of its reports.
fn written(blocks: &[Value]) -> Result<(String, Vec<String>), Error> {
    let tree = decode_tree(&document(blocks).to_string(), &TreeReadOptions::default())?;
    let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
    let paths = written.diagnostics.into_iter().filter_map(|loss| loss.path);
    Ok((written.source, paths.collect()))
}

/// The blocks that `source` reads as, without the fields that the parse gives.
fn read_back(source: &str) -> Result<Value, Error> {
    let tree = parse(source, &RenderOptions::default().parse_options())?;
    let mut options = EncodeOptions::default();
    options.positions = false;
    let tree: Value = serde_json::from_str(&encode_tree_with(&tree, options)).unwrap_or_default();
    Ok(tree.get("children").cloned().unwrap_or_default())
}

#[test]
fn a_text_below_a_section_reads_back() -> Result<(), Error> {
    for value in TEXTS {
        let own = paragraph(&[text(value)]);
        let (source, paths) = written(&[section(std::slice::from_ref(&own))])?;
        assert_eq!(read_back(&source)?, json!([own]), "{source}");
        // C2-W-167: nothing in the document uses the declared extension.
        assert_eq!(paths, ["/extensions", "/children/0"], "{source}");
    }
    Ok(())
}

#[test]
fn a_section_adds_no_change_in_any_place() -> Result<(), Error> {
    type Place = fn(&[Value]) -> Value;
    let places: [(Place, &str); 5] = [
        (|blocks| block("block_quote", &json!(blocks)), "children/0"),
        (|blocks| block("div", &json!(blocks)), "children/0"),
        (list, "children/0/children/0"),
        (section, "children/0"),
        (fallback, "fallback/0"),
    ];
    for value in TEXTS {
        for content in [
            paragraph(&[text(value)]),
            heading(&text(value)),
            captioned(&[text(value)]),
        ] {
            let own = std::slice::from_ref(&content);
            let (plain, _) = written(own)?;
            assert_eq!(written(&[section(own)])?.0, plain);
            for (place, step) in places {
                let (outside, _) = written(&[place(own)])?;
                assert_eq!(written(&[section(&[place(own)])])?.0, outside);
                let (inside, paths) = written(&[place(&[section(own)])])?;
                assert_eq!(inside, outside);
                let path = format!("/children/0/{step}");
                assert!(paths.contains(&path), "{path} in {paths:?}: {inside}");
            }
        }
    }
    Ok(())
}

/// The second form of the ticket.
#[test]
fn a_caption_below_a_section_has_the_escapes_of_its_brackets() -> Result<(), Error> {
    let span = json!({"type": "span", "attrs": {"id": "i"}, "children": [text("[a][k]")]});
    check(
        &[section(&[captioned(&[span])])],
        "| a |\n^ [\\[a\\]\\[k\\]]{#i}\n",
        &[(NODE, "/0")],
    )
}

#[test]
fn a_report_below_a_section_keeps_its_path() -> Result<(), Error> {
    let lost = extension(&json!([]), &json!([text("b")]));
    let ending = paragraph(&[text("\"c\""), soft(), lost]);
    let blocks = [
        section(&[paragraph(&[text("a")]), section(&[])]),
        section(&[section(std::slice::from_ref(&ending)), ending.clone()]),
        ending,
    ];
    check(
        &blocks,
        "a\n\n\\\"c\\\"\nb\n\n\\\"c\\\"\nb\n\n\\\"c\\\"\nb\n",
        &[
            (NODE, "/0"),
            (NODE, "/0/1"),
            (NODE, "/1"),
            (NODE, "/1/0"),
            (NODE, "/1/0/0/2"),
            (NODE, "/1/1/2"),
            (NODE, "/2/2"),
        ],
    )
}

#[test]
fn lists_beside_the_edge_of_a_section_stay_apart() -> Result<(), Error> {
    let item = |value| list(&[paragraph(&[text(value)])]);
    let (source, _) = written(&[section(&[item("a")]), item("b")])?;
    assert_eq!(source, written(&[item("a"), item("b")])?.0);
    let blocks = read_back(&source)?;
    assert_eq!(blocks.as_array().map(Vec::len), Some(2), "{source}");
    Ok(())
}

/// A fact of the layout record belongs to its node also where the node leaves a section.
#[test]
fn a_layout_record_follows_the_blocks_of_a_section() -> Result<(), Error> {
    let code = json!({"type": "thematic_break"});
    let tree = document(&[
        paragraph(&[text("a")]),
        section(&[paragraph(&[text("\"b\"")]), code]),
    ]);
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let mut options = WriteOptions::default();
    options.layout = Some(SourceLayout::from(json!({
        "version": 2, "encoding": "utf-8", "source": "", "lineEndings": "lf", "bom": false,
        "nodes": [
            {"path": "/children/1", "startOffset": 0, "endOffset": 0},
            {"path": "/children/1/children/0", "startOffset": 0, "endOffset": 0},
        ],
    })));
    let written = Carve::new().write_with_diagnostics(&tree, &options)?;
    assert_eq!(written.source, "a\n\n\\\"b\\\"\n\n***\n");
    Ok(())
}

/// A layout path that names no node of the tree gives no fact to a block that leaves a section.
#[test]
fn a_layout_path_without_a_node_stays_without_effect() -> Result<(), Error> {
    let quote = block("block_quote", &json!([paragraph(&[text("b")])]));
    let tree = document(&[section(&[paragraph(&[text("a")]), quote])]);
    let tree = decode_tree(&tree.to_string(), &TreeReadOptions::default())?;
    let fenced_at = |path: &str| {
        let mut options = WriteOptions::default();
        options.layout = Some(SourceLayout::from(json!({
            "version": 2, "encoding": "utf-8", "source": "", "lineEndings": "lf", "bom": false,
            "nodes": [{"path": path, "startOffset": 0, "endOffset": 0, "fenced": true}],
        })));
        let written = Carve::new().write_with_diagnostics(&tree, &options)?;
        Ok::<_, Error>(written.source)
    };
    assert_eq!(fenced_at("/children/1")?, "a\n\n> b\n");
    assert_ne!(fenced_at("/children/0/children/1")?, "a\n\n> b\n");
    Ok(())
}

/// The report of an extension that gave way to its fallback equals one with the same public fields.
#[test]
fn a_report_of_a_refused_source_holds_no_mark_of_the_writer() -> Result<(), Error> {
    let refused = json!({"type": "inline_extension", "name": "x.y", "version": "1", "props": {"k": "v"},
        "children": [], "fallback": [text("a")],
        "source": {"form": "inline", "name": "kbd", "body": "]["}});
    for blocks in [
        paragraph(std::slice::from_ref(&refused)),
        section(&[paragraph(&[refused])]),
    ] {
        let tree = decode_tree(
            &document(&[blocks]).to_string(),
            &TreeReadOptions::default(),
        )?;
        let written = Carve::new().write_with_diagnostics(&tree, &WriteOptions::default())?;
        assert!(!written.diagnostics.is_empty());
        for entry in written.diagnostics {
            let mut public = Entry::new(
                entry.code.clone(),
                entry.severity.clone(),
                entry.channel.clone(),
                entry.message.clone(),
            );
            public.path.clone_from(&entry.path);
            public.range.clone_from(&entry.range);
            assert_eq!(entry, public);
        }
    }
    Ok(())
}
