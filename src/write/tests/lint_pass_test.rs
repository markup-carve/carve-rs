//! C2-W-146: only a group whose text can break one of the five text rules pays for a lint pass.
use super::{LINT_READS, Pool, Settings, format_view};
use crate::view::V;

/// The written source of `src` and the lint passes it took.
fn format(src: &str) -> (String, usize) {
    let arena = crate::Arena::for_input(src);
    let doc =
        crate::parse_resolved_in(src, &crate::RenderOptions::default(), &arena).unwrap_or_default();
    let pool = Pool::new();
    let before = LINT_READS.get();
    let (out, _) = format_view(V::Doc(&doc), &pool, Some(src), &Settings::default());
    (out, LINT_READS.get() - before)
}

#[test]
fn ordinary_prose_takes_no_lint_pass() {
    for src in [
        "The steps are as follows:\n",
        "A term: its meaning, `a:` and *b*:\n",
        "``` js \"app.js\"\nrun()\n```\n",
        "# A heading\n\n- one:\n- two\n\n> quoted text:\n",
    ] {
        assert_eq!(format(src).1, 0, "{src}");
    }
}

#[test]
fn text_that_a_rule_reads_keeps_its_lint_pass() {
    for (src, written) in [
        (":::[x]", r"\:::[x]"),
        ("{*:::x*}", "*:::x*"),
        (r"a \<b> c", r"a \<b> c"),
        (r"\{.a b", r"\{.a b"),
        ("*a*{.b", "*a*{.b"),
        (r"\| a", r"\| a"),
        (r"\~~~ a", r"\~~~ a"),
        (r"a \*b c", r"a \*b c"),
    ] {
        let (out, passes) = format(&format!("{src}\n"));
        assert_eq!(out, format!("{written}\n"), "{src}");
        assert!(passes > 0, "{src}");
    }
}
