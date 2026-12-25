//! C2-W-088, carve#8757: the plain fallback repairs every leaf block, title and caption that did not read back.

use crate::written_source::{is_loss, written_as};
use carve::api::{self, Carve, FormatOptions, ParseOptions, TreeReadOptions, WriteOptions};
use serde_json::{Value, json};

fn format(source: &str) -> String {
    let written = Carve::new().format(source, &FormatOptions::default());
    written.expect("a format")
}

/// The tree of `source` written with neither its source nor its layout, and the paths of its losses.
fn write(source: &str) -> (String, Vec<String>) {
    let parsed = api::parse(source, &ParseOptions::default()).expect("a parse");
    write_tree(&api::encode_tree(&parsed))
}

fn write_tree(tree: &str) -> (String, Vec<String>) {
    let tree = api::decode_tree(tree, &TreeReadOptions::default());
    let written = Carve::new()
        .write_with_diagnostics(&tree.expect("a tree"), &WriteOptions::default())
        .expect("a write");
    let losses = written.diagnostics.iter();
    let losses = losses.filter(|d| is_loss(d.code.as_str()));
    let paths = losses.map(|d| d.path.clone().unwrap_or_default());
    (written.source, paths.collect())
}

#[test]
fn several_repairs_in_one_group_lose_nothing() {
    for source in [
        "- {*a \\</\\#x\\*}> b*}\n- {k=\\\"{\"}\n",
        "| {k=\\\"{\"} |\n^ {k=\\\"{\"}\n",
        "> x\\<a:b\\>=}\n^ <\\----\n",
        "- ![x](i)\n  ^ {k=\\\"{\"}\n- <\\----\n",
        "::: |\n\\{=x {*\\*}*}\n<\\----\n:::\n",
    ] {
        let (written, losses) = write(source);
        assert_eq!(losses, Vec::<String>::new(), "{source:?} -> {written:?}");
    }
}

#[test]
fn an_authored_source_comes_before_the_plain_fallback() {
    for source in [
        "== [a\n   \\| x |\n   b]{.k}\n",
        "== [a\n   # h\n   \\| x |\n   1. r\n   \\| x |]{.k}\n",
        ":: [a\n   \\| x |\n   b]{.k}\n: d\n",
        "[a\n\\| x |\nb]{.k}\n",
    ] {
        assert_eq!(format(source), source);
    }
}

/// C2-W-166: only what does not read back is escaped, so a second format finds nothing to take back.
#[test]
fn the_text_beside_a_failing_block_stays_as_it_is() {
    for (source, expected) in [
        (
            "> hi!\n>\n> x\\<a:b\\>=}\n>\n> [a\n> \\| x |\n> b]{.k}\n",
            "> hi!\n>\n> x\\<a:b\\>=}\n>\n> [a\n> \\| x \\|\n> b]{.k}\n",
        ),
        (
            "> hi!\n>\n> hi!\n>\n> x\\<a:b\\>=}\n>\n> [a\n> \\| x |\n> b]{.k}\n",
            "> hi!\n>\n> hi!\n>\n> x\\<a:b\\>=}\n>\n> [a\n> \\| x \\|\n> b]{.k}\n",
        ),
        (
            "> [<\\----][a] hi!\n>\n> <\\----\n",
            "> [\\<\\----][a] hi!\n>\n> \\<\\----\n",
        ),
        ("[<\\----][a] hi!", "[\\<\\----][a] hi!\n"),
        (
            "q? [<\\----][a] hi!\n\n[a]: /u\n",
            "q? [\\<\\----][a] hi!\n\n[a]: /u\n",
        ),
    ] {
        assert_eq!(write(source), (expected.to_owned(), Vec::new()));
        assert_eq!(format(expected), expected);
    }
}

#[test]
fn blocks_that_split_or_pair_with_the_next_one_lose_nothing() {
    for source in [
        "> x\\<a:b\\>=}\n>\n> [a\n> \\| `x |\n> x\\<a:b\\>=}`]{.k}\n>\n> | z |\n>\n> x\\<a:b\\>=}`]{.k}\n",
        "> {k=\\\"{\"}\n>\n> <\\----\n>\n> \\%%%\n>\n> <\\----\n>\n> [a\n> \\| x |\n> b]{.k}\n",
        "- [a]: /u!\n- <\\----\n",
    ] {
        let (written, losses) = write(source);
        assert_eq!(losses, Vec::<String>::new(), "{source:?} -> {written:?}");
        assert_eq!(format(&written), written, "{source:?}");
    }
}

