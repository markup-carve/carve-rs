//! The writer escapes of carve#8435, carve#8439, carve#8468 and carve#8491, each also stable on a second pass.

use carve::api::{Carve, FormatOptions};

fn format(source: &str) -> (String, Vec<(String, String)>) {
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .unwrap();
    let losses = result
        .diagnostics
        .iter()
        .map(|d| (d.code.to_string(), d.path.clone().unwrap_or_default()))
        .collect();
    (result.source, losses)
}

fn assert_formats(cases: &[(&str, &str)]) {
    for &(source, expected) in cases {
        for input in [source, expected] {
            assert_eq!(
                format(input),
                (expected.to_owned(), Vec::new()),
                "{input:?} of {source:?}"
            );
        }
    }
}

/// carve#8435, C2-W-125 row one: the brace whose attribute block swallowed a node takes the backslash, whatever else
/// stands on its line.
#[test]
fn a_brace_that_swallowed_a_node_takes_the_backslash() {
    assert_formats(&[
        ("--{k=\\[`}`", "--\\{k=[`}`\n"),
        ("...{k=\\[`}`", "...\\{k=[`}`\n"),
        ("--{k=\\*`}`", "--\\{k=*`}`\n"),
        ("a *b* {k=\\[`}`", "a *b* \\{k=[`}`\n"),
        ("- --{k=\\[`}` c", "- --\\{k=[`}` c\n"),
        ("--{k=\\[*}*", "--\\{k=[*}*\n"),
        ("*x* \\{#a}", "*x* \\{#a}\n"),
    ]);
}

/// The bare parse reads this line as an attribute line, not as text, so row one does not apply.
#[test]
fn an_attribute_line_of_the_bare_parse_keeps_its_escapes() {
    let source = "\\# h \\[^a]\n\\{#id #b\\}\nx `c` y\n";
    assert_formats(&[(source, source)]);
}

/// The search for the brace stays linear over a text that swallowed many nodes.
#[test]
fn many_swallowed_nodes_read_back() {
    let source = format!("--\\{{{}}}*x*\n", ["#a"; 400].join(" "));
    assert_formats(&[(&source, &source)]);
}

/// carve#8468, C2-W-088: a reported opener inside a bracket run takes its own bulk escape, also behind a strong or
/// emphasis that holds a text bracket.
#[test]
fn a_reported_opener_inside_a_run_takes_its_escape() {
    assert_formats(&[
        ("*\\[*\\[\\[x][]", "*\\[*\\[\\[x]\\[]\n"),
        ("*\\[a*\\[\\[x]\\[]", "*\\[a*\\[\\[x]\\[]\n"),
        ("/\\[/\\[\\[x]\\[]", "/\\[/\\[\\[x]\\[]\n"),
        ("*\\[*\\[\\[x]\\[y]", "*\\[*\\[\\[x]\\[y]\n"),
        ("*\\[*\\[[\\[x]\\[]", "*\\[*\\[[\\[x]\\[]\n"),
        // The second bracket of the strong's own run is neither first nor reported.
        ("*\\[\\[*\n\\[\\[x\\]\\[]", "*\\[[*\n\\[\\[x]\\[]\n"),
    ]);
}

/// carve#8439, C2-W-016, C2-W-022: a no-break space before a CR that ends the line is lost with that CR.
#[test]
fn a_no_break_space_before_a_final_cr_is_reported_with_it() {
    for (source, expected, space, cr) in [
        ("\\ \r", "\u{a0}\n", "0/children/0", "0/children/1"),
        ("\\ \r\r\n", "\u{a0}\n", "0/children/0", "0/children/1"),
        ("\\ \t\r", "\u{a0}\n", "0/children/0", "0/children/1"),
        (
            "\\ \r\r\n*b*",
            "\u{a0}\n*b*\n",
            "0/children/0",
            "0/children/1",
        ),
        ("a\\ \r", "a\u{a0}\n", "0/children/1", "0/children/2"),
        ("# \\ \r", "= \u{a0}\n", "0/children/0", "0/children/1"),
        (
            "> \\ \r\r\n> b",
            "> \u{a0}\n> b\n",
            "0/children/0/children/0",
            "0/children/0/children/1",
        ),
    ] {
        let losses = vec![
            (
                "structure-unspellable".to_owned(),
                format!("/children/{space}"),
            ),
            (
                "field-unspellable".to_owned(),
                format!("/children/{cr}/value"),
            ),
        ];
        assert_eq!(format(source), (expected.to_owned(), losses), "{source:?}");
    }
    // Neither of these CRs ends its line.
    assert_formats(&[
        ("|\\ \r|", "| \\ \r |\n"),
        ("\\ \r%% x", "\\ \r%% x\n"),
        ("*\\ \r*", "*\\ \r*\n"),
    ]);
}

/// carve#8448, carve#8491, C2-W-146: the writer escapes what lint reports, with the whitespace of the clauses.
#[test]
fn text_marks_use_the_whitespace_of_the_clauses() {
    assert_formats(&[
        ("<a\u{feff}>", "<a\u{feff}>\n"),
        ("<a\u{c}>", "<a\u{c}>\n"),
        ("<a b>", "\\<a b>\n"),
        ("/a\u{2003}", "\\/a\u{2003}\n"),
        ("x\u{2003}/a b", "x\u{2003}/a b\n"),
        ("x\u{a0}/a b", "x\u{a0}\\/a b\n"),
        (":::\u{a0}", "\\:::\u{a0}\n"),
        (":::\u{c}", "\\:::\u{c}\n"),
    ]);
}

/// C2-W-088, carve#8535: the opener of the text note takes the backslash and its closer none.
#[test]
fn a_text_note_behind_a_note_with_a_caret_link_escapes_its_opener() {
    let source = "^[A [^c](x)] ^\\[a\\][\\^b](u)\n";
    assert_formats(&[(source, "^[A [\\^c](x)] ^\\[a][\\^b](u)\n")]);
}
