//! carve-rs#5629: `import_document` is the one import call; the options value
//! names the format and carries heading ids and the abbreviation switch.

use carve::api::{self, Abbreviations, Carve, Error, ImportFormat, ImportOptions};

fn import(input: &str, opts: &ImportOptions) -> Result<String, Error> {
    Carve::new()
        .import_document(input, opts)
        .map(|imported| imported.source)
}

fn with_ids(from: ImportFormat, ids: &[&str]) -> ImportOptions {
    let mut opts = ImportOptions::new(from);
    opts.preserve_heading_ids = Some(ids.iter().map(|id| (*id).to_owned()).collect());
    opts
}

#[test]
fn new_selects_the_format_and_keeps_every_default() {
    let opts = ImportOptions::new(ImportFormat::Djot);
    assert_eq!(opts.from, ImportFormat::Djot);
    let mut html = opts.clone();
    html.from = ImportFormat::Html;
    assert_eq!(html, ImportOptions::default());
    assert!(import("_a_", &opts).is_ok());
}

#[test]
fn heading_ids_are_an_option_of_markdown_and_gfm() {
    for from in [ImportFormat::Markdown, ImportFormat::Gfm] {
        assert_eq!(
            import("# Hello World\n", &with_ids(from, &["legacy-hello"])).unwrap(),
            "{#legacy-hello}\n= Hello World\n",
            "{from:?}"
        );
    }
    for from in [ImportFormat::Html, ImportFormat::Djot, ImportFormat::Bbcode] {
        assert_eq!(
            import("x", &with_ids(from, &["a"])).unwrap_err(),
            Error::Option {
                option: "preserveHeadingIds".into(),
                message: "Markdown or GFM only".into(),
            },
            "{from:?}"
        );
    }
}

#[test]
fn heading_ids_match_the_json_boundary() {
    let reply: serde_json::Value = serde_json::from_str(&api::json::call(
        &serde_json::json!({
            "call": "importDocument",
            "from": "gfm",
            "source": "# Hello World\n",
            "options": {"preserveHeadingIds": ["legacy-hello"]}
        })
        .to_string(),
    ))
    .unwrap();
    assert_eq!(
        reply["ok"]["source"],
        import(
            "# Hello World\n",
            &with_ids(ImportFormat::Gfm, &["legacy-hello"])
        )
        .unwrap()
    );
}

#[test]
fn abbreviations_auto_follows_the_format() {
    let input = "*[HTML]: Hyper Text Markup Language\n\nHTML\n";
    let read = |from, abbreviations| {
        let mut opts = ImportOptions::new(from);
        opts.dialect.abbreviations = abbreviations;
        import(input, &opts).unwrap()
    };
    let gfm_auto = read(ImportFormat::Gfm, Abbreviations::Auto);
    assert_eq!(gfm_auto, read(ImportFormat::Gfm, Abbreviations::On));
    assert_ne!(gfm_auto, read(ImportFormat::Gfm, Abbreviations::Off));
    let markdown_auto = read(ImportFormat::Markdown, Abbreviations::Auto);
    assert_eq!(
        markdown_auto,
        read(ImportFormat::Markdown, Abbreviations::Off)
    );
    assert_eq!(read(ImportFormat::Markdown, Abbreviations::On), gfm_auto);
    assert!(Abbreviations::Auto.reads(true) && !Abbreviations::Auto.reads(false));
}

#[test]
fn a_set_abbreviation_switch_is_refused_outside_markdown() {
    for (from, abbreviations) in [
        (ImportFormat::Html, Abbreviations::On),
        (ImportFormat::Djot, Abbreviations::Off),
    ] {
        let mut opts = ImportOptions::new(from);
        opts.dialect.abbreviations = abbreviations;
        assert_eq!(
            import("x", &opts).unwrap_err(),
            Error::Option {
                option: "abbreviations".into(),
                message: "Markdown or GFM only".into(),
            },
            "{from:?}"
        );
    }
}
