//! C2-W-117 (carve#8847): a pair, a heading or a caption around an extension that writes nothing is left out and lost.
use crate::tree_losses::{FIELD, NODE, block, check, extension, text};
use carve::api::{Carve, Error, FormatOptions};
use serde_json::{Value, json};

const PAIRS: [&str; 8] = [
    "strong",
    "emphasis",
    "underline",
    "highlight",
    "superscript",
    "subscript",
    "insert",
    "delete",
];

fn paragraph(content: &[Value]) -> Value {
    block("paragraph", &json!(content))
}

fn heading(content: &[Value]) -> Value {
    json!({"type": "heading", "level": 2, "children": content})
}

fn caps() -> Value {
    block("small_caps", &json!([]))
}

/// An extension whose source `:kbd[a]]` does not read back.
fn refused(fallback: &Value) -> Value {
    json!({"type": "inline_extension", "name": "x.y", "version": "1", "children": [], "fallback": fallback,
        "source": {"form": "inline", "name": "kbd", "body": "a]"}})
}

/// Each extension that writes nothing, with the lost nodes in it.
fn nothing() -> Vec<(Value, Vec<&'static str>)> {
    let none = json!([]);
    vec![
        (extension(&none, &none), vec![]),
        (refused(&none), vec![]),
        (extension(&none, &json!([text("")])), vec![]),
        (extension(&none, &json!([caps()])), vec!["/fallback/0"]),
        (refused(&json!([caps()])), vec!["/fallback/0"]),
    ]
}

/// Checks `blocks` with the nodes at `lost` and what `inside` names below the last of them, and that `fmt` keeps the
/// source.
fn check_lost(blocks: &[Value], source: &str, lost: &[&str], inside: &[&str]) -> Result<(), Error> {
    let extension = lost.last().copied().unwrap_or_default();
    let below = inside.iter().map(|below| format!("{extension}{below}"));
    let paths: Vec<_> = lost.iter().map(ToString::to_string).chain(below).collect();
    let losses: Vec<_> = paths.iter().map(|path| (NODE, path.as_str())).collect();
    check(blocks, source, &losses)?;
    let formatted = Carve::new().format(source, &FormatOptions::default())?;
    assert_eq!(formatted, source);
    Ok(())
}

#[test]
fn a_pair_is_left_out() -> Result<(), Error> {
    for (node, inside) in nothing() {
        for kind in PAIRS {
            let pair = block(kind, &json!([node]));
            let content = [text("a "), pair, text(" b")];
            check_lost(
                &[paragraph(&content)],
                "a  b\n",
                &["/0/1", "/0/1/0"],
                &inside,
            )?;
        }
        let nested = block("strong", &json!([block("emphasis", &json!([node]))]));
        let lost = ["/0/1", "/0/1/0/0"];
        check_lost(&[paragraph(&[text("a"), nested])], "a\n", &lost, &inside)?;
    }
    Ok(())
}

#[test]
fn a_heading_is_left_out() -> Result<(), Error> {
    let around = |node: Value| [paragraph(&[text("a")]), node, paragraph(&[text("b")])];
    for (node, inside) in nothing() {
        check_lost(
            &around(heading(&[node])),
            "a\n\nb\n",
            &["/1", "/1/0"],
            &inside,
        )?;
    }
    check_lost(
        &around(heading(&[text(" "), caps()])),
        "a\n\nb\n",
        &["/1"],
        &[],
    )
}

#[test]
fn a_caption_is_left_out() -> Result<(), Error> {
    for (node, inside) in nothing() {
        let image = |content: Value| {
            json!({"type": "paragraph", "role": "image",
            "children": [{"type": "image", "src": "u", "alt": "x"}],
            "caption": block("caption", &json!([paragraph(&[content])]))})
        };
        for kind in ["strong", "small_caps"] {
            let content = image(block(kind, &json!([node])));
            let lost = ["/0/caption", "/0/caption/0/0", "/0/caption/0/0/0"];
            check_lost(&[content], "![x](u)\n", &lost, &inside)?;
        }
    }
    Ok(())
}

