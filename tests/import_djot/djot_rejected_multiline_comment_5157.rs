use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn rejected_comment_keeps_inner_comment_text() {
    assert_eq!(
        source("> a\n> {% x\n> b\n> c {% d %} e\n"),
        "> a\n> \\{% x\n> b\n> c \\{% d %} e\n"
    );
}

#[test]
fn rejected_comment_keeps_quoted_list_ownership() {
    assert_eq!(source("> - {% x\n  > y %}\n"), "> - \\{% x\n>   > y %}\n");
}

#[test]
fn rejected_comment_retains_crlf_continuation_indent() {
    // carve#7761: a CRLF is one Djot line ending (ruling on carve-js#6190).
    assert_eq!(
        source("> - {% x\r\n  > y %}\r\n"),
        "> - \\{% x\n>   > y %}\n"
    );
}

#[test]
fn code_spans_and_ordinary_text_do_not_open_rejected_comments() {
    assert_eq!(source("x `{%`\r\n  > y\r\n"), "x `{%`\n> y\n");
    assert_eq!(source("x {%\r\n  > y\r\n"), "x {%\n> y\n");
    assert_eq!(
        source("> - `{%` x\r\n  > y %}\r\n"),
        "> - `{%` x\n>   y %}\n"
    );
}
