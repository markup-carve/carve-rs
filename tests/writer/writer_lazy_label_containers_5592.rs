use carve::api::{Carve, FormatOptions};

fn assert_fmt(cases: &[(&str, &str)]) {
    let carve = Carve::new();
    for &(source, expected) in cases {
        let formatted = carve.format(source, &FormatOptions::default()).unwrap();
        assert_eq!(formatted, expected, "fmt {source:?}");
        assert_eq!(
            carve.format(expected, &FormatOptions::default()).unwrap(),
            expected,
            "stable {expected:?}"
        );
    }
}

// carve-rs#5592: a label line left of the item's marker is a lazy line (C2-B-024, C2-B-025), so the quote inside
// the item strips no `>` from it and the label keeps its spelling (C2-W-127).
#[test]
fn lazy_label_line_in_an_item_keeps_its_quote_mark_text() {
    assert_fmt(&[
        ("- > [][\n> ]\n", "- > [][\n  > > ]\n"),
        ("- > [][\n> b]\n", "- > [][\n  > > b]\n"),
        ("- > > [][\n> >]\n", "- > > [][\n  > > > >]\n"),
        ("- > a [x][\n> b] z\n", "- > a [x][\n  > > b] z\n"),
    ]);
}

// The item column counts from the content of the quote around it: one blank after `>`.
#[test]
fn item_column_counts_from_the_quote_content() {
    assert_fmt(&[
        ("> - > [][\n > > ]\n", "> - > [][\n>   > > ]\n"),
        // An item that opens behind a quote on the line of another item counts from that quote's content.
        ("- > - > [][\n  >  > x]\n", "- > - > [][\n  >   > x]\n"),
        (
            "> - > - > [][\n>   >   > x]\n",
            "> - > - > [][\n>   >   > x]\n",
        ),
    ]);
}

// A line indented past the item's marker is the item's, and its quote mark is a prefix.
#[test]
fn owned_label_line_drops_its_quote_mark() {
    assert_fmt(&[("- > [a][\n  > b]\n", "- > [a][\n  > b]\n")]);
}
