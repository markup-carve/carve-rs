use crate::written_source::written_as;
use carve::api::{Carve, FormatOptions};

#[test]
fn equals_after_multiline_comment_formats_twice() {
    let input = "> > {%\n%}`\n> >`=\\`\\`}\\`}=`";
    let expected = "> > {%\n> >  %}`\n> > >`\\=\\`\\`}\\`}=\\`\n";
    let carve = Carve::new();
    let first = carve
        .format(input, &FormatOptions::default())
        .expect("fmt succeeds");
    assert_eq!(written_as(&first, expected), expected);
    let second = carve
        .format(&first, &FormatOptions::default())
        .expect("second fmt succeeds");
    assert_eq!(second, first);
}

#[test]
fn a_prior_paragraph_keeps_quote_markers_literal() {
    let input = "prefix\n> > {%\n%}`\n> >`=\\`\\`}\\`}=`";
    // C2-W-059: the closer of a comment takes one space.
    let expected = "prefix\n> > {%\n %}`\n> >`=\\`\\`}\\`}=`\n";
    let carve = Carve::new();
    let first = carve
        .format(input, &FormatOptions::default())
        .expect("fmt succeeds");
    assert_eq!(first, expected);
    assert_eq!(
        carve
            .format(&first, &FormatOptions::default())
            .expect("second fmt succeeds"),
        expected
    );
}

#[test]
fn a_safe_trailing_backtick_keeps_its_spelling() {
    let input = "> > {%\n> >  %}`\n> > >`\\=\\`\\`}\\`}=\\`x\\``\n";
    let carve = Carve::new();
    assert_eq!(
        carve
            .format(input, &FormatOptions::default())
            .expect("fmt succeeds"),
        input
    );
}

#[test]
fn repair_preserves_a_later_escaped_tick() {
    let input = "> > {%\n%}`\n> >`=\\`\\`}\\`}=`x\\``";
    let expected = "> > {%\n> >  %}`\n> > >`\\=\\`\\`}\\`}=\\`x\\``\n";
    let carve = Carve::new();
    let written = carve
        .format(input, &FormatOptions::default())
        .expect("fmt succeeds");
    assert_eq!(written_as(&written, expected), expected);
}
