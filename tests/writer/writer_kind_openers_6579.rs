use carve::api::{Carve, FormatOptions};

fn assert_fmt(cases: &[(&str, &str)]) {
    let carve = Carve::new();
    for &(source, expected) in cases {
        let formatted = carve.format(source, &FormatOptions::default()).unwrap();
        assert_eq!(formatted, expected, "fmt {source:?}");
        assert_eq!(
            carve.format(expected, &FormatOptions::default()).unwrap(),
            expected,
            "stable {expected:?}"
        );
    }
}

// carve#6577: a reported `{` at the block start has the line kind, so the brace of a text `{}` stays bare.
#[test]
fn block_start_brace_reports_its_line_kind() {
    assert_fmt(&[("{--{}\\-}\n", "\\{--{}-}\n")]);
}

// carve#6787: the verified bulk candidate keeps the caret escape behind an escaped brace (C2-W-088).
#[test]
fn caret_behind_escaped_brace_keeps_its_escape() {
    assert_fmt(&[
        (
            "{^\\{^^}{^{^{^^{^{^x^}^}^}^}^}^}\n",
            "{^\\{\\^^}{^{^{^^{^{^x^}^}^}^}^}^}\n",
        ),
        (
            "{^\\{^^}{^{^{^^{^{^x^}^}^}^}^}^}^}\n",
            "{^\\{^^}{^{^{^^{^{^x^}^}^}^}^}^}^}\n",
        ),
        (
            "{^\\{\\^\\{^^}{^{^{^^{^{^x^}^}^}^}^}^}\n",
            "{^\\{^\\{\\^^}{^{^{^^{^{^x^}^}^}^}^}^}\n",
        ),
    ]);
}

// carve#7539 ruling: a text bracket that opens a construct in a note reports the `[` kind, so every potential `[`
// opener of the block takes the escape; a `]` that would end the note early keeps its case-five escape (C2-W-125).
#[test]
fn note_bracket_construct_reports_bracket_kind() {
    assert_fmt(&[
        ("^[[a](b)\\[a]\\[b]]\n", "^[[a](b)\\[a]\\[b]]\n"),
        ("^[[a](b)\\[a][b]]\n", "^[[a](b)\\[a]\\[b]]\n"),
        ("^[[*g* *x*]\\[a]]\n", "^[\\[*g* *x*\\]\\[a]]\n"),
        ("^[[*g* *x*]\\(tm)]\n", "^[\\[*g* *x*\\]\\(tm)]\n"),
    ]);
}

// carve#6565: the complete candidate and the reported-opener fallback do not read back, so the authored block stays
// (C2-W-088); in a table cell too.
#[test]
fn unclosed_note_bracket_takes_the_authored_block() {
    assert_fmt(&[
        ("^[^[,^[^[[^\\[]]]\n", "^[^[,^[^[[^\\[]]]\n"),
        ("^[[^[^\\[]]]\n", "^[\\[^[^[]]]\n"),
        ("| ^[^[,^[^[[^\\[]]] |\n", "| ^[^[,^[^[[^\\[]]] |\n"),
    ]);
}

// carve#6901: the authored content of a code span line starts with no blank (C2-I-002, C2-W-022).
#[test]
fn authored_code_span_line_drops_its_indent() {
    let source = format!("{}[][]`\n `]\\[]\n", "[*".repeat(100));
    let expected = format!("{}[][]`\n`]\\[]\n", "[*".repeat(100));
    assert_fmt(&[(source.as_str(), expected.as_str())]);
}

// carve#6725: a `>` before a non-blank on a lazy label line is label text, kept with its line break (C2-W-127).
#[test]
fn lazy_label_line_keeps_its_quote_mark_text() {
    assert_fmt(&[("> [][\n>]\n", "> [][\n> >]\n")]);
}

// carve#6565: the C2-W-125 rows of a missing note match carve-js: a sigil escape serves a footnote reference only,
// and a bare brace before the node is the last one of the text run before it, where the parse holds only text.
#[test]
fn missing_note_rows_follow_the_reference_engine() {
    assert_fmt(&[
        ("^[^,^[{-^[[^\\[]]\n", "^[^,^[\\{-^[\\[^[]]\n"),
        (
            "^[^,^[{-^[[^\\[]]\n^[^,^[{-^[[^\\[]]\n",
            "^[^,^[{-^[\\[^[]]\n^[^,^[{-^[\\[^[]]\n",
        ),
    ]);
}

// carve-rs#5596: Stage B applies the first applicable C2-W-125 row and takes no trial round, so a note beside a text
// `^[` reaches the authored block (C2-W-088) and an unpaired closer is not escaped.
#[test]
fn stage_b_takes_no_trial_round() {
    assert_fmt(&[
        ("^[^[^[](b),^[^[[^\\[]]]]\n", "^[^[^[](b),^[^[[^\\[]]]]\n"),
        ("[[*g* *x+]\\{^[a]]\n", "[[*g* *x+]\\{^[a]]\n"),
        (
            "^[{^\\{^}{^{^{[a]^^{^{^x^}^}^}^}^}^}]\n",
            "^[{^\\{^}{^{^{\\[a\\]^^{^{^x^}^}^}^}^}^}]\n",
        ),
    ]);
}

// carve-rs#5593: once the bare parse reports a text bracket past the depth cap, its kind applies to
// every bracket opener in the leaf block (C2-W-088), including those before the cap.
#[test]
fn capped_bracket_kind_covers_whole_leaf() {
    let source = format!("{}[][]`\n `]\\[]\n", "[*".repeat(101));
    let expected = format!("{}\\[]\\[]`\n`]\\[]\n", "\\[*".repeat(101));
    assert_fmt(&[(source.as_str(), expected.as_str())]);
    let neighboring = format!("{}[][]`\n `]\\[]\n", "[*".repeat(102));
    let neighboring_expected = format!("{}[][]`\n`]\\[]\n", "[*".repeat(102));
    assert_fmt(&[(neighboring.as_str(), neighboring_expected.as_str())]);
    let adjacent = format!("{source}a[[\n");
    let adjacent_expected = format!("{expected}a\\[[\n");
    assert_fmt(&[(adjacent.as_str(), adjacent_expected.as_str())]);
    let separate_leaf = format!(
        "> [hello] {}\n>\n> \\[a](b)\n",
        "*x* ".repeat(100).trim_end()
    );
    assert_fmt(&[(separate_leaf.as_str(), separate_leaf.as_str())]);
}

// carve-rs#5860: a reported bracket kind also spans text split across inline nodes below the entry cap.
#[test]
fn below_cap_bracket_kind_covers_whole_leaf() {
    for count in [2, 4, 96, 98] {
        let source = format!("{}[][]`\n `]\\[]\n", "[*".repeat(count));
        let expected = format!("{}\\[]\\[]`\n`]\\[]\n", "\\[*".repeat(count));
        assert_fmt(&[(source.as_str(), expected.as_str())]);
    }
}
