//! PROVISIONAL `semanticSpan` and `smartQuotes` of `carve::api::extensions`,
//! ported from carve-js (test/extensions/blocks-inline.test.ts).

use carve::api::extensions::{self, Bundle, SmartQuotesOptions};
use carve::api::{self, Carve, LintOptions, RenderOptions};

fn html_with(source: &str, bundle: Bundle, opts: &RenderOptions) -> String {
    let mut carve = Carve::new();
    carve.register(bundle).unwrap();
    carve.render(source, opts).unwrap()
}

fn smart() -> RenderOptions {
    {
        let mut value = RenderOptions::default();
        value.smart_typography = true;
        value
    }
}

fn quotes(source: &str, options: &SmartQuotesOptions) -> String {
    html_with(source, extensions::smart_quotes(options.clone()), &smart())
}

fn locale(name: &str) -> SmartQuotesOptions {
    {
        let mut value = SmartQuotesOptions::default();
        value.locale = Some(name.into());
        value
    }
}

fn lint_codes(source: &str, extensions: &[&str]) -> Vec<String> {
    let opts = {
        let mut value = LintOptions::default();
        value.extensions = extensions
            .iter()
            .map(|e| e.parse().expect("catalog extension"))
            .collect();
        value
    };
    api::lint(source, &opts)
        .unwrap()
        .diagnostics
        .into_iter()
        .map(|e| e.code.to_string())
        .collect()
}

#[test]
fn semantic_span_renders_the_four_added_keys_in_the_0_1_nesting_order() {
    let html = |s: &str| {
        html_with(
            s,
            extensions::semantic_span(extensions::SemanticSpanOptions::default()),
            &RenderOptions::default(),
        )
    };
    assert_eq!(
        html("[x]{samp} [y]{var} [z]{cite} [w]{dfn=term}"),
        "<p><samp>x</samp> <var>y</var> <cite>z</cite> <dfn title=\"term\">w</dfn></p>"
    );
    assert_eq!(html("[x]{kbd samp}"), "<p><kbd><samp>x</samp></kbd></p>");
    assert_eq!(
        api::render("[x]{samp}", &RenderOptions::default()).unwrap(),
        "<p><span samp=\"\">x</span></p>"
    );
}

#[test]
fn semantic_span_nests_with_the_core_keys_and_keeps_an_authored_title_outside() {
    let html = |s: &str| {
        html_with(
            s,
            extensions::semantic_span(extensions::SemanticSpanOptions::default()),
            &RenderOptions::default(),
        )
    };
    assert_eq!(
        html("[x]{abbr=A dfn=D title=T}"),
        "<p><dfn title=\"T\"><abbr title=\"A\">x</abbr></dfn></p>"
    );
    assert_eq!(html("[x]{Samp=1 cite}"), "<p><cite Samp=\"1\">x</cite></p>");
}

#[test]
fn semantic_quote_wraps_other_keys_and_uses_only_a_valued_cite_as_its_source() {
    let html = |s: &str| {
        html_with(
            s,
            extensions::semantic_span(extensions::SemanticSpanOptions::default()),
            &RenderOptions::default(),
        )
    };
    assert_eq!(html("[hello]{q}"), "<p><q>hello</q></p>");
    assert_eq!(
        html("[hello]{q cite=\"https://example.org/a\"}"),
        "<p><q cite=\"https://example.org/a\">hello</q></p>"
    );
    assert_eq!(
        html("[hello]{cite=\"https://example.org/a\" q}"),
        "<p><q cite=\"https://example.org/a\">hello</q></p>"
    );
    assert_eq!(html("[hello]{q cite}"), "<p><q><cite>hello</cite></q></p>");
    assert_eq!(
        html("[hello]{q cite=\"\"}"),
        "<p><q><cite>hello</cite></q></p>"
    );
    assert_eq!(
        html("[hello]{q cite=\"https://example.org/a\" dfn=term}"),
        "<p><q cite=\"https://example.org/a\"><dfn title=\"term\">hello</dfn></q></p>"
    );
    assert_eq!(
        html("[hello]{q cite=\"javascript:alert(1)\"}"),
        "<p><q cite=\"\">hello</q></p>"
    );
    assert_eq!(
        html("[hello]{cite=\"https://example.org/a\"}"),
        "<p><cite>hello</cite></p>"
    );
    assert_eq!(
        api::render("[hello]{q}", &RenderOptions::default()).unwrap(),
        "<p><span q=\"\">hello</span></p>"
    );
}

