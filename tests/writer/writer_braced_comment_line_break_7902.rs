use carve::api::{Carve, FormatOptions};

fn format(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap()
}

/// C2-W-022, C2-W-059, C2-A-074 (carve#7902): a braced comment whose value
/// starts with a line break takes no space after its opener.
#[test]
fn braced_comment_line_break_takes_no_opener_space() {
    assert_eq!(format("a {%\nb%}"), "a {%\nb %}\n");
    assert_eq!(format("> a {%\n>%}"), "> a {%\n> > %}\n");
    assert_eq!(format("a {% x\n%}"), "a {% x\n %}\n");
    // The carve-js proptest reproduction (seed 1794696020): no pass ends a line with a space.
    let once = format("> /{=\\`{//`{%\n>%}");
    for text in [once.clone(), format(&once)] {
        assert!(!text.lines().any(|l| l.ends_with(' ')), "{text:?}");
    }
}
