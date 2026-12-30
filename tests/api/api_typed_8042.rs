use carve::api::{
    self, LayoutEncoding, LineEndings, MigrateOptions, NodeType, ParseOptions, StandardExtension,
    WriterExtension,
};
use serde_json::json;

#[test]
fn parsed_layout_exposes_typed_source_and_node_facts() {
    let parsed = api::parse_with_layout("= Title\n", &ParseOptions::default())
        .expect("valid typed API result");
    let record = parsed
        .layout
        .record()
        .expect("engine layout has a typed record");
    assert_eq!(record.version, 2);
    assert_eq!(record.encoding, LayoutEncoding::Utf8);
    assert_eq!(record.line_endings, LineEndings::Lf);
    assert_eq!(record.source, "= Title\n");
    assert!(record.nodes.iter().any(|entry| entry.path == "/children/0"));
    let rebuilt = api::SourceLayout::from_record(record.clone()).expect("typed layout record");
    assert_eq!(rebuilt.record(), Some(record));
    assert_eq!(rebuilt.as_value(), parsed.layout.as_value());
    assert_eq!(
        parsed.layout.to_json(),
        parsed.layout.as_value().to_string()
    );
}

#[test]
fn closed_names_and_migrated_envelope_are_typed() {
    let tabs: StandardExtension = "carve.tabs".parse().expect("valid typed API result");
    assert_eq!(tabs, StandardExtension::Tabs);
    assert!("carve.typo".parse::<StandardExtension>().is_err());
    assert!("carve.tab".parse::<StandardExtension>().is_err());
    let writing = api::WriteOptions::default().with_writer_extensions([
        WriterExtension::Standard(StandardExtension::Tabs),
        WriterExtension::Tab,
    ]);
    assert_eq!(
        writing.writer_extensions().expect("valid typed API result"),
        vec![
            WriterExtension::Standard(StandardExtension::Tabs),
            WriterExtension::Tab
        ]
    );
    let tree = api::parse("= Title\n", &ParseOptions::default()).expect("valid source");
    for name in [
        WriterExtension::Tab,
        WriterExtension::Standard(StandardExtension::ImgFenceImg),
        WriterExtension::Standard(StandardExtension::ImgFenceImage),
    ] {
        let options = api::WriteOptions::default().with_writer_extensions([name.clone()]);
        assert_eq!(
            options.writer_extensions().expect("writer extension names"),
            vec![name]
        );
        assert!(api::Carve::new().write(&tree, &options).is_ok());
    }
    let formatting = api::FormatOptions::default().with_writer_extensions([WriterExtension::Tab]);
    assert_eq!(
        formatting.writer_extensions().expect("formatter names"),
        vec![WriterExtension::Tab]
    );
    assert!(api::Carve::new().format("= Title\n", &formatting).is_ok());
    let paragraph: NodeType = "paragraph".parse().expect("valid typed API result");
    assert_eq!(paragraph, NodeType::Paragraph);
    assert_eq!(
        serde_json::to_string(&paragraph).expect("valid typed API result"),
        "\"paragraph\""
    );

    let old = json!({"astVersion":"1.2","document":{
        "type":"document","astVersion":"1.2","children":[]
    }});
    let migrated = api::migrate_tree(&old.to_string(), &MigrateOptions::default())
        .expect("valid typed API result");
    let envelope = migrated.envelope.expect("envelope input");
    assert_eq!(envelope.ast_version(), "3.0");
    assert_eq!(envelope.document(), migrated.tree.document());
    assert_eq!(envelope.extensions(), None);
}

#[test]
fn writer_names_round_trip_the_catalog_and_their_writer() {
    let catalog: serde_json::Value =
        serde_json::from_str(include_str!("../../spec-data/extensions.json"))
            .expect("catalog JSON");
    let tree = api::parse("= Title\n", &ParseOptions::default()).expect("valid source");
    for row in catalog["extensions"].as_array().expect("catalog rows") {
        if row.get("parent").is_some() {
            continue;
        }
        let name = row["name"].as_str().expect("catalog name");
        let standard: StandardExtension = name.parse().expect("standard name");
        let writer: WriterExtension = name.parse().expect("writer name");
        assert_eq!(writer, WriterExtension::Standard(standard), "{name}");
        let options = api::WriteOptions::default().with_writer_extensions([writer.clone()]);
        assert_eq!(
            options.writer_extensions().expect("writer extension names"),
            vec![writer]
        );
        assert!(api::Carve::new().write(&tree, &options).is_ok(), "{name}");
    }
}

