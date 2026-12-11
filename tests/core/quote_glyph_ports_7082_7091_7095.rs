//! Ports the quote-source expectations of 0.1.14 `tests/quotes_only_typography.rs`.

use carve::api::extensions::{self, IndexOptions, SmartQuotesOptions};
use carve::api::{self, Carve, RenderOptions};
use carve::export::{self, ExportOptions};

fn straight_quotes() -> SmartQuotesOptions {
    {
        let mut value = SmartQuotesOptions::default();
        value.open_double_quote = Some("\"".into());
        value.close_double_quote = Some("\"".into());
        value.open_single_quote = Some("'".into());
        value.close_single_quote = Some("'".into());
        value
    }
}

fn host() -> Carve {
    let mut host = Carve::new();
    host.register(extensions::smart_quotes(straight_quotes()))
        .unwrap();
    host
}

fn smart() -> RenderOptions {
    {
        let mut value = RenderOptions::default();
        value.smart_typography = true;
        value
    }
}

#[test]
fn custom_quote_glyph_reaches_apostrophes() {
    let rendered = host()
        .render("He said \"hi\"; it's fine...", &smart())
        .unwrap();
    assert_eq!(rendered, "<p>He said \"hi\"; it's fine…</p>");
}

#[test]
fn custom_quote_glyph_reaches_each_text_export() {
    let source = "He said \"hi\"... a--b\n";
    let tree = api::parse(source, &(smart()).parse_options()).unwrap();
    let expected = "He said \"hi\"… a–b\n";
    let options = {
        let mut value = ExportOptions::default();
        value.quote_glyphs = Some(extensions::QuoteGlyphs::new("\"", "\"", "'", "'"));
        value
    };
    for target in [
        export::Target::Markdown,
        export::Target::Plain,
        export::Target::Ansi,
    ] {
        assert_eq!(
            export::export_to(target, &tree, &options).unwrap().output,
            expected
        );
        assert_eq!(
            Carve::new()
                .write_to(target.as_str(), &tree, &options)
                .unwrap()
                .output,
            expected
        );
        assert_eq!(
            host()
                .write_to(target.as_str(), &tree, &ExportOptions::default())
                .unwrap()
                .output,
            expected
        );
    }
}

#[test]
fn turning_smart_typography_off_keeps_cross_references_with_their_headings() {
    let source = "# \"Q\"\n\n</#Q>\n";
    let tree = api::parse(source, &(smart()).parse_options()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.smart_typography = false;
        value.quote_glyphs = Some(extensions::QuoteGlyphs::new("\"", "\"", "'", "'"));
        value
    };
    let html = host()
        .render_tree(&tree, &{
            let mut value = RenderOptions::default();
            value.smart_typography = false;
            value
        })
        .unwrap();
    assert!(html.contains("<a href=\"#Q\">\"Q\"</a>"), "{html}");
    for target in [
        export::Target::Markdown,
        export::Target::Plain,
        export::Target::Ansi,
    ] {
        let output = export::export_to(target, &tree, &options).unwrap().output;
        assert!(output.matches("\"Q\"").count() >= 2, "{target:?}: {output}");
        assert!(
            !output.contains('“') && !output.contains('”'),
            "{target:?}: {output}"
        );
    }
}

#[test]
fn custom_quotes_precede_owned_heading_transforms_on_both_render_paths() {
    let mut renderer = Carve::new();
    renderer
        .register(extensions::heading_numbers(
            extensions::HeadingNumbersOptions::default(),
        ))
        .unwrap();
    renderer
        .register(extensions::smart_quotes({
            let mut value = SmartQuotesOptions::default();
            value.locale = Some("de".into());
            value
        }))
        .unwrap();
    let source = "{#a}\n= \"A\"\n\n{#s}\n= </#a>\n";
    let from_source = renderer.render(source, &smart()).unwrap();
    let tree = api::parse(source, &(smart()).parse_options()).unwrap();
    let from_tree = renderer.render_tree(&tree, &smart()).unwrap();
    assert_eq!(from_source, from_tree);
    assert!(!from_source.contains("“A”"), "{from_source}");
    assert!(from_source.contains("„A“"), "{from_source}");
}

