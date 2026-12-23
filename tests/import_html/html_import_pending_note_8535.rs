//! C2-W-125 case eight (carve#8535): a text `^[` stays bare only before a caret pair that its span lets form.
use carve::api::{self, Carve, FormatOptions, ImportOptions};

fn assert_imports(cases: &[(&str, &str)]) {
    for (content, expected) in cases {
        let html = format!("<p>{content}</p>");
        let imported = api::import_document(&html, &ImportOptions::default()).unwrap();
        assert_eq!(imported.source, format!("{expected}\n"), "{html}");
        assert!(imported.diagnostics.is_empty(), "{html}");
        let formatted = Carve::new()
            .format(&imported.source, &FormatOptions::default())
            .unwrap();
        assert_eq!(formatted, imported.source, "{html}");
    }
}

/// CC-8582, CC-8584 to CC-8586: the note opener takes the backslash, and its kind reaches the other brackets.
#[test]
fn a_labeled_caret_leaves_the_backslash_at_the_note_opener() {
    assert_imports(&[
        ("^[a]<a href=\"u\">^b</a>", "^\\[a][\\^b](u)"),
        ("^[a]<a href=\"u\">^b</a> [", "^\\[a][\\^b](u) \\["),
        ("^[a]<a href=\"u\">^b</a>[", "^\\[a][\\^b](u)\\["),
        ("^[a]<a href=\"u\">^b</a>[a](u)", "^\\[a][\\^b](u)\\[a](u)"),
        ("^[a]<a href=\"u\">^<em>b</em></a>", "^\\[a][\\^/b/](u)"),
        ("^[a]<a href=\"u\">^b]</a>", "^\\[a][\\^b\\]](u)"),
        ("^[a]<span class=\"c\">^b</span>", "^\\[a][\\^b]{.c}"),
    ]);
}

/// CC-8583, CC-8587: the closers that would end the pending note take the backslash, also behind the link.
#[test]
fn a_lone_caret_moves_the_backslash_to_the_closers() {
    assert_imports(&[
        ("^[a]<a href=\"u\">^</a>]", "^[a\\][^](u)\\]"),
        ("^[a]<a href=\"u\">^</a>]]", "^[a\\][^](u)\\]\\]"),
        ("^[a]<a href=\"u\">^</a> [x] ]", "^[a\\][^](u) [x] \\]"),
        ("^[a]<a href=\"u\">^[b]</a>", "^[a\\][^[b]](u)"),
        ("^[a]<a href=\"u\">^</a><em>[</em>]", "^[a\\][^](u)/[/]"),
        ("^[a] ^[c]<a href=\"u\">^</a>]", "^[a\\] ^[c\\][^](u)]"),
        (
            "^[a] ^[c]<a href=\"u\">^</a>]]",
            "^[a\\] ^[c\\][^](u)\\]\\]",
        ),
        (
            "^[a]<a href=\"u\">^</a>] ^[b]<a href=\"u\">^</a>]",
            "^[a\\][^](u)\\] ^[b\\][^](u)\\]",
        ),
    ]);
}

/// C2-W-088: a caret right behind an opener that takes a backslash needs its own; no closer takes one.
#[test]
fn a_caret_behind_an_escaped_opener_takes_a_backslash() {
    assert_imports(&[
        ("^[<a href=\"u\">^</a>", "^[[^](u)"),
        ("^[<a href=\"u\">^</a> [[^[b]", "^\\[[\\^](u) \\[\\[^\\[b]"),
        ("^[<a href=\"u\">^</a> [b](u)", "^\\[[\\^](u) \\[b](u)"),
    ]);
}

/// C2-I-077, C2-I-087: the label behind `[^` is no footnote key where it is empty, holds a line comment or ends at a `]`
/// in the written content.
#[test]
fn an_authored_pair_that_the_pending_note_lets_form_is_kept() {
    for source in [
        "^[a\\][^[/x]/](u)\n",
        "^[a\\][^![](x)](u)\n",
        "^[a\\][^*b*{title=]}](u)\n",
        "^[a\\][^\n](u)\n",
        "^[a\\][^`]`](u)\n",
        "^[a\\][^`x %% y`](u)\n",
        "^[a\\][^</#x]>](u)\n",
        "^[a\\][^b{title=]}](u)\n",
        "::: \\\n^[a\\][^\n](u)\n:::\n",
    ] {
        let formatted = Carve::new()
            .format(source, &FormatOptions::default())
            .unwrap();
        assert_eq!(formatted, source);
    }
}

/// C2-I-033: the brackets of a quoted literal attribute value take no backslash, and the link beside it is kept.
#[test]
fn quoted_brackets_behind_a_caret_link_stay_as_they_are() {
    for content in [
        "^[a]<a href=\"u\">^</a> {a=\"]\"}",
        "^[a]<a href=\"u\">^b]</a> {a=\"[\"}",
        "^[a] ^[b {q=\"]\"}]<a href=\"u\">^</a>",
        "[[^[a]<a href=\"u\">^b</a> {a=\"[\"}",
        "^[a]<a href=\"x\">^</a>] ^[a]<a href=\"u\">^</a> ^[b {a=\"]\"}]",
    ] {
        let html = format!("<p>{content}</p>");
        let imported = api::import_document(&html, &ImportOptions::default()).unwrap();
        assert!(imported.diagnostics.is_empty(), "{}", imported.source);
    }
}

/// Brackets that close no pending note keep the source bare: a quoted attribute value in nested formatting, and an
/// ordinary bracket pair around a later note.
#[test]
fn brackets_that_end_no_note_stay_bare() {
    let source = "^[a\\][^](x)[/{q=\"]\"}/]\n";
    let formatted = Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap();
    assert_eq!(formatted, source);
    assert_imports(&[
        ("^[a] [x ^[b]<a href=\"u\">^</a>]", "^[a\\] [x ^[b][^](u)]"),
        ("^[a]<a href=\"u\">^<br></a>]]", "^\\[a\\][\\^\\\n](u)\\]]"),
        ("^[a]<a href=\"u\">^a%%b</a>]]", "^\\[a\\][\\^a%%b](u)\\]]"),
    ]);
}
