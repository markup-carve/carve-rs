use carve::api::{Carve, FormatOptions};

fn fmt(input: &str) -> String {
    Carve::new()
        .format(input, &FormatOptions::default())
        .expect("format")
        .to_string()
}

#[test]
fn mixed_adjacent_brackets_escape_the_second_opener() {
    let input = "a[[[]*x*[[[*[[*[][]`\n `]\\[]\n";
    let expected = "a\\[[[]*x*\\[[[*\\[\\[*\\[]\\[]`\n`]\\[]\n";
    assert_eq!(fmt(input), expected);
    assert_eq!(fmt(expected), expected);
}
