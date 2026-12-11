//! carve-rs#5626: the 0.2.1 shapes of the standard extension factories.

use carve::api::extensions::{
    self, Bundle, CodeGroupOptions, DefaultAttributesOptions, DiagramBuilder, Highlighter,
    MathBlockOptions, MathBuilder, PresetOptions, QuoteGlyphs, UrlGenerator, WikilinksOptions,
};
use carve::api::{Carve, Error, Mode, ParseOptions, RenderOptions};
use carve::export::{self, ExportOptions};

fn rendered(source: &str, bundle: Bundle, mode: Mode) -> (String, Vec<String>) {
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    let opts = {
        let mut value = RenderOptions::default();
        value.mode = mode;
        value
    };
    let out = host.render_with_diagnostics(source, &opts).unwrap();
    let codes = out.diagnostics.iter().map(|e| e.code.to_string()).collect();
    (out.html, codes)
}

fn failing(name: &str) -> Error {
    Error::option(name, "the test builder refuses it")
}

#[test]
fn a_highlighter_that_declines_keeps_the_core_code_block() {
    let source = "::: code-group\n```js [A]\nx\n```\n\n```sh\ny\n```\n:::\n";
    let options = {
        let mut value = CodeGroupOptions::default();
        value.highlighter = Some(Highlighter::new(|r| {
            (r.language == Some("js")).then(|| format!("<x>{}</x>", r.code))
        }));
        value
    };
    let (html, codes) = rendered(source, extensions::code_group(options), Mode::Interactive);
    assert!(html.contains("<x>x</x>"), "{html}");
    assert!(
        html.contains("<pre><code class=\"language-sh\">y\n</code></pre>"),
        "{html}"
    );
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn a_failing_diagram_builder_writes_the_fallback_and_reports_it() {
    let source = "```mermaid\ngraph TD\n```\n";
    let bundle = extensions::mermaid({
        let mut value = PresetOptions::default();
        value.build = Some(DiagramBuilder::new(|_| Err(failing("build"))));
        value
    });
    let (html, codes) = rendered(source, bundle, Mode::Static);
    assert_eq!(
        html,
        "<pre><code class=\"language-mermaid\">graph TD\n</code></pre>"
    );
    assert_eq!(codes, ["extension-renderer-failed"]);
}

#[test]
fn a_failing_math_builder_writes_the_fallback_and_reports_it() {
    let source = "```math\nx^2\n```\n";
    let bundle = extensions::math_block({
        let mut value = MathBlockOptions::default();
        value.build = Some(MathBuilder::new(|_| Err(failing("build"))));
        value
    });
    let (html, codes) = rendered(source, bundle, Mode::Static);
    assert_eq!(
        html,
        "<pre><code class=\"language-math\">x^2\n</code></pre>"
    );
    assert_eq!(codes, ["extension-renderer-failed"]);
}

#[test]
fn a_url_generator_that_declines_keeps_the_slug() {
    let bundle = extensions::wikilinks({
        let mut value = WikilinksOptions::default();
        value.url_generator = Some(UrlGenerator::new(|r| {
            (r.page == "Home").then(|| "/start".to_string())
        }));
        value
    });
    let (html, _) = rendered(":wiki[Home] :wiki[Big Page#x]", bundle, Mode::Interactive);
    assert!(html.contains("href=\"/start\""), "{html}");
    assert!(html.contains("href=\"big-page#x\""), "{html}");
}

#[test]
fn a_later_default_attribute_replaces_the_earlier_one() {
    let bundle = extensions::default_attributes(
        DefaultAttributesOptions::default()
            .with_attribute("heading", "data-a", "1")
            .with_attribute("heading", "data-a", "2"),
    );
    let opts = {
        let mut value = RenderOptions::default();
        value.sections = false;
        value
    };
    let mut host = Carve::new();
    host.register(bundle).unwrap();
    assert_eq!(
        host.render("# H\n", &opts).unwrap(),
        "<h1 id=\"H\" data-a=\"2\">H</h1>"
    );
}

#[test]
fn quote_glyphs_carry_their_apostrophe_into_an_export() {
    let tree = carve::api::parse("\"It's\"\n", &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.quote_glyphs = Some(QuoteGlyphs::new("«", "»", "‹", "›").with_apostrophe("'"));
        value
    };
    let out = export::to_plain_text(&tree, &options).unwrap().output;
    assert_eq!(out.trim_end(), "«It's»");
}

#[test]
fn quote_glyphs_for_an_unknown_locale_are_english() {
    assert_eq!(
        QuoteGlyphs::for_locale("xx"),
        QuoteGlyphs::new("\u{201c}", "\u{201d}", "\u{2018}", "\u{2019}")
    );
    assert_eq!(QuoteGlyphs::for_locale("de_AT").open_double, "\u{201e}");
}
