//! carve-rs#4918: the unclosed `[` of text before a span fills the reader's stack too, so past the C2-I-118 cap
//! the `[` in the span's content is text and takes no backslash (C2-W-088).
use carve::api::{self, Carve, FormatOptions, WriteOptions};
use carve::options::ParseOptions;

fn write(src: &str) -> String {
    let parsed = api::parse_with_layout(src, &ParseOptions::default()).unwrap();
    let opts = {
        let mut value = WriteOptions::default();
        value.layout = Some(parsed.layout);
        value
    };
    Carve::new().write(&parsed.tree, &opts).unwrap()
}

fn normalized(src: &str) -> String {
    let mut options = FormatOptions::default();
    options.normalize = true;
    Carve::new().format(src, &options).unwrap()
}

fn plain(src: &str) -> String {
    Carve::new()
        .format_with_diagnostics(src, &FormatOptions::default())
        .unwrap()
        .source
}

#[test]
fn span_bracket_past_the_cap_stays_bare() {
    for n in [199, 200, 206, 230, 260] {
        for tail in ["[x][][[]()[[]{.c}[", "[[]{.c}", "[a[]{.c}"] {
            for lead in ["", "a "] {
                let src = format!("{lead}{}{tail}\n", "[".repeat(n));
                assert_eq!(plain(&src), src, "{n} {lead:?} {tail}");
                assert_eq!(write(&src), src, "{n} {lead:?} {tail}");
                assert_eq!(normalized(&src), src, "{n} {lead:?} {tail} normalize");
            }
        }
    }
}

#[test]
fn span_bracket_below_the_cap_keeps_its_backslash() {
    for src in [
        format!("{}[\\[]{{.c}}\n", "[".repeat(197)),
        format!("{}[\\[]{{.c}}\n", "[a] ".repeat(150)),
    ] {
        assert_eq!(plain(&src), src);
        assert_eq!(normalized(&src), src);
    }
}
