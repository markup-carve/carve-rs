use carve::api::{Carve, Options, WriteOptions, extensions};

#[test]
fn valid_utf8_bytes_keep_details_output_in_render_and_format() {
    let mut host = Carve::new();
    host.register(extensions::details()).unwrap();
    let inputs = [
        "::: details \"A *strong* title\"\nBody text.\n:::\n",
        "{#faq .wide}\n::: details \"A `code` title\"\n- first\n- second\n:::\n",
        "> ::: details \"Nested\"\n> Body.\n> :::\n",
    ];
    for input in inputs {
        assert_eq!(
            host.render(input.as_bytes(), &Options::default()).unwrap(),
            host.render(input, &Options::default()).unwrap(),
            "{input}"
        );
        assert_eq!(
            host.format(input.as_bytes(), &WriteOptions::default())
                .unwrap(),
            host.format(input, &WriteOptions::default()).unwrap(),
            "{input}"
        );
    }
}
