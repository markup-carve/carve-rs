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
