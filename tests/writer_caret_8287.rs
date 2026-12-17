use carve::api::{Carve, FormatOptions};

#[test]
fn hard_break_counts_as_content_after_a_text_caret() {
    let host = Carve::new();
    let options = FormatOptions::default();
    for tail in ["", "\n", "\nb\n"] {
        let input = format!("^ \\{tail}");
        let expected = format!("\\^ \\{}", if tail.is_empty() { "\n" } else { tail });
        for source in [&input, &expected] {
            assert_eq!(host.format(source, &options).expect("format"), expected);
        }
    }
}

#[test]
fn attached_caption_continuation_keeps_its_caret() {
    let source = "![x](u)\n^ abc\n  ^ \\\n";
    let out = Carve::new()
        .format(source, &FormatOptions::default())
        .expect("format");
    assert_eq!(out, source);
}

#[test]
fn heading_continuation_counts_the_written_backslash() {
    let source = "::: \\\n= a\n  ^ \\\n:::\n";
    let expected = "::: \\\n= a\n  \\^ \\\n:::\n";
    for input in [source, expected] {
        let out = Carve::new()
            .format(input, &FormatOptions::default())
            .expect("format");
        assert_eq!(out, expected);
    }
}

#[test]
fn heading_label_keeps_its_key_without_rolling_back_other_escapes() {
    let source = "::: \\\n= [a\n  ^ x][]\n\n^ hello\n:::\n";
    let expected = source.replace("^ hello", "\\^ hello");
    let host = Carve::new();
    for input in [source, &expected] {
        assert_eq!(
            host.format(input, &FormatOptions::default())
                .expect("format"),
            expected
        );
    }
}
