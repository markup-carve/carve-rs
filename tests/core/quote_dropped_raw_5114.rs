//! carve-rs#5114: a raw block of another format writes nothing (C2-H-054), so
//! it does not push a quote's one paragraph out of the one-line form (C2-H-006).

use carve::RenderOptions;

fn html(src: &str) -> String {
    carve::render(src, &RenderOptions::default())
}

fn raw_losses(src: &str) -> Vec<String> {
    carve::render_with_diagnostics(src, &RenderOptions::default())
        .diagnostics
        .iter()
        .filter(|d| d.code.starts_with("raw-format"))
        .map(|d| d.message.clone())
        .collect()
}

#[test]
fn a_dropped_raw_block_keeps_the_quote_compact() {
    for src in [
        "> para\n> ```=latex\n> x\n> ```\n",
        "> ```=latex\n> x\n> ```\n> para\n",
        "> para\n> ```=latex\n> x\n> ```\n> ```=typst\n> y\n> ```\n",
        "> para\n> ```=latex\n> x\n> ```\n> %%%\n> c\n> %%%\n",
    ] {
        assert_eq!(html(src), "<blockquote><p>para</p></blockquote>", "{src}");
    }
    assert_eq!(
        html("> > para\n> > ```=latex\n> > x\n> > ```\n"),
        "<blockquote>\n  <blockquote><p>para</p></blockquote>\n</blockquote>"
    );
}

#[test]
fn a_raw_html_block_is_still_a_visible_child() {
    assert_eq!(
        html("> para\n> ```=html\n> <b>x</b>\n> ```\n"),
        "<blockquote>\n  <p>para</p>\n  <pre><code class=\"language-html\">&lt;b&gt;x&lt;/b&gt;\n</code></pre>\n</blockquote>"
    );
}

#[test]
fn the_compact_quote_reports_each_dropped_raw_once_in_source_order() {
    assert_eq!(
        raw_losses("> ```=latex\n> x\n> ```\n> a `y`{=typst} b\n> ```=svg\n> z\n> ```\n"),
        [
            "Dropped block raw format \"latex\" while rendering HTML",
            "Dropped inline raw format \"typst\" while rendering HTML",
            "Dropped block raw format \"svg\" while rendering HTML",
        ]
    );
}

#[test]
fn a_refused_compact_form_reports_the_raw_once() {
    // A bare image paragraph is not compact (C2-H-007), so the quote expands.
    let src = "> ```=latex\n> x\n> ```\n> ![a](i.png)\n";
    assert!(html(src).starts_with("<blockquote>\n"));
    assert_eq!(raw_losses(src).len(), 1);
}
