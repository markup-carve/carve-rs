//! C2-W-090: text that joins the sign behind it to a longer run (carve#8537, carve#8516, carve#8521).
use crate::written_source::written_as;
use carve::api::{self, Carve, Entry, FormatOptions, ParseOptions, TreeReadOptions, WriteOptions};

type Written = (String, Vec<String>);

fn paths(diagnostics: &[Entry]) -> Vec<String> {
    diagnostics
        .iter()
        .map(|d| format!("{} {}", d.code, d.path.as_deref().unwrap_or_default()))
        .collect()
}

fn format(source: &str) -> Written {
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .unwrap();
    (result.source, paths(&result.diagnostics))
}

/// The tree of `source` written with neither its source nor its layout.
fn write(source: &str) -> Written {
    let parsed = api::parse(source, &ParseOptions::default()).unwrap();
    let tree = api::decode_tree(&api::encode_tree(&parsed), &TreeReadOptions::default()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    (result.source, paths(&result.diagnostics))
}

fn lossless(source: &str) -> Written {
    (format!("{source}\n"), Vec::new())
}

#[test]
fn a_joined_sign_is_spelled_without_its_source() {
    for (source, expected) in [
        ("\\---->", "\\---->"),
        ("a\\---->b", "a\\---->b"),
        ("\\----> \\---->", "\\----> \\---->"),
        ("\\====>", "\\====>"),
        ("\\<----", "\\<----"),
        ("<\\----", "<\\----"),
        ("<\\---->", "<\\---->"),
        ("\\-\\--->", "-\\--->"),
        ("\\-\\-\\--->", "-\\-\\--->"),
        ("\\-\\-\\-\\--->", "-\\--\\--->"),
        ("=\\===>", "=\\===>"),
        ("- *x \\---->*", "- *x \\---->*"),
        ("| \\----> |", "| \\----> |"),
        ("::: |\n\\---->\n:::", "::: |\n\\---->\n:::"),
        ("= <u> \\---->", "= \\<u> \\---->"),
        ("x\\*y \\---->", "x*y \\---->"),
        ("{\\---->", "\\{\\---->"),
    ] {
        let (written, lost) = write(source);
        let expected = lossless(expected);
        assert_eq!(
            (written_as(&written, &expected.0), lost),
            expected,
            "{source:?}"
        );
    }
}

#[test]
fn the_text_behind_the_sign_takes_no_backslash() {
    for behind in ["-", "=", "<", ">", "*", "+", "/", "| a", "</u"] {
        let source = format!("\\---->{behind}");
        let (written, lost) = write(&source);
        let expected = lossless(&source);
        assert_eq!((written_as(&written, &expected.0), lost), expected);
    }
}

#[test]
fn another_loss_leaves_the_sign_alone() {
    for (source, expected, loss) in [
        ("\\---->\na\r", "\\---->\na\r\n", "3/value"),
        (
            "\\---->\n![x\r\r\ny](u)",
            "\\---->\n![x\r\ny](u)\n",
            "3/alt",
        ),
        ("\\---->\nx\\\r", "\\---->\nx\\\\\r\n", "3/value"),
        ("=  \\<u> \\---->\r", "= \\<u> \\---->\r\n", "2/value"),
        (
            "\\-\\-\\-\\---->\n![x\r\r\ny](u)",
            "-\\--\\---->\n![x\r\ny](u)\n",
            "3/alt",
        ),
        ("\r\r\na\\---->", "\r\na\\---->\n", "0/value"),
    ] {
        let losses = vec![format!("field-unspellable /children/0/children/{loss}")];
        // The CR of a CRLF is part of the line ending when it is read back (C2-B-010).
        let read = |source: &str| source.replace("\r\n", "\n");
        let crs = expected.matches("\r\n").count();
        let expected = (read(expected), losses);
        for (written, lost) in [format(source), write(source)] {
            assert_eq!(written.matches("\r\n").count(), crs, "{source:?}");
            let written = written_as(&read(&written), &expected.0);
            assert_eq!((written, lost), expected, "{source:?}");
        }
    }
}

/// C2-W-146: the bytes of a restored block stay, also a bare tag and an escape that nothing needs.
#[test]
fn an_authored_spelling_that_reads_back_stays() {
    for source in [
        "= <u> \\---->",
        "x <u> \\----> y",
        "x\\*y \\---->",
        "^ \\---->",
        "::: |\n| \\---->\n:::",
        "\\-\\--->",
    ] {
        assert_eq!(format(source), lossless(source));
    }
}

#[test]
fn a_field_lost_beside_the_sign_stays_reported() {
    let json = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[
        {"type":"text","value":"-"},
        {"type":"smart_punctuation","kind":"long_rightwards_arrow","glyph":"⟶","source":"--->"},
        {"type":"text","value":"x","metadata":{"title":[{"type":"text","value":"t"}]}},
        {"type":"soft_break"}]}]}"#;
    let tree = api::decode_tree(json, &TreeReadOptions::default()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert!(result.source.starts_with("\\---->x\n"));
    assert_eq!(
        paths(&result.diagnostics),
        [
            "field-unspellable /children/0/children/2/metadata",
            "structure-unspellable /children/0/children/3",
        ]
    );
}

#[test]
fn an_attribute_lost_beside_the_sign_is_reported_once() {
    let parsed = api::parse("{aligns=left}\n| \\----> |\n", &ParseOptions::default()).unwrap();
    let mut tree: serde_json::Value = serde_json::from_str(&api::encode_tree(&parsed)).unwrap();
    tree["children"][0]["attrs"] = serde_json::json!({"keyValues": [["aligns", "right"]]});
    let tree = api::decode_tree(&tree.to_string(), &TreeReadOptions::default()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert!(result.source.contains("\\---->"), "{}", result.source);
    assert_eq!(
        paths(&result.diagnostics),
        ["field-unspellable /children/0/attrs/keyValues/0"]
    );
}

/// The signs of one paragraph are found in one pass over its children.
#[test]
fn a_long_paragraph_with_a_loss_stays_linear() {
    let time = |n: usize| {
        let source = format!("{}x\r", "a... ".repeat(n));
        let start = std::time::Instant::now();
        write(&source);
        start.elapsed()
    };
    let least = |n: usize| (0..3).map(|_| time(n)).min().unwrap();
    let (small, large) = (least(1000), least(4000));
    assert!(large < small * 9, "{small:?} {large:?}");
}
