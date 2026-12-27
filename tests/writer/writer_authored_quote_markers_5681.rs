use crate::written_source::written_as;
use carve::api::{Carve, FormatOptions};

fn format(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .unwrap()
}

/// C2-W-003, C2-W-088 (carve-rs#5681): the authored slice of a line break inside a braced comment drops the quote
/// markers of its line, so the authored-block fallback and the plain fallback pick the same form on every pass.
#[test]
fn authored_slice_drops_quote_markers_inside_a_node() {
    let escaped = "> /\\{=\\`\\{\\//\\`{%\n> > %}\n";
    let authored = "> /{=\\`{//`{%\n> >%}\n";
    for (source, expected) in [
        ("> /{=\\`{//`{%\n>%}\n", escaped),
        (escaped, escaped),
        (authored, authored),
        (
            "> > /{=\\`{//` {%\n> > %}\n",
            "> > /{=\\`{//` {%\n> >  %}\n",
        ),
        ("> > /{=\\`{//` {%\n> %}\n", "> > /{=\\`{//` {%\n> >  %}\n"),
    ] {
        let once = format(source);
        assert_eq!(written_as(&once, expected), expected, "{source:?}");
        assert_eq!(format(&once), once, "{source:?}");
    }
}