/// The first write has no source to go by, the format of what it wrote has.
#[test]
fn a_second_format_changes_nothing() {
    for source in [
        "- . 1{/\\`/}\\`{\\\"`\\\\[`\n  . - \\*a\n",
        "| $ | | |\n| \\`}`a` | \\$\\` `` ` `` | *\\`\\\\`` ` |\n",
        "| `c`-`` ```$\\`\\  | ` |\n",
        "| ^[^[\\]\\[\\][^]{} | \\<\\---- |\n",
    ] {
        assert_eq!(format(source), source);
        let (written, losses) = write(source);
        assert_eq!(losses, Vec::<String>::new(), "{source:?} -> {written:?}");
        assert_eq!(format(&written), written, "{source:?}");
    }
}

/// The text's own quote opens the attribute shape, so its backslash frees the smart quote behind it.
#[test]
fn a_smart_quote_in_an_attribute_shape_is_kept() {
    let written = write("[]{k=\\\"{\"}^[[^][]\n");
    let expected = "\\[]{k=\\\"{\"}^[[^][]\n";
    assert_eq!(written, (expected.to_owned(), Vec::new()));
    for source in [
        "| {k=\\\"{\"}^[%%[^][] | b |\n",
        "| {k=\\\"{\"} |\n^ ^[[^][]\\{k=\\\"{\"}{k=\\\"{\"}\n",
        "| [a][b]^{k=\\\"{\"}[[[^][]\\{k=\\\"{\"} |\n^ }`a`$`x`^\n",
    ] {
        let (written, losses) = write(source);
        assert_eq!(losses, Vec::<String>::new(), "{source:?} -> {written:?}");
        assert_eq!(format(&written), written, "{source:?}");
    }
}

#[test]
fn a_smart_quote_keeps_its_spelling_in_every_slot() {
    for source in [
        "| {k=\\\"{\"}^[%%[^][] | b |\n",
        "| {k=\\\"{\"}`a`^[%%[^][] |\n",
        "| a |\n^ {k=\\\"{\"}^[%%[^][]\n",
        "= {k=\\\"{\"}^[%%[^][]\n",
        "| \\<name> | {k=\\\"{\"}^[%%[^][] |\n",
    ] {
        let (written, losses) = write(source);
        assert_eq!(losses, Vec::<String>::new(), "{source:?} -> {written:?}");
        assert_eq!(written_as(&written, source), source);
        assert_eq!(format(&written), written, "{source:?}");
    }
}

/// C2-W-124: the lost attribute of the quote does not hide that the quote itself is lost.
#[test]
fn a_smart_quote_with_a_lost_attribute_is_kept() {
    for source in ["= {k=\\\"{\"}^[%%[^][]\n", "{k=\\\"{\"}\n"] {
        let parsed = api::parse(source, &ParseOptions::default()).expect("a parse");
        let mut tree: Value = serde_json::from_str(&api::encode_tree(&parsed)).expect("a tree");
        let quote = &mut tree["children"][0]["children"][1];
        assert_eq!(quote["type"], "smart_punctuation");
        quote["attrs"] = json!({"keyValues": [["x", "y"]]});
        let lost = vec!["/children/0/children/1/attrs".to_owned()];
        let (written, losses) = write_tree(&tree.to_string());
        assert_eq!(
            (written_as(&written, source), losses),
            (source.to_owned(), lost)
        );
    }
}

/// Each cell reads back alone, and the backticks of two cells still pair.
#[test]
fn a_table_whose_cells_pair_with_each_other_is_kept() {
    for source in ["|\\``|``</\\#a>|", "|\\``|<-\\-``|"] {
        let (written, losses) = write(source);
        assert_eq!(losses, Vec::<String>::new(), "{source:?} -> {written:?}");
    }
}

/// C2-W-088: a list marker behind a comment fence opens an item in a list, which a quote does not show.
#[test]
fn an_item_with_fences_loses_nothing_beside_a_repaired_one() {
    let value = |text: &str| json!({"type": "text", "value": text});
    let mut lines = Vec::new();
    for line in ["intro", "```", "%%%", "- x"] {
        lines.extend([json!({"type": "soft_break"}), value(line)]);
    }
    let item = |inline: &[Value]| json!({"type": "list_item", "children": [{"type": "paragraph", "children": inline}]});
    let items = [item(&lines[1..]), item(&[value("<----")])];
    let list = json!({"type": "list", "marker": {"kind": "bullet", "char": "-"}, "spacing": "tight", "children": items});
    let tree =
        json!({"type": "document", "astVersion": "3.0", "srcByteLength": 0, "children": [list]});
    let (written, losses) = write_tree(&tree.to_string());
    assert_eq!(losses, Vec::<String>::new(), "{written}");
}

/// C2-W-117: a lost CR is the whole loss.
#[test]
fn a_text_that_lost_its_line_end_is_kept() {
    for source in [
        "> <\\----\n^ hello!\r",
        "> <\\----\r\n^ hello!\r",
        "- <\\----\n- hello!\r",
        "- <\\----\n- == hello!\r",
        "- <\\----\n- a\n\n  hello!\r",
    ] {
        let (written, _) = write(source);
        assert!(written.contains("hello"), "{source:?} -> {written:?}");
    }
}