#[test]
fn custom_quote_glyph_reaches_generated_names_and_cross_references() {
    let renderer = host();
    let task = renderer.render("- [ ] \"q\"", &smart()).unwrap();
    assert!(task.contains("aria-label=\"&quot;q&quot;\""), "{task}");
    let xref = renderer.render("# \"Q\"\n\n</#Q>\n", &smart()).unwrap();
    assert!(xref.contains("<a href=\"#Q\">\"Q\"</a>"), "{xref}");

    let mut indexed = host();
    indexed
        .register(extensions::index(IndexOptions::default()))
        .unwrap();
    let index = indexed
        .render(":index[\"quoted\" term]\n\n::: index\n:::\n", &smart())
        .unwrap();
    assert!(
        index.contains("aria-label=\"Back to &quot;quoted&quot; term\""),
        "{index}"
    );
}

#[test]
fn five_hundred_apostrophe_variants_keep_the_selected_single_quote() {
    let renderer = host();
    for n in 0..500 {
        let source = match n % 4 {
            0 => format!("He said \"q{n}\"; it's fine..."),
            1 => format!("> He said \"q{n}\"; it's fine..."),
            2 => format!("- He said \"q{n}\"; it's fine..."),
            _ => format!("*He said \"q{n}\"; it's fine...*"),
        };
        let html = renderer.render(&source, &smart()).unwrap();
        assert!(
            html.contains(&format!("\"q{n}\"; it's fine…")),
            "{source}: {html}"
        );
    }
}

#[test]
fn five_hundred_export_variants_keep_other_smart_punctuation() {
    let renderer = host();
    let options = ExportOptions::default();
    for n in 0..500 {
        let source = format!("He said \"q{n}\"... a--b\n");
        let tree = api::parse(&source, &(smart()).parse_options()).unwrap();
        let expected = format!("He said \"q{n}\"… a–b\n");
        for target in ["markdown", "plain", "ansi"] {
            let output = renderer.write_to(target, &tree, &options).unwrap().output;
            assert_eq!(output, expected, "{target}: {source}");
        }
    }
}

#[test]
fn five_hundred_generated_name_variants_follow_selected_quotes() {
    let mut renderer = host();
    renderer
        .register(extensions::index(IndexOptions::default()))
        .unwrap();
    for n in 0..500 {
        let source = match n % 3 {
            0 => format!("- [ ] \"q{n}\""),
            1 => format!("# \"q{n}\"\n\n</#q{n}>\n"),
            _ => format!(":index[\"q{n}\" term]\n\n::: index\n:::\n"),
        };
        let html = renderer.render(&source, &smart()).unwrap();
        let escaped = format!("&quot;q{n}&quot;");
        let visible = format!("\"q{n}\"");
        assert!(
            html.contains(&escaped) || html.contains(&visible),
            "{source}: {html}"
        );
        assert!(
            !html.contains('“') && !html.contains('”'),
            "{source}: {html}"
        );
    }
}

#[test]
fn locale_quotes_reach_heading_ids_with_and_without_transforms() {
    let expected = "<section id=\"「Q」\">\n  <h1>「Q」</h1>\n  <p>&lt;/#Q&gt;</p>\n</section>";
    for with_index in [false, true] {
        let mut host = Carve::new();
        host.register(extensions::smart_quotes({
            let mut value = SmartQuotesOptions::default();
            value.locale = Some("ja".into());
            value
        }))
        .unwrap();
        if with_index {
            host.register(extensions::index(IndexOptions::default()))
                .unwrap();
        }
        assert_eq!(
            host.render("# \"Q\"\n\n</#Q>\n", &smart()).unwrap(),
            expected
        );
    }
}
