//! C2-W-090: text that joins the sign behind it to a longer run (carve#8537, carve#8516, carve#8521).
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
        assert_eq!(write(source), lossless(expected), "{source:?}");
    }
}

#[test]
fn the_text_behind_the_sign_takes_no_backslash() {
    for behind in ["-", "=", "<", ">", "*", "+", "/", "| a", "</u"] {
        let source = format!("\\---->{behind}");
        assert_eq!(write(&source), lossless(&source));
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
        let written = (expected.to_owned(), losses);
        assert_eq!(format(source), written, "{source:?}");
        assert_eq!(write(source), written, "{source:?}");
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