#[test]
fn an_item_or_a_term_around_a_pair_is_a_comment() -> Result<(), Error> {
    for (node, inside) in nothing() {
        let pair = block("emphasis", &json!([node]));
        let item = block(
            "list_item",
            &json!([paragraph(std::slice::from_ref(&pair))]),
        );
        let list = json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight",
            "children": [item]});
        check_lost(
            &[list],
            "- %%\n",
            &["/0/0", "/0/0/0/0", "/0/0/0/0/0"],
            &inside,
        )?;
        // C2-W-057: the loss of the term covers what it held.
        let entries = json!([
            block("definition_term", &json!([pair])),
            block("definition_description", &json!([paragraph(&[text("a")])])),
        ]);
        let terms = block("definition_list", &entries);
        check_lost(&[terms], ":: %%\n: a\n", &["/0/0"], &[])?;
    }
    Ok(())
}

/// The marker of a footnote alone reads back as a paragraph.
#[test]
fn a_footnote_without_content_is_lost() -> Result<(), Error> {
    let reference = json!({"type": "footnote_ref", "key": "n", "namespace": "footnote"});
    let note = |content: Value| json!({"type": "footnote", "key": "n", "namespace": "footnote", "children": [paragraph(&[content])]});
    for (node, inside) in nothing() {
        let pair = block("strong", &json!([node]));
        for (content, lost) in [
            (node, vec!["/1", "/1/0/0"]),
            (pair, vec!["/1", "/1/0/0", "/1/0/0/0"]),
        ] {
            let host = paragraph(&[text("a"), reference.clone()]);
            check_lost(&[host, note(content)], "a[^n]\n\n[^n]:\n", &lost, &inside)?;
        }
    }
    Ok(())
}

#[test]
fn the_block_behind_it_stays_in_a_footnote_and_a_quote() -> Result<(), Error> {
    let reference = json!({"type": "footnote_ref", "key": "n", "namespace": "footnote"});
    for (node, inside) in nothing() {
        let pair = paragraph(&[block("strong", &json!([node]))]);
        let blocks = json!([pair, paragraph(&[text("b")])]);
        let host = paragraph(&[text("a"), reference.clone()]);
        let note =
            json!({"type": "footnote", "key": "n", "namespace": "footnote", "children": blocks});
        let lost = ["/1/0", "/1/0/0", "/1/0/0/0"];
        check_lost(&[host, note], "a[^n]\n\n[^n]: b\n", &lost, &inside)?;
        let quote = block("block_quote", &blocks);
        let below = inside.iter().map(|below| format!("/0/0/0/0{below}"));
        let paths: Vec<_> = ["/0/0/0", "/0/0/0/0"]
            .map(String::from)
            .into_iter()
            .chain(below)
            .collect();
        let losses: Vec<_> = paths.iter().map(|path| (NODE, path.as_str())).collect();
        check(&[quote], ">\n>\n> b\n", &losses)?;
    }
    Ok(())
}

#[test]
fn a_pair_behind_one_that_is_left_out_stays() -> Result<(), Error> {
    for (node, inside) in nothing() {
        let content = [
            block("strong", &json!([node])),
            block("strong", &json!([text("r")])),
        ];
        check_lost(
            &[paragraph(&content)],
            "*r*\n",
            &["/0/0", "/0/0/0"],
            &inside,
        )?;
    }
    Ok(())
}

/// C2-I-026: a braced comment counts as nothing, so the blank before it stands at the closer.
#[test]
fn a_pair_that_ends_in_a_comment_of_a_fallback_is_braced() -> Result<(), Error> {
    let comment = json!({"type": "comment", "form": "braced", "value": "c"});
    let node = extension(&json!([]), &json!([comment]));
    let pair = block("emphasis", &json!([text("b "), node]));
    let content = [paragraph(&[pair, text(" a")])];
    check_lost(&content, "{/b {% c %}/} a\n", &["/0/0/1"], &[])
}

/// C2-X-023: the loss of a text in the fallback does not stand for that of the block extension around it.
#[test]
fn a_block_extension_written_as_its_fallback_is_lost_itself() -> Result<(), Error> {
    let first = paragraph(&[text(" "), text("a")]);
    let held = json!({"type": "block_extension", "name": "x.y", "version": "1", "children": [],
        "fallback": [first, paragraph(&[text("b")])]});
    let behind = paragraph(&[extension(&json!([]), &json!([text("  ")]))]);
    let quote = block("block_quote", &json!([held, behind]));
    let lost = [
        (NODE, "/0/0"),
        (FIELD, "/0/0/fallback/0/0/value"),
        (NODE, "/0/1/0"),
    ];
    check(&[quote], ">  a\n>\n> b\n>\n>\n", &lost)
}
