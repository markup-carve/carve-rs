use carve::api::{Carve, FormatOptions};

#[test]
fn read_on_across_a_second_pair_keeps_authored_escapes() {
    let host = Carve::new();
    let input =
        r"/{\//}/https://example.com/?search=\](uri)](https://example.com/?search=%5D(uri))";
    assert_eq!(
        host.format(input, &FormatOptions::default())
            .expect("format"),
        format!("{input}\n")
    );
}
