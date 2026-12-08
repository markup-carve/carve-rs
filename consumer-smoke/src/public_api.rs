//! Compilation checks from a separate crate, including future-safe construction.

use carve::api::{self, ast, extensions};
use carve::export;

pub fn check() {
    macro_rules! options {
        ($($ty:path),+ $(,)?) => { $(let _ = <$ty>::default();)+ };
    }
    options!(
        api::Options,
        api::WriteOptions,
        api::ImportOptions,
        api::LossOptions,
        api::ImportBudget,
        api::LintOptions,
        api::EncodeOptions,
        api::TreeReadOptions,
        api::MigrateOptions,
        api::prosemirror::ProseMirrorOptions,
        export::ExportOptions,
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
    );
    let mut render = api::Options::default();
    render.heading_shift = 1;
    let write = api::WriteOptions::default();
    let format = api::FormatOptions::default();
    let _ = (render, write, format);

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
    let _ = api::Entry::new("example", "info", "lint", "message");
    let _ = api::Range::new(0, 1);
    let _ = api::Written::default();
    let _ = api::ExtensionDeclaration::new("x.example", "1");
    let _ = export::Target::Markdown;
    let _ = api::ImportFormat::Html;
    let _ = api::extension::Channel::Interactive;
    let _ = extensions::Form::Fence;
    let mut declared =
        api::prosemirror::Declared::new(api::prosemirror::Position::Block, "x");
    declared.content = true;
    let _ = api::prosemirror::MappingEntry::from(declared);
    let _ = api::prosemirror::ProseMirrorError::document("/content/0", "refused");
}
