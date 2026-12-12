use carve::api::{Carve, FormatOptions};

#[test]
fn a_later_tilde_fence_reports_the_line_kind_of_a_lone_tilde() {
    let input = "#\n~\n\\:::\n~~~\n";
    let expected = "#\n\\~\n\\:::\n\\~~~\n";
    let actual = Carve::new()
        .format(input, &FormatOptions::default())
        .expect("format");
    assert_eq!(actual, expected);
}
