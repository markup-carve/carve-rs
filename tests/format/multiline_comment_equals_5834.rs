use carve::api::{Carve, FormatOptions};

#[test]
fn equals_after_multiline_comment_formats_twice() {
    let input = "> > {%\n%}`\n> >`=\\`\\`}\\`}=`";
    let expected = "> > {%\n> >  %}`\n> > >`\\=\\`\\`}\\`}=\\`\n";
    let carve = Carve::new();
    let first = carve
        .format(input, &FormatOptions::default())
        .expect("fmt succeeds");
    assert_eq!(first, expected);
    let second = carve
        .format(&first, &FormatOptions::default())
        .expect("second fmt succeeds");
    assert_eq!(second, expected);
}
