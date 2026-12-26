//! C2-W-016, C2-W-117: a blank line ends the block, so a code span is written with a space for each of its line feeds
//! and the value is reported.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};

const VALUE: &str = "field-unspellable /0/0/0/value";

/// The source of a document of `children` and its losses, each path without its `children` steps.
fn write(children: &Value) -> (String, Vec<String>) {
    let tree = json!({ "type": "document", "astVersion": "3.0", "children": children });
    let tree = api::decode_tree(&tree.to_string(), &api::TreeReadOptions::default())
        .expect("a valid tree");
    let written = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("a write");
    let losses = written.diagnostics.iter().map(|entry| {
        let path = entry.path.as_deref().unwrap_or("");
        format!("{} {}", entry.code, path.replace("/children", ""))
    });
    (written.source, losses.collect())
}

fn code(value: &str) -> Value {
    json!({ "type": "code", "value": value })
}

fn block(kind: &str, children: &Value) -> Value {
    json!({ "type": kind, "children": children })
}

#[test]
fn each_line_feed_of_a_blank_line_is_written_as_a_space() {
    for (value, span) in [
        ("a\n\nb", "`a  b`"),
        ("a\n \nb", "`a   b`"),
        ("a\n\t\nb", "`a \t b`"),
        ("a\n\r\nb", "`a \r b`"),
        ("a\n\n\nb", "`a   b`"),
        ("\n\nb", "`  b`"),
        ("\n\n", "`  `"),
        ("a\nb\n\nc\nd", "`a\nb  c\nd`"),
        ("a\n\n%% x\nb", "`a  %% x\nb`"),
        ("a\n\n```\n\nb", "`a  ```  b`"),
        ("`\n\nb`", "`` `  b` ``"),
    ] {
        let same = block("paragraph", &json!([{ "type": "text", "value": "same" }]));
        let (source, losses) = write(&json!([block("paragraph", &json!([code(value)])), same]));
        assert_eq!(source, format!("{span}\n\nsame\n"), "{value:?}");
        assert_eq!(losses, ["field-unspellable /0/0/value"], "{value:?}");
    }
}

#[test]
fn the_joined_lines_are_checked_again() {
    let (source, losses) = write(&json!([block(
        "paragraph",
        &json!([code("a\n|x\n\ny|\nz")])
    )]));
    assert_eq!(source, "`a |x  y|\nz`\n");
    assert_eq!(losses, ["field-unspellable /0/0/value"]);
}

#[test]
fn the_span_stays_in_each_block() {
    let span = || json!([code("a\n\nb")]);
    let paragraph = || json!([block("paragraph", &span())]);
    let line = |value: &str| json!([block("line", &json!([code(value)]))]);
    let node = "structure-unspellable /0/0/0";
    let strong = json!([block("strong", &span())]);
    for (tree, expected, loss) in [
        (block("block_quote", &paragraph()), "> `a  b`\n", VALUE),
        (block("paragraph", &strong), "*`a  b`*\n", VALUE),
        (
            block("line_block", &line("a\n\nb")),
            "::: |\n`a  b`\n:::\n",
            VALUE,
        ),
        (
            block("line_block", &line("a\n\nb\nc")),
            "::: |\n`a  b\nc`\n:::\n",
            node,
        ),
    ] {
        let (source, losses) = write(&json!([tree]));
        assert_eq!(source, expected);
        assert_eq!(losses, [loss], "{expected:?}");
    }
}

#[test]
fn adjacent_spans_in_a_line_block_with_another_line_feed_are_both_lost() {
    let line = block("line", &json!([code("a\n\nb"), code("c\nd")]));
    let (source, losses) = write(&json!([block("line_block", &json!([line]))]));
    assert_eq!(source, "::: |\n`a  bc\nd`\n:::\n");
    let node = "structure-unspellable /0/0";
    assert_eq!(losses, [format!("{node}/0"), format!("{node}/1")]);
}

#[test]
fn adjacent_spans_are_joined_as_one_value() {
    let node = "structure-unspellable /0/1";
    let value = "field-unspellable /0/0/value";
    for (first, second, expected, lost) in [
        ("a\n\nb", "c", "`a  bc`\n", vec![value, node]),
        ("a\n", "\nb", "`a  b`\n", vec![node]),
        ("a", "b\n\nc", "`ab  c`\n", vec![node]),
    ] {
        let spans = json!([code(first), code(second)]);
        let (source, losses) = write(&json!([block("paragraph", &spans)]));
        assert_eq!(source, expected);
        assert_eq!(losses, lost, "{expected:?}");
    }
}

#[test]
fn a_math_span_keeps_its_blank_line() {
    let math = json!([{ "type": "math", "display": false, "value": "a\n\nb" }]);
    let (source, losses) = write(&json!([block("paragraph", &math)]));
    assert_eq!(source, "$`a\n\nb`\n");
    assert_eq!(losses, ["structure-unspellable /0/0"]);
}

#[test]
fn text_behind_a_span_does_not_make_it_a_raw_inline() {
    let suffix = json!({ "type": "text", "value": "{=html} *y*" });
    let value = "field-unspellable /0/0/value";
    for (spans, expected, lost) in [
        (vec!["a\n\n<b>"], "`a  <b>`", vec![value]),
        (
            vec!["a\n\n<b>", "c"],
            "`a  <b>c`",
            vec![value, "structure-unspellable /0/1"],
        ),
        (
            vec!["a", "<b>", "c"],
            "`a<b>c`",
            vec!["structure-unspellable /0/1", "structure-unspellable /0/2"],
        ),
    ] {
        let mut children: Vec<_> = spans.into_iter().map(code).collect();
        children.push(suffix.clone());
        let (source, losses) = write(&json!([block("paragraph", &json!(children))]));
        assert_eq!(source, format!("{expected}\\{{=html}} \\*y*\n"));
        assert_eq!(losses, lost, "{expected:?}");
    }
}

#[test]
fn spans_that_a_raw_inline_takes_are_lost_themselves() {
    let raw = json!({ "type": "raw_inline", "format": "html", "value": "<b>" });
    for spans in [vec!["a\n\nb"], vec!["a", "b"]] {
        let count = spans.len();
        let mut children: Vec<_> = spans.into_iter().map(code).collect();
        children.push(raw.clone());
        let (_, losses) = write(&json!([block("paragraph", &json!(children))]));
        let lost = (0..count).map(|at| format!("structure-unspellable /0/{at}"));
        assert_eq!(losses, lost.collect::<Vec<_>>());
    }
}
