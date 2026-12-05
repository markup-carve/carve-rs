//! carve-rs#5366: the verbatim text of a reference ends at its label, whatever brackets its
//! attribute values hold (C2-L-049, C2-W-003).

use carve::api::{Carve, FormatOptions};

fn fmt(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap_or_else(|e| panic!("{source:?}: {e}"))
}

#[test]
fn the_attributes_of_a_reference_are_written_once() {
    for (source, expected) in [
        ("[x][no]{.c}{a=b]{d=e}\n", "[x][no]{.c a=b]{d=e}\n"),
        ("[x][no]{.c a=b]{d=e}\n", "[x][no]{.c a=b]{d=e}\n"),
        ("[x][]{.c}{a=b]{d=e}\n", "[x][]{.c a=b]{d=e}\n"),
        ("![x][no]{.c}{a=b]{d=e}\n", "![x][no]{.c a=b]{d=e}\n"),
        (
            "![`]{`\\]][no]{.c}{a=b]{d=e}\n",
            "![`]{`\\]][no]{.c a=b]{d=e}\n",
        ),
        (
            "[`]{`][n\\]o]{.c}{a=b]{d=e}\n",
            "[`]{`][n\\]o]{.c a=b]{d=e}\n",
        ),
        (
            "> [x\n> y][no\n> b]{.c}{a=b]{d=e}\n",
            "> [x\n> y][no\n> b]{.c a=b]{d=e}\n",
        ),
        (
            "[x]{.c}{a=b]{d=e}\n\n[x]: /u\n",
            "[x]{.c a=b]{d=e}\n\n[x]: /u\n",
        ),
    ] {
        assert_eq!(fmt(source), expected, "{source:?}");
        assert_eq!(fmt(expected), expected, "second fmt of {source:?}");
    }
}
