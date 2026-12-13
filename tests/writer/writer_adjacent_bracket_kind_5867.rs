use carve::api::{Carve, FormatOptions};

#[test]
fn mixed_adjacent_brackets_escape_every_reported_opener() {
    let input = "a[[[]*x*[[[*[[*[][]`\n `]\\[]\n";
    let expected = "a\\[[[]*x*\\[[[*\\[\\[*\\[]\\[]`\n`]\\[]\n";
    let carve = Carve::new();
    let actual = carve
        .format(input, &FormatOptions::default())
        .expect("fmt succeeds");
    assert_eq!(actual, expected);
    assert_eq!(
        carve
            .format(expected, &FormatOptions::default())
            .expect("second fmt succeeds"),
        expected
    );
}