/// A cast is public API: a new catalog name takes the next discriminant and moves none of 0.2.3.
#[test]
fn a_new_standard_name_keeps_the_published_discriminants() {
    assert_eq!(StandardExtension::Autolink as isize, 0);
    assert_eq!(StandardExtension::Tabs as isize, 35);
    assert_eq!(StandardExtension::Wiki as isize, 39);
    assert_eq!(StandardExtension::TableChart as isize, 40);
}

#[test]
fn migrated_envelope_document_keeps_its_own_declarations() {
    let input = json!({
        "astVersion": "3.0",
        "extensions": [{"name": "ex.box", "version": "1", "required": false, "slots": []}],
        "document": {"type": "document", "astVersion": "3.0", "children": []}
    });
    let migrated = api::migrate_tree(&input.to_string(), &MigrateOptions::default())
        .expect("valid envelope migration");
    let envelope = migrated.envelope.expect("envelope input");
    let wire: serde_json::Value = serde_json::from_str(envelope.json()).expect("envelope JSON");
    let typed = carve::ast::owned::wire::to_value(envelope.document()).expect("typed document");
    let mut expected = wire["document"].clone();
    expected
        .as_object_mut()
        .expect("document object")
        .remove("type");
    assert_eq!(typed, expected);
    assert!(typed.get("extensions").is_none());
    assert!(envelope.extensions().is_some());
}

