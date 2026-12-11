use carve::api::{Carve, RenderOptions, extensions};

#[test]
fn valid_utf8_bytes_keep_details_output_in_render_and_format() {
    let mut host = Carve::new();
    host.register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    let inputs = [
        "::: details \"A *strong* title\"\nBody text.\n:::\n",
        "{#faq .wide}\n::: details \"A `code` title\"\n- first\n- second\n:::\n",
        "> ::: details \"Nested\"\n> Body.\n> :::\n",
    ];
    for input in inputs {
        assert_eq!(
            host.render(input.as_bytes(), &RenderOptions::default())
                .unwrap(),
            host.render(input, &RenderOptions::default()).unwrap(),
            "{input}"
        );
        assert_eq!(
            host.format(input.as_bytes(), &carve::api::FormatOptions::default())
                .unwrap(),
            host.format(input, &carve::api::FormatOptions::default())
                .unwrap(),
            "{input}"
        );
    }
}

#[test]
fn byte_render_resolves_references_before_claiming_details() {
    let mut host = Carve::new();
    host.register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    let source = b"[x]: /link\n\n::: details \"[ref][x]\"\nBody\n:::\n";
    assert_eq!(
        host.render(source.as_slice(), &RenderOptions::default())
            .unwrap(),
        "<details>\n  <summary><a href=\"/link\">ref</a></summary>\n  <p>Body</p>\n</details>"
    );
}

#[test]
fn includes_enabled_text_resolves_references_before_claiming_details() {
    let mut host = Carve::new();
    host.register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    let resolver =
        std::sync::Arc::new(|_: &carve::include::Request<'_>| Err(carve::include::Cause::NotFound));
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(carve::include::Includes::new(resolver));
        value
    };
    let source = "[x]: /link\n\n::: details \"[ref][x]\"\nBody\n:::\n";
    let expected =
        "<details>\n  <summary><a href=\"/link\">ref</a></summary>\n  <p>Body</p>\n</details>";
    assert_eq!(host.render(source, &opts).unwrap(), expected);
    assert_eq!(host.render(source.as_bytes(), &opts).unwrap(), expected);
}
