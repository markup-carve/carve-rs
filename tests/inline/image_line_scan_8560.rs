//! C2-B-197 with C2-B-017: a line is an image line when the inline scan reads one image on it
//! (carve#8560).

fn html(source: &str) -> String {
    carve::render(source, &carve::RenderOptions::default())
}

#[test]
fn a_line_that_is_no_image_takes_no_caption() {
    assert_eq!(
        html("![:a[^x[[ aa ]](u)\n^ Caption"),
        "<p>![:a[^x<a href=\"u\">[ aa ]</a>\n^ Caption</p>"
    );
    for line in ["![:a[b](u)", "![[{k=\"]\"}](u)"] {
        let shown = html(&format!("{line}\n^ Caption"));
        assert!(shown.contains("\n^ Caption</p>"), "{line}: {shown}");
    }
}

#[test]
fn an_image_with_an_extension_or_an_attribute_block_in_its_alt_takes_one() {
    for (alt, shown) in [
        (":a[b] c", ":a[b] c"),
        (":a[^]", ":a[^]"),
        ("b:a[c] d", "b:a[c] d"),
        ("{k=\"]\"} b", "{k=&quot;]&quot;} b"),
        ("a: b", "a: b"),
    ] {
        assert_eq!(
            html(&format!("![{alt}](u){{.c}} \n^ Caption")),
            format!(
                "<figure>\n  <img src=\"u\" alt=\"{shown}\" class=\"c\">\n  \
                 <figcaption>Caption</figcaption>\n</figure>"
            )
        );
    }
}
