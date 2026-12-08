use super::*;

#[test]
fn a_brace_before_a_bare_pair_opener_is_no_candidate() {
    // carve-rs#4660: `{*` would read as a braced opener and take the strong's mark.
    assert_eq!(format_plain("\\{*x* a\n"), Some("\\{*x* a\n".into()));
    assert_eq!(format_plain("\\{/x/ a\n"), Some("\\{/x/ a\n".into()));
    // Stage B removes an escape when the resulting source reads back as the same tree.
    assert_eq!(format_plain("\\{*x a\n"), Some("{*x a\n".into()));
}
