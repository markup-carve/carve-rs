//! carve#7258: `CommonMark` import keeps autolink and reference forms.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};
use std::process::Command;

fn import(input: &str, format: ImportFormat) -> (String, usize) {
    let imported = Carve::new()
        .import_from(
            input,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap();
    (imported.source, imported.diagnostics.len())
}

fn markdown(input: &str) -> String {
    import(input, ImportFormat::Markdown).0
}

#[test]
fn keeps_an_angle_uri_autolink() {
    assert_eq!(
        import("<https://example.org/0>\n", ImportFormat::Markdown),
        ("<https://example.org/0>\n".to_owned(), 0)
    );
}

#[test]
fn keeps_a_full_reference_and_its_definition() {
    assert_eq!(
        import("[x][k]\n\n[k]: /u\n", ImportFormat::Markdown),
        ("[x][k]\n\n[k]: /u\n".to_owned(), 0)
    );
}

#[test]
fn matches_the_gfm_route_in_siblings_quotes_lists_and_for_email_autolinks() {
    for input in [
        "a <https://a.b/c> b [x][k] c\n\n[k]: /u\n",
        "> <https://a.b/c> [x][k]\n>\n> [k]: /u\n",
        "- <https://a.b/c>\n- [x][k]\n\n[k]: /u \"T\"\n",
        "mail <user@example.org> and [k][] and [k]\n\n[k]: /u\n",
        "![alt][i]\n\n[i]: /img.png\n",
        "[r]: /u\n```\n\na\nb\n```\n",
    ] {
        assert_eq!(
            markdown(input),
            import(input, ImportFormat::Gfm).0,
            "{input:?}"
        );
    }
}

#[test]
fn keeps_every_empty_title_form() {
    for title in ["\"\"", "''", "()"] {
        assert_eq!(markdown(&format!("[x](/u {title})\n")), "[x](/u \"\")\n");
    }
}

#[test]
fn reads_labels_as_commonmark() {
    let source = markdown("[~~a~~][k]\n\n[k]: /u\n");
    assert_eq!(source, "[\\~\\~a~~][k]\n\n[k]: /u\n");
    assert_eq!(
        carve::api::render(source.as_str(), &carve::api::Options::default()).unwrap(),
        "<p><a href=\"/u\">~~a~~</a></p>"
    );
}

#[test]
fn a_caret_labelled_reference_stays_inline() {
    // `[^1]: /f` would read back as a Carve note.
    let source = markdown("see [x][^1] and [^1]\n\n[^1]: /f\n");
    assert_eq!(source, "see [x](/f) and [\\^1](/f)\n");
    assert_eq!(
        markdown("[^1]: /f\n[k]: /u\n\n[a][k] [^1]\n"),
        "[a][k] [\\^1](/f)\n\n[k]: /u\n"
    );
}

#[test]
fn directory_import_rewrites_the_definition_of_a_reference() {
    let root = std::env::temp_dir().join(format!(
        "carve-import-7258-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let source = root.join("source");
    let target = root.join("target");
    std::fs::create_dir_all(&source).unwrap();
    std::fs::write(
        source.join("a.md"),
        "[Next][n] [again][n]\n\n[n]: b.md#Next\n",
    )
    .unwrap();
    std::fs::write(source.join("b.md"), "# Next\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "import",
            "--from",
            "gfm",
            "--directory",
            source.to_str().unwrap(),
            "--output",
            target.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(target.join("a.crv")).unwrap(),
        "[Next][n] [again][n]\n\n[n]: b.crv#Next\n"
    );
    let report: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(target.join("migration-report.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(report["review"], serde_json::json!([]));
    let links = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|file| file["output"] == "a.crv")
        .map(|file| file["links"].clone());
    assert_eq!(
        links,
        Some(serde_json::json!([{"status": "rewritten", "target": "b.md#Next"}]))
    );
}
