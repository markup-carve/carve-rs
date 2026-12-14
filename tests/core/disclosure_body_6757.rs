//! Disclosure bodies render as a core div body does (carve#6757,
//! carve-rs#4843).

use carve::api::extensions::{self, Bundle};
use carve::api::{Carve, Mode, RenderOptions};

fn html_with(source: &str, bundle: Bundle, opts: &RenderOptions) -> String {
    let mut carve = Carve::new();
    carve.register(bundle).unwrap();
    carve.render(source, opts).unwrap()
}

fn html(source: &str, bundle: Bundle) -> String {
    html_with(source, bundle, &RenderOptions::default())
}

fn static_mode() -> RenderOptions {
    {
        let mut value = RenderOptions::default();
        value.mode = Mode::Static;
        value
    }
}

#[test]
fn a_wrapped_paragraph_keeps_its_continuation_at_column_zero() {
    assert_eq!(
        html(
            "::: details \"T\"\nx\ny\n:::\n",
            extensions::details(extensions::DetailsOptions::default())
        ),
        "<details>\n  <summary>T</summary>\n  <p>x\ny</p>\n</details>"
    );
    assert_eq!(
        html(
            "::: spoiler \"S\"\nx\ny\n:::\n",
            extensions::spoiler(extensions::SpoilerOptions::default())
        ),
        "<details class=\"spoiler\">\n  <summary>S</summary>\n  <p>x\ny</p>\n</details>"
    );
    assert_eq!(
        html_with(
            "::: spoiler \"S\"\nx\ny\n:::\n",
            extensions::spoiler(extensions::SpoilerOptions::default()),
            &static_mode()
        ),
        "<section class=\"spoiler spoiler-revealed\">\n  <h3 class=\"spoiler-title\">S</h3>\n  <p>x\ny</p>\n</section>"
    );
    assert_eq!(
        html(
            "- item\n\n  ::: details \"N\"\n  a\n  b\n  :::\n",
            extensions::details(extensions::DetailsOptions::default())
        ),
        "<ul>\n  <li>item\n    <details>\n      <summary>N</summary>\n      <p>a\nb</p>\n    </details>\n  </li>\n</ul>"
    );
}

#[test]
fn a_heading_in_the_body_has_no_section() {
    assert_eq!(
        html(
            "::: details \"T\"\n# H\n:::\n",
            extensions::details(extensions::DetailsOptions::default())
        ),
        "<details>\n  <summary>T</summary>\n  <h1 id=\"H\">H</h1>\n</details>"
    );
    assert_eq!(
        html_with(
            "::: spoiler \"S\"\n## H\n\ntext\n:::\n",
            extensions::spoiler(extensions::SpoilerOptions::default()),
            &static_mode()
        ),
        "<section class=\"spoiler spoiler-revealed\">\n  <h3 class=\"spoiler-title\">S</h3>\n  <h2 id=\"H\">H</h2>\n  <p>text</p>\n</section>"
    );
}

#[test]
fn footnote_references_in_title_and_body_keep_their_parent_ids() {
    let source = "::: details \"T x[^n]\"\nsee x[^n]\n:::\n\n[^n]: The note.\n";
    let expected = "<details>\n  <summary>T x<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></summary>\n  <p>see x<a id=\"fnref1-2\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n</details>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>The note.<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference 1\">↩<sup>1</sup></a> <a href=\"#fnref1-2\" role=\"doc-backlink\" aria-label=\"Back to reference 2\">↩<sup>2</sup></a></p>\n    </li>\n  </ol>\n</section>";
    assert_eq!(
        html(
            source,
            extensions::details(extensions::DetailsOptions::default())
        ),
        expected
    );
    let mut carve = Carve::new();
    carve
        .register(extensions::details(extensions::DetailsOptions::default()))
        .unwrap();
    let opts = RenderOptions::default();
    let tree = carve.parse(source, &opts.parse_options()).unwrap();
    assert_eq!(carve.render_tree(&tree, &opts).unwrap(), expected);
}

#[test]
fn extension_notes_keep_allocated_targets_and_title_order() {
    let collision = html(
        "{#fn1}\n::: details \"T x[^n]\"\nsee x[^n]\n:::\n\n[^n]: The note.\n",
        extensions::details(extensions::DetailsOptions::default()),
    );
    assert!(
        collision.contains("<summary>T x<a id=\"fnref1\" href=\"#fn1-2\""),
        "{collision}"
    );
    assert!(
        collision.contains("<p>see x<a id=\"fnref1-2\" href=\"#fn1-2\""),
        "{collision}"
    );
    assert!(collision.contains("<li id=\"fn1-2\">"), "{collision}");

    let slot_collision = html(
        "::: details \"T[^n]\"\n{#fn1}\nbody\n:::\n\n[^n]: Note.\n",
        extensions::details(extensions::DetailsOptions::default()),
    );
    assert!(
        slot_collision.contains("<p id=\"fn1\">body</p>"),
        "{slot_collision}"
    );
    assert!(
        slot_collision.contains("<summary>T<a id=\"fnref1\" href=\"#fn1-2\""),
        "{slot_collision}"
    );
    assert!(
        slot_collision.contains("<li id=\"fn1-2\">"),
        "{slot_collision}"
    );

    let spoiler = html(
        "::: spoiler \"A[^a]\"\nB[^b]\n:::\n\n[^a]: A.\n[^b]: B.\n",
        extensions::spoiler(extensions::SpoilerOptions::default()),
    );
    assert!(
        spoiler.contains("<summary>A<a id=\"fnref1\" href=\"#fn1\""),
        "{spoiler}"
    );
    assert!(
        spoiler.contains("<p>B<a id=\"fnref2\" href=\"#fn2\""),
        "{spoiler}"
    );

    let mut tabs = Carve::new();
    tabs.enable_standard(
        "carve.tabs".parse().unwrap(),
        carve::api::StandardOptions::new().with_renderer(true),
    )
    .unwrap();
    let rendered = tabs.render(
        ":::: tabs\n::: tab \"A[^a]\"\nB[^b]\n:::\n::: tab \"C[^c]\"\nD[^d]\n:::\n::::\n\n[^a]: A.\n[^b]: B.\n[^c]: C.\n[^d]: D.\n",
        &RenderOptions::default(),
    ).unwrap();
    for (text, number) in [("A", 1), ("B", 2), ("C", 3), ("D", 4)] {
        assert!(
            rendered.contains(&format!(
                "{text}<a id=\"fnref{number}\" href=\"#fn{number}\""
            )),
            "{rendered}"
        );
    }
}
