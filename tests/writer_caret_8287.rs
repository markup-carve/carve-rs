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