#[test]
fn include_resolver_receives_decoded_options() {
    use carve::api::{IncludeAnswer, Includes, RenderOptions, Request};
    use std::sync::Arc;

    let resolver = Arc::new(|request: &Request<'_>| {
        assert_eq!(request.path, "chapter.crv");
        assert_eq!(request.options.lines.as_deref(), Some("1-1"));
        Ok(IncludeAnswer::new("included\n", "chapter.crv"))
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    let output =
        api::render("{{ chapter.crv @lines:1-1 }}\n", &options).expect("valid typed API result");
    assert!(output.contains("included"));
}

#[test]
fn target_options_select_the_target_and_preserve_shared_settings() {
    use carve::api::{GfmImportOptions, HtmlImportOptions};
    use carve::export::{self, AnsiExportOptions, MarkdownExportOptions};

    fn default_options<T: Default>() -> T {
        T::default()
    }

    let html = "<h1>Title</h1>";
    let typed =
        api::import_document(html, HtmlImportOptions::default()).expect("valid typed API result");
    let borrowed_options = HtmlImportOptions::default();
    let borrowed = api::import_document(html, &borrowed_options).expect("borrowed typed options");
    assert_eq!(
        api::encode_tree(&typed.tree),
        api::encode_tree(&borrowed.tree)
    );
    let gfm = api::import_document("# Title\n", GfmImportOptions::default())
        .expect("valid typed API result");
    let gfm_flat = api::import_document("# Title\n", GfmImportOptions::default())
        .expect("borrowed GFM options");
    assert_eq!(
        api::encode_tree(&gfm.tree),
        api::encode_tree(&gfm_flat.tree)
    );
    let inferred = api::import_document(html, default_options::<HtmlImportOptions>())
        .expect("typed default inferred");
    assert_eq!(
        api::encode_tree(&inferred.tree),
        api::encode_tree(&typed.tree)
    );

    let mut markdown = MarkdownExportOptions::default();
    markdown.heading_shift = Some(1);
    let writer = api::Carve::new();
    assert_eq!(
        export::to_markdown(&typed.tree, &markdown)
            .expect("valid typed API result")
            .output,
        writer
            .write_to("markdown", &typed.tree, &markdown)
            .expect("valid typed API result")
            .output,
    );
    let mut ansi = AnsiExportOptions::default();
    ansi.use_colors = Some(false);
    assert_eq!(
        export::to_ansi(&typed.tree, &ansi)
            .expect("valid typed API result")
            .output,
        writer
            .write_to("ansi", &typed.tree, &ansi)
            .expect("valid typed API result")
            .output,
    );
}

fn same_import<O: api::ImportTargetOptions>(input: &str, typed: O, flat: &api::ImportOptions) {
    let typed = api::import_document(input, typed).expect("typed import");
    let flat = api::import_document(input, flat).expect("flat test baseline");
    assert_eq!(typed.source, flat.source);
    assert_eq!(api::encode_tree(&typed.tree), api::encode_tree(&flat.tree));
    assert_eq!(typed.diagnostics, flat.diagnostics);
    assert_eq!(typed.suppressed_diagnostics, flat.suppressed_diagnostics);
}

fn same_exports(n: usize, word: &str) {
    use carve::export::{
        self, AnsiExportOptions, ExportOptions, MarkdownExportOptions, PlainTextExportOptions,
    };
    let tree = api::parse(
        &format!("= Title {n}\n\n{word}\n"),
        &ParseOptions::default(),
    )
    .expect("Carve source");
    let mut md = MarkdownExportOptions::default();
    md.heading_shift = Some([0_u8, 1, 2][n % 3]);
    let mut old = ExportOptions::default();
    old.heading_shift = md.heading_shift;
    assert_eq!(
        export::to_markdown(&tree, &md).expect("typed Markdown"),
        export::to_markdown(&tree, &old).expect("flat Markdown")
    );
    assert_eq!(
        export::to_plain_text(&tree, &PlainTextExportOptions::default()).expect("typed plain"),
        export::to_plain_text(&tree, &ExportOptions::default()).expect("flat plain")
    );
    let mut ansi = AnsiExportOptions::default();
    ansi.use_colors = Some(n % 2 == 0);
    old.heading_shift = None;
    old.use_colors = ansi.use_colors;
    assert_eq!(
        export::to_ansi(&tree, &ansi).expect("typed ANSI"),
        export::to_ansi(&tree, &old).expect("flat ANSI")
    );
}

#[test]
fn target_options_preserve_1000_document_variants() {
    use carve::api::{
        BbcodeImportOptions, DjotImportOptions, GfmImportOptions, HtmlImportOptions, ImportFormat,
        ImportOptions, MarkdownImportOptions,
    };

    for n in 0..125 {
        let word = format!("item{n}");
        let html = match n % 5 {
            0 => format!("<p>{word}</p>"),
            1 => format!("<blockquote><p>{word}</p></blockquote>"),
            2 => format!("<ul><li>{word}</li></ul>"),
            3 => format!("<table><tr><td>{word}</td></tr></table>"),
            _ => format!("<p><em>{word}</em></p>"),
        };
        let mut html_options = HtmlImportOptions::default();
        html_options.raw_html = n % 2 == 0;
        let mut flat = ImportOptions::new(ImportFormat::Html);
        flat.raw_html = html_options.raw_html;
        same_import(&html, html_options, &flat);
        let markdown = format!("# Title {n}\n\n- {word}\n");
        same_import(
            &markdown,
            MarkdownImportOptions::default(),
            &ImportOptions::new(ImportFormat::Markdown),
        );
        same_import(
            &markdown,
            GfmImportOptions::default(),
            &ImportOptions::new(ImportFormat::Gfm),
        );
        same_import(
            &markdown,
            DjotImportOptions::default(),
            &ImportOptions::new(ImportFormat::Djot),
        );
        let bbcode = format!("[b]{word}[/b]");
        same_import(
            &bbcode,
            BbcodeImportOptions::default(),
            &ImportOptions::new(ImportFormat::Bbcode),
        );

        same_exports(n, &word);
    }
}

#[test]
fn typed_layout_covers_one_thousand_authored_shapes() {
    for index in 0..1000 {
        let level = "=".repeat(index % 6 + 1);
        let source = match index % 4 {
            0 => format!("{level} Title {index}\n\nBody {index}\n"),
            1 => format!("{level} Title {index}\n\n* item {index}\n"),
            2 => format!("> quoted {index}\n\n{level} Title {index}\n"),
            _ => format!("{level} Title {index}\n\n|= A |= B |\n| {index} | value |\n"),
        };
        let parsed = api::parse_with_layout(&source, &ParseOptions::default())
            .expect("generated authored source parses");
        let record = parsed.layout.record().expect("layout has typed record");
        assert_eq!(record.source, source, "case {index}");
        assert_eq!(record.version, 2, "case {index}");
        assert_eq!(
            serde_json::to_value(record).expect("typed record serializes"),
            *parsed.layout.as_value(),
            "case {index}"
        );
    }
}
