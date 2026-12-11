use carve::api::{Carve, ParseOptions, WriteOptions};

fn assert_writes(cases: &[(&str, &str)]) {
    let carve = Carve::new();
    let options = WriteOptions::default();
    for &(source, expected) in cases {
        let tree = carve.parse(source, &ParseOptions::default()).unwrap();
        assert_eq!(
            carve.write(&tree, &options).unwrap(),
            expected,
            "{source:?}"
        );
        assert_eq!(
            carve
                .format(expected, &carve::api::FormatOptions::default())
                .unwrap(),
            expected,
            "{expected:?}"
        );
    }
}

/// carve-rs#4766: the link fallback compares the round again with the respell steps unspent.
#[test]
fn brace_before_strong_in_link_text_takes_the_backslash() {
    assert_writes(&[
        ("[x\\{*a*]()\n", "[x\\{*a*]()\n"),
        ("[{{*a*}]()\n", "[\\{*a*]()\n"),
    ]);
}

/// carve-rs#4763: C2-B-224 does not list a footnote label, so its key keeps `\|`.
#[test]
fn footnote_label_in_cell_keeps_the_escaped_pipe() {
    assert_writes(&[
        ("|[^\\|]|\n", "| [^\\|] |\n"),
        ("|[^a\\|b]| x |\n", "| [^a\\|b] | x |\n"),
    ]);
}

/// carve#6575: a code span that opens in a note or span and closes behind it is repaired by kind (C2-W-088).
#[test]
fn backtick_behind_note_or_span_takes_the_backslash() {
    assert_writes(&[
        ("^[\\` ];`\n", "^[\\` ];\\`\n"),
        ("^[\\`^]`\n", "^[\\`^]\\`\n"),
        ("[\\` ]{.c};`\n", "[\\` ]{.c};\\`\n"),
    ]);
}

/// carve#7701: the code span opened in the link text reports its kind; formatting keeps the authored source. The
/// supplied tree has no sidecar, and the kind rescue of C2-W-088 writes it without loss (carve#7872, ruling B).
#[test]
fn backtick_in_link_text_keeps_the_authored_source() {
    let carve = Carve::new();
    let source = "``a[\\`a]()a`\n";
    let formatted = carve
        .format(source, &carve::api::FormatOptions::default())
        .unwrap();
    assert_eq!(formatted, source);
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    let written = carve
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses: Vec<_> = written
        .diagnostics
        .iter()
        .map(|d| d.path.clone().unwrap_or_default())
        .collect();
    assert!(losses.is_empty(), "{losses:?}");
    assert_eq!(written.source, "\\`\\`a[\\`a]()a\\`\n");
}

/// carve#7701: the same holds for a span or note, and mid-paragraph; with no later run to close the bare backtick,
/// the bulk candidate reads back.
#[test]
fn backtick_across_closer_siblings() {
    let carve = Carve::new();
    for (source, expected) in [
        ("x ``a[\\`a](/u)a` more\n", "x ``a[\\`a](/u)a` more\n"),
        ("``a[\\`a]{.c}a`\n", "``a[\\`a]{.c}a`\n"),
        ("``a^[\\`a]a`\n", "``a^[\\`a]a`\n"),
        ("[\\`a]()a``\n", "[`a]()a``\n"),
    ] {
        let formatted = carve
            .format(source, &carve::api::FormatOptions::default())
            .unwrap();
        assert_eq!(formatted, expected, "{source:?}");
    }
}
