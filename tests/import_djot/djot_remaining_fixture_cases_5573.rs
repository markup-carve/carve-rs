use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds")
        .source
}

#[test]
fn colon_angle_autolink() {
    assert_eq!(imported("<a:@b>"), "[a:\\@b](a:@b)\n");
}

#[test]
fn quoted_email_destination() {
    assert_eq!(
        imported("<\"a\"@c.d>"),
        "[\\\"a\\\"\\@c.d](mailto:\"a\"@c.d)\n"
    );
}

#[test]
fn unresolved_image_with_nested_note_and_bracket() {
    assert_eq!(
        imported("![T[^a\\[b]c]][missing]"),
        "![Ta\\\\[bc]][missing]\n"
    );
}

#[test]
fn strong_with_link_definition_text() {
    assert_eq!(imported("*[ab]: meaning*"), "*\\[ab]: meaning*\n");
}

#[test]
fn note_heading_reserves_span_ids() {
    assert_eq!(
        imported("[x]{#a} and [y]{#a-1}\n\np[^n]\n\n[^n]: # a\n"),
        "[x]{#a} and [y]{#a-1}\n\np[^n]\n\n[^n]: {#a-2}\n  = a\n"
    );
}

#[test]
fn raw_html_code_normalizes_crlf() {
    assert_eq!(
        imported("``` =html\r\n<b>\r\nx\r\n```\r\n"),
        "```=html\n<b>\nx\n```\n"
    );
}
