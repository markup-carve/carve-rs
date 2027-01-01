use super::*;

#[test]
fn format_plain_reads_its_body_for_the_authored_fallback() {
    let body = "[a *[a][]*[x]: /u\n".repeat(122);
    assert_eq!(format_plain(&body).as_deref(), Some(body.as_str()));
}

/// How often `fmt` reads `body` back, which it writes unchanged.
fn reads_of(body: &str) -> usize {
    let before = READ_CHARS.with(std::cell::Cell::get);
    let doc = parse_plain(body).unwrap_or_default();
    let (out, losses) = format_tree(&doc, Some(body), &Settings::default());
    assert_eq!(out, body);
    assert!(losses.is_empty(), "{losses:?}");
    let read = READ_CHARS.with(std::cell::Cell::get) - before;
    // The candidates differ from `body` by a few backslashes.
    (read + body.len() / 2) / body.len()
}

#[test]
fn a_misread_caption_fails_each_trial_that_keeps_its_lines() {
    // The bare text, the bulk candidate and the authored source.
    assert_eq!(reads_of("| {k=\\\"{\"} 1 |\n^ {k=\\\"{\"}\n"), 3);
    assert_eq!(
        reads_of("| {k=\\\"{\"} 1 | {k=\\\"{\"} 2 |\n| {k=\\\"{\"} 3 | b |\n^ {k=\\\"{\"}\n"),
        3
    );
    // The lint pass tries a candidate too.
    assert_eq!(reads_of("> {k=\\\"{\"} 1\n^ {k=\\\"{\"}\n"), 4);
}

#[test]
fn a_caption_that_reads_back_leaves_the_trials_of_its_table() {
    assert_eq!(reads_of("| {k=\\\"{\"} 1 |\n^ {k}\n"), 3);
}
