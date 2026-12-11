//! Calls every public function of `carve::api` once, from outside the crate.

use carve::api::{
    self, Carve, EncodeOptions, Error, FormatOptions, HtmlImportOptions, LintOptions,
    RenderOptions, WriteOptions,
};

mod public_api;

fn main() -> Result<(), Error> {
    public_api::check();
    // The `carve` binary is this call; a downstream build must reach it.
    let _: fn(Vec<std::ffi::OsString>) -> std::process::ExitCode = carve::run_command_line;
    let o = RenderOptions::default();
    let html = api::render("Hi *there*", &o)?;
    assert_eq!(html, "<p>Hi <strong>there</strong></p>");
    let rendered = api::render_with_diagnostics("x", &o)?;
    assert_eq!(rendered.html, "<p>x</p>");
    let tree = api::parse("# T\n\nx", &o.parse_options())?;
    let parsed = api::parse_with_diagnostics("x", &o.parse_options())?;
    assert_eq!(parsed.suppressed_diagnostics, 0);
    assert_eq!(api::render_tree(&tree, &o)?, api::render("# T\n\nx", &o)?);
    api::render_tree_with_diagnostics(&tree, &o)?;
    let json = api::encode_tree(&tree);
    let mut encode = EncodeOptions::default();
    encode.positions = false;
    let bare = api::encode_tree_with(&tree, encode);
    assert!(!bare.contains("\"pos\""));
    let back = api::decode_tree(
        &api::encode_envelope(&tree),
        &api::TreeReadOptions::default(),
    )?;
    api::validate_tree(&back, &api::TreeReadOptions::default())?;
    assert!(api::decode_tree(&json, &api::TreeReadOptions::default()).is_ok());
    assert!(api::include_dependencies(&tree).is_empty());
    api::lint("# A\n\n# A\n", &LintOptions::default())?;
    let carve = Carve::new();
    let w = WriteOptions::default();
    assert_eq!(
        carve.write_to("html", &tree, &o)?.output,
        api::render("# T\n\nx", &o)?
    );
    let layout = api::parse_with_layout("x", &o.parse_options())?
        .layout
        .into_value();
    assert_eq!(layout["version"], 2);
    assert_eq!(layout["source"], "x");
    let mut write = api::WriteOptions::default();
    write.layout = Some(api::SourceLayout::from(layout));
    assert_eq!(
        carve.write(&api::parse("x", &o.parse_options())?, &write)?,
        "x\n"
    );
    let (a, b) = (
        api::parse("a", &o.parse_options())?,
        api::parse("b", &o.parse_options())?,
    );
    let patch = api::diff_tree(&a, &b)?;
    let patched = api::apply_patch(&a, &patch, &api::PatchOptions::default())?;
    assert_eq!(api::encode_tree(&patched), api::encode_tree(&b));
    assert!(matches!(
        api::migrate_tree("null", &api::MigrateOptions::default()),
        Err(Error::Tree(_))
    ));
    assert_eq!(
        carve.format("# T\n\nx", &FormatOptions::default())?,
        "= T\n\nx\n"
    );
    assert_eq!(carve.write(&tree, &w)?, "= T\n\nx\n");
    let imported =
        api::import_document("<p>Hi <strong>x</strong></p>", HtmlImportOptions::default())?;
    assert_eq!(imported.source, "Hi *x*\n");
    assert_eq!(
        carve
            .import_document("<p>x</p>", HtmlImportOptions::default())?
            .source,
        "x\n"
    );
    check_import(&carve, api::MarkdownImportOptions::default())?;
    check_import(&carve, api::GfmImportOptions::default())?;
    check_import(&carve, api::DjotImportOptions::default())?;
    let mut tabs = Carve::new();
    tabs.enable_standard(
        api::StandardExtension::Tabs,
        api::StandardOptions::new().with_renderer(true),
    )?;
    assert!(
        tabs.render(":::: tabs\n::: tab \"A\"\nx\n:::\n::::\n", &o)?
            .starts_with("<div class=\"tabs\"")
    );
    let response = api::json::call(r#"{"call":"render","source":"x"}"#);
    assert_eq!(response, r#"{"ok":{"html":"<p>x</p>"}}"#);
    assert_eq!(api::json::status(&response), 0);
    println!("consumer smoke: ok");
    Ok(())
}

fn check_import<O: api::ImportTargetOptions + Clone>(
    carve: &Carve,
    options: O,
) -> Result<(), Error> {
    assert_eq!(
        api::import_document("# Heading", options.clone())?.source,
        "= Heading\n"
    );
    assert_eq!(
        carve.import_document("# Heading", options)?.source,
        "= Heading\n"
    );
    Ok(())
}
