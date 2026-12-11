//! Compilation checks from a separate crate, including future-safe construction.

use carve::api::{self, ast, extensions};
use carve::export;

pub fn check() {
    macro_rules! options {
        ($($ty:path),+ $(,)?) => { $(let _ = <$ty>::default();)+ };
    }
    options!(
        api::RenderOptions,
        api::WriteOptions,
        api::CommonImportOptions,
        api::HtmlImportOptions,
        api::MarkdownImportOptions,
        api::GfmImportOptions,
        api::DjotImportOptions,
        api::BbcodeImportOptions,
        api::LintOptions,
        api::EncodeOptions,
        api::TreeReadOptions,
        api::MigrateOptions,
        api::prosemirror::ProseMirrorOptions,
        export::CommonExportOptions,
        export::MarkdownExportOptions,
        export::PlainTextExportOptions,
        export::AnsiExportOptions,
        extensions::CitationsOptions,
        extensions::CodeGroupOptions,
        extensions::ColorSwatchOptions,
        extensions::FencedRenderOptions,
        extensions::PresetOptions,
        extensions::IndexOptions,
        extensions::MathBlockOptions,
        extensions::ExternalLinksOptions,
        extensions::HeadingPermalinksOptions,
        extensions::HeadingNumbersOptions,
        extensions::TableOfContentsOptions,
        extensions::HeadingReferenceOptions,
        extensions::AutolinkOptions,
        extensions::LinkPolicyOptions,
        extensions::SmartQuotesOptions,
        extensions::SanitizeSvgOptions,
        extensions::WikilinksOptions,
        extensions::CodeCalloutsOptions,
        extensions::DetailsOptions,
        extensions::SpoilerOptions,
        extensions::GlossaryOptions,
        extensions::ListTableOptions,
        extensions::TocPlacementOptions,
        extensions::SemanticSpanOptions,
        extensions::InlineFootnotesToParenthesesOptions,
        extensions::TabNormalizeOptions,
        extensions::DefaultAttributesOptions,
    );
    let _ = extensions::QuoteGlyphs::new("\u{201c}", "\u{201d}", "\u{2018}", "\u{2019}")
        .with_apostrophe("'");
    let _ = extensions::default_attributes(
        extensions::DefaultAttributesOptions::default().with_attribute("table", "class", "t"),
    );
    let _ = extensions::tab_normalize(extensions::TabNormalizeOptions::default().with_width(4));
    let _ = extensions::Highlighter::new(|r| Some(r.code.to_string()));
    let _ = extensions::DiagramBuilder::new(|r| Ok(r.source.to_string()));
    let _ = extensions::MathBuilder::new(|r| Ok(r.tex.to_string()));
    let _ = extensions::UrlGenerator::new(|r| Some(r.page.to_string()));
    let _ = extensions::CslItem::new(serde_json::json!({"id": "x"}));
    let mut render = api::RenderOptions::default();
    render.heading_shift = 1;
    let write = api::WriteOptions::default();
    let format = api::FormatOptions::default();
    render.allow_losses = vec![api::DiagnosticCode::DestinationDenied];
    render.code_block_renderer = Some(api::CodeBlockRenderer::new(|request| {
        request
            .node
            .syntax
            .as_ref()
            .map(|_| request.default_html.to_string())
    }));
    let mut lint = api::LintOptions::default();
    lint.rules
        .insert("bare-html-tag".into(), api::RuleSetting::Off);
    lint.platforms.push(api::Platform::Github);
    assert_eq!(
        ("on").parse::<api::RuleSetting>().ok(),
        Some(api::RuleSetting::On)
    );
    assert_eq!(api::Platform::Github.as_str(), "github");
    let _ = (render, write, format, lint);

    let node = ast::Node::Text(Box::default());
    assert_eq!(
        match node {
            ast::Node::Text(_) => 1,
            ast::Node::Paragraph(_) => 2,
            _ => 0,
        },
        1
    );
    let _ = ast::XrefDisplay::default();
    let pos = ast::Pos::default();
    let _: Option<&ast::Str> = pos.file.as_ref();
    let _: (usize, usize) = (pos.start(), pos.end());
    let _ = api::Entry::new("example", "info", "lint", "message");
    let _ = api::ByteRange::new(0, 1);
    let _ = api::WriterResult::default();
    let _ = api::ExtensionDeclaration::new("x.example", "1");
    let _ = export::Target::Markdown;
    let _ = api::ImportFormat::Html;
    let _ = api::extension::Channel::Interactive;
    let _ = extensions::Form::Fence;
    let mut declared = api::prosemirror::Declared::new(api::prosemirror::Placement::Block, "x");
    declared.content = true;
    let _ = api::prosemirror::MappingEntry::from(declared);
    let _ = api::Error::prosemirror_document("/content/0", "refused");
}
