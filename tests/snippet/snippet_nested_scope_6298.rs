//! A copy inside an inline copy resolves in the file of its own definition (C2-N-092, C2-N-054).
use carve::api::{self, RenderOptions};
use std::sync::Arc;

fn render(root: &str, files: Vec<(&'static str, String)>) -> Result<String, api::Error> {
    let mut options = RenderOptions::default();
    options.includes = Some(api::Includes::new(Arc::new(move |request| {
        files
            .iter()
            .find(|(name, _)| *name == request.path)
            .map(|(name, text)| api::IncludeAnswer::new(text.as_bytes(), *name))
            .ok_or(carve::include::Cause::NotFound)
    })));
    api::render(root, &options)
}

/// The inner snippet and the definition stand in the included file, the outer snippet in the root.
fn inner_included(mark: &str, definition: &str) -> Result<String, api::Error> {
    let file = format!("{{$t}}: {mark}\n\n{definition}\n");
    render(
        "{$s}: {{ $t }}\n\n{{ a.crv }}\n\na {{ $s }} b\n",
        vec![("a.crv", file)],
    )
}

/// The outer snippet and the definition stand in the included file, the inner snippet in the root.
fn inner_in_root(mark: &str, definition: &str) -> Result<String, api::Error> {
    let file = format!("{{$s}}: {{{{ $t }}}}\n\n{definition}\n");
    let root = format!("{{$t}}: {mark}\n\n{{{{ a.crv }}}}\n\na {{{{ $s }}}} b\n");
    render(&root, vec![("a.crv", file)])
}

#[test]
fn an_inner_copy_sees_the_definitions_of_its_own_file() -> Result<(), api::Error> {
    // The first row is CC-9136.
    for (mark, definition, html) in [
        ("[l][r]", "[r]: /a", "<a href=\"/a\">l</a>"),
        ("![i][r]", "[r]: /a", "<img src=\"/a\" alt=\"i\">"),
        (
            "HTML",
            "*[HTML]: markup",
            "<abbr title=\"markup\">HTML</abbr>",
        ),
        (
            "x[^n]",
            "[^n]: note",
            "x<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>",
        ),
    ] {
        let out = inner_included(mark, definition)?;
        assert_eq!(
            out.lines().next(),
            Some(&*format!("<p>a {html} b</p>")),
            "{mark}"
        );
    }
    Ok(())
}

#[test]
fn an_inner_copy_does_not_see_the_definitions_of_the_outer_file() -> Result<(), api::Error> {
    for (mark, definition) in [
        ("[l][r]", "[r]: /a"),
        ("![i][r]", "[r]: /a"),
        ("HTML", "*[HTML]: markup"),
        ("x[^n]", "[^n]: note"),
    ] {
        assert_eq!(
            inner_in_root(mark, definition)?,
            format!("<p>a {mark} b</p>")
        );
    }
    Ok(())
}

#[test]
fn each_of_three_levels_keeps_its_file() -> Result<(), api::Error> {
    let definitions = "{$s}: [s][r] {{ $t }}\n\n[r]: /root\n\n{{ a.crv }}\n\n{{ b.crv }}";
    let expected = "<p>x <a href=\"/root\">s</a> <a href=\"/a\">t</a> <a href=\"/b\">u</a></p>";
    // The files of a use before the includes are read later than the use.
    for root in [
        format!("{definitions}\n\nx {{{{ $s }}}}\n"),
        format!("x {{{{ $s }}}}\n\n{definitions}\n"),
    ] {
        let files = vec![
            ("a.crv", "{$t}: [t][r] {{ $u }}\n\n[r]: /a\n".to_string()),
            ("b.crv", "{$u}: [u][r]\n\n[r]: /b\n".to_string()),
        ];
        assert_eq!(render(&root, files)?, expected, "{root}");
    }
    Ok(())
}
