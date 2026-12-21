//! carve#7973-7976: the Stage B bare comparison covers the lines of a paragraph that opened a block in the bare
//! parse, and C2-W-125 row one looks at the parse of the repaired node's own lines (C2-W-088, as carve-js).

use carve::api::{Carve, FormatOptions};

fn assert_formats(cases: &[(&str, &str)]) {
    for &(source, expected) in cases {
        let carve = Carve::new();
        let result = carve
            .format_with_diagnostics(source, &FormatOptions::default())
            .unwrap();
        assert_eq!(result.source, expected, "{source:?}");
        let again = carve
            .format_with_diagnostics(expected, &FormatOptions::default())
            .unwrap();
        assert_eq!(again.source, expected, "{expected:?} is not stable");
    }
}

/// carve#7973: the comparison goes on below a line that opened a block, so a later line keeps its bulk escape.
#[test]
fn the_bare_comparison_goes_on_below_an_opened_line() {
    let same = [
        "\\# h\nx #a\\-é\n\\# h\n",
        "\\# h\nx \\{#a} z\n\\# h\n",
        "\\# h\nx @a\\-b\nx @a\\-b\n\\# h\n",
        "- \\# h\n  x #a\\-é\n  \\# h\n",
        "\\> q\nx #a\\-é\n\\> q\n",
        "\\::: n\nx #a\\-é\n\\: d\n",
        "x #a\\-é\n\\::: n\nx #a\\-é\n\\: d\n",
        "x @a\\-b\n\\::: n\nx @a\\-b\n\\: d\n",
    ];
    let cases: Vec<_> = same.iter().map(|s| (*s, *s)).collect();
    assert_formats(&cases);
}

/// carve#7974: a construct on another line of the paragraph does not keep the brace before a tag from row one.
#[test]
fn row_one_looks_at_the_lines_of_the_node() {
    assert_formats(&[
        ("x \\{#a} z\n\\# h #b\\-c\n", "x \\{#a} z\n# h #b\\-c\n"),
        (
            "x \\{#a} z\n\\[^a]: n\nx \\{#a} z\n\\# h\n",
            "x \\{#a} z\n\\[^a]: n\nx \\{#a} z\n# h\n",
        ),
    ]);
}

/// carve#7975: the repairs of a line that opened a block join the bulk candidate (C2-W-088).
#[test]
fn an_opened_line_repairs_in_the_bulk_candidate() {
    let same = [
        "\\# h #b\\-c\nx \\{#a} z\n\\# h #b\\-c\n",
        "\\# #b\\-c\nx \\{#a} z\n\\# h #b\\-c\n",
        "\\## h @a\\-b\nx \\{#a} z\n\\# h #b\\-c\n",
        "- \\# h #b\\-c\n  x \\{#a} z\n  \\# h #b\\-c\n",
        "> \\# h #b\\-c\n> x \\{#a} z\n> \\# h #b\\-c\n",
        "\\# h \\[^a]\nx \\{#a} z\n\\# h #b\\-c\n",
        "\\::: h #b\\-c\n\\: d\n",
        "\\::: h #b\\-c\nx \\{#a} z\n\\: d\n",
        "\\# h\n\\{#a}\n\\# h #b\\-c\n",
        "\\{#a}\n\\# h #b\\-c\n\\# h #b\\-c\n",
        "\\{.c}\n\\## h #b\\-c\n\\# h #b\\-c\n",
        "\\{#a}\n\\::: h #b\\-c\nx \\{#a} z\n\\: d\n",
        "\\{#a}\n\\::: x \\{#a} z\n\\{#a}\n",
        "\\::: h\n\\{#a}\n# h #b\\-c\n",
        // CC-2627: a construct only the line escape exposes keeps its single escape.
        "\\{{ src/server.js@region:start \\@code:js }}\n",
    ];
    let cases: Vec<_> = same.iter().map(|s| (*s, *s)).collect();
    assert_formats(&cases);
}

/// carve#7976, carve#7960: row one walks back over the inline nodes of the line, and a tag brace line the bare parse
/// read as an attribute line takes the row-one backslash, which gives no kind (C2-W-088, carve-js#6468).
#[test]
fn row_one_covers_every_tag_of_a_text_brace() {
    assert_formats(&[
        ("\\{#a}\n\\: d\n\\{#a}\n", "\\{#a}\n: d\n\\{#a}\n"),
        ("\\{#id #b}\n", "\\{#id #b}\n"),
        ("a \\{#id #b} z\n", "a \\{#id #b} z\n"),
        ("> \\{#i #j}\n", "> \\{#i #j}\n"),
        ("\\{#i @m #j}\n", "\\{#i @m #j}\n"),
        ("\\{#i}\n\\{.d}\nx\n", "\\{#i}\n\\{.d}\nx\n"),
        ("\\{#i}\n\\{.d}\n\\:::\n", "\\{#i}\n\\{.d}\n\\:::\n"),
        (
            "\\{#i}\n\\{k=v}\n\\{.e}\nx\n",
            "\\{#i}\n\\{k=v}\n\\{.e}\nx\n",
        ),
        ("> \\{#i}\n> \\{.d}\n> x\n", "> \\{#i}\n> \\{.d}\n> x\n"),
        ("- \\{#i}\n  \\{.d}\n  x\n", "- \\{#i}\n  \\{.d}\n  x\n"),
        ("\\{#i}\n\\{@m #n}\nx\n", "\\{#i}\n{@m #n}\nx\n"),
        ("\\{#i}\n\\{#d}\nx\n", "\\{#i}\n\\{#d}\nx\n"),
        ("\\{#i}\n\\{.d}\n", "\\{#i}\n{.d}\n"),
        // carve#7962: the comparison goes on past a lengthened mention or tag.
        (":\nx @a\\_\n\\:::\n", "\\:\nx @a\\_\n\\:::\n"),
        (":\n#a\\_ y\n\\:::\n", "\\:\n#a\\_ y\n\\:::\n"),
    ]);
}

/// Variants the sweep of this port found: a second tag of a text brace across a line break, a tag brace line
/// below a mention line, and a row-six repair beside a reported footnote reference on another line.
#[test]
fn sweep_variants_follow_carve_js() {
    assert_formats(&[
        ("x\n\\{#id #b}\n", "x\n\\{#id #b}\n"),
        ("\\{#a}\nx\n\\{#id #b}\n", "\\{#a}\nx\n\\{#id #b}\n"),
        ("\\{#a}\n\\{@m #n}\n\\{#a}\n", "\\{#a}\n{@m #n}\n\\{#a}\n"),
        (
            "> \\{#a}\n> \\{#i @m #j}\n> \\{#id #b}\n",
            "> \\{#a}\n> \\{#i @m #j}\n> \\{#id #b}\n",
        ),
        (
            "\\# h\nx #a\\-é\n\\# h \\[^a]\n",
            "\\# h\nx #a\\-é\n\\# h \\[^a]\n",
        ),
        (
            "\\# h \\[^a]\n\\{#id #b}\n\\{#i @m #j}\n",
            "\\# h \\[^a]\n\\{#id #b\\}\n\\{#i @m #j}\n",
        ),
        (
            "\\# h \\[^a]\n\\{#id #b}\nx `c` y\n",
            "\\# h \\[^a]\n\\{#id #b\\}\nx `c` y\n",
        ),
    ]);
}