#[test]
fn semantic_quote_citation_value_is_not_reported_as_ignored() {
    assert!(
        !lint_codes(
            "[hello]{q cite=\"https://example.org/a\"}\n",
            &["carve.semanticSpan"]
        )
        .contains(&"semantic-attribute-value-ignored".into())
    );
    assert!(
        lint_codes("[hello]{cite=source}\n", &["carve.semanticSpan"])
            .contains(&"semantic-attribute-value-ignored".into())
    );
}

#[test]
fn semantic_span_makes_lint_report_the_added_keys_outside_a_span() {
    let source = "{samp}\nOutput text.\n";
    assert_eq!(
        lint_codes(source, &["carve.semanticSpan"]),
        ["semantic-attribute-outside-span"]
    );
    assert_eq!(lint_codes(source, &[]), Vec::<String>::new());
    assert_eq!(
        lint_codes("[x]{samp=1}\n", &["carve.semanticSpan"]),
        ["semantic-attribute-value-ignored"]
    );
}

#[test]
fn smart_quotes_write_the_locale_quotes_and_apostrophes() {
    assert_eq!(
        quotes("\"Hi\" it's 'x'", &locale("de")),
        "<p>„Hi“ it’s ‚x‘</p>"
    );
    let off = {
        let mut value = RenderOptions::default();
        value.smart_typography = false;
        value
    };
    let plain = html_with("\"Hi\"", extensions::smart_quotes(locale("de")), &off);
    assert_eq!(plain, "<p>\"Hi\"</p>");
}

#[test]
fn smart_quotes_use_the_exact_locale_then_its_language_then_english() {
    assert_eq!(quotes("\"a\"", &locale("de_CH")), "<p>«a»</p>");
    assert_eq!(quotes("\"a\"", &locale("fr-CA")), "<p>«&nbsp;a&nbsp;»</p>");
    assert_eq!(quotes("\"a\"", &locale("xx")), "<p>“a”</p>");
    let close = {
        let mut value = SmartQuotesOptions::default();
        value.close_double_quote = Some("!".into());
        value
    };
    assert_eq!(quotes("\"a\"", &close), "<p>“a!</p>");
}

#[test]
fn smart_quotes_list_the_supported_locales() {
    let locales = extensions::smart_quote_locales();
    assert_eq!(locales.len(), 20);
    assert!(
        locales
            .iter()
            .all(|l| extensions::is_smart_quote_locale_supported(l))
    );
    assert_eq!(locales[0], "en");
    assert!(extensions::is_smart_quote_locale_supported("de-AT"));
    assert!(!extensions::is_smart_quote_locale_supported("xx"));
}

#[test]
fn both_select_by_name_on_a_host() {
    let mut carve = Carve::new();
    carve
        .enable_standard(
            "carve.semanticSpan"
                .parse()
                .expect("standard extension name"),
            carve::api::StandardOptions::new().with_renderer(true),
        )
        .unwrap();
    carve
        .enable_standard(
            "carve.smartQuotes"
                .parse()
                .expect("standard extension name"),
            carve::api::StandardOptions::new().with_renderer(true),
        )
        .unwrap();
    assert_eq!(
        carve.render("[x]{var} \"y\"", &smart()).unwrap(),
        "<p><var>x</var> “y”</p>"
    );
}

#[test]
fn outside_span_reads_the_keys_of_the_node_not_those_of_its_inline_spans() {
    assert_eq!(
        lint_codes(
            "{kbd=V}\nPara [[x]{abbr}]{samp}.\n",
            &["carve.semanticSpan"]
        ),
        ["semantic-attribute-outside-span"]
    );
    assert_eq!(
        lint_codes("{abbr=V}\nPara [x]{abbr=V}.\n", &[]),
        ["semantic-attribute-outside-span"]
    );
}
