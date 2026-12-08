//! carve#6975: an `<img>` without `src` keeps the image (C2-M-050), which the writer writes with an
//! empty destination and reports with `image-src-unknown` (C2-W-011). The cases are CC-2518 to
//! CC-2522 of the pinned carve spec.
use crate::cli_stdin::WriteStdin;
use crate::common;

use carve::api::{self, ImportOptions, WriteOptions};
use common::parse_json;
use std::process::{Command, Stdio};

fn import(html: &str) -> (String, String, Vec<String>) {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let tree = parse_json(&api::encode_tree_with(&imported.tree, {
        let mut value = api::EncodeOptions::default();
        value.positions = false;
        value
    }));
    let written = api::Carve::new()
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .unwrap();
    let codes = written
        .diagnostics
        .iter()
        .map(|e| e.code.to_string())
        .collect();
    (
        tree["children"][0]["children"].to_string(),
        written.source,
        codes,
    )
}

#[test]
fn an_image_without_src_keeps_its_fields() {
    let (tree, source, codes) = import(r#"<p>a <img alt="A" title="T" class="c"> b</p>"#);
    assert_eq!(
        tree,
        r#"[{"type":"text","value":"a "},{"alt":"A","attrs":{"classes":["c"]},"tooltip":"T","type":"image"},{"type":"text","value":" b"}]"#
    );
    assert_eq!(source, "a ![A]( \"T\"){.c} b\n");
    assert_eq!(codes, ["image-src-unknown"]);
}

#[test]
fn a_denied_src_still_gives_the_alt_text() {
    let (_, source, _) = import(r#"<p><img src="javascript:x" alt="A"></p>"#);
    assert_eq!(source, "A\n");
}

#[test]
fn neither_alt_nor_src_reports_both() {
    let (_, source, codes) = import("<p><img></p>");
    assert_eq!(source, "![]()\n");
    assert_eq!(codes, ["image-alt-unknown", "image-src-unknown"]);
}

#[test]
fn the_writer_writes_an_empty_destination_for_a_supplied_tree() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"a "},{"type":"image","alt":"A","tooltip":"T"},{"type":"text","value":" b"}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    let written = api::Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(written.source, "a ![A]( \"T\") b\n");
    let entries: Vec<(String, Option<String>)> = written
        .diagnostics
        .iter()
        .map(|e| (e.code.to_string(), e.path.clone()))
        .collect();
    assert_eq!(
        entries,
        [(
            "image-src-unknown".to_string(),
            Some("/children/0/children/1".to_string())
        )]
    );
}

fn cli(args: &[&str], stdin: &str) -> (Option<i32>, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn the_import_command_fails_only_under_strict_losses() {
    let html = r#"<p><img data-src="x.png" alt="A"></p>"#;
    let (status, stdout, stderr) = cli(&["import", "--from", "html", "-"], html);
    assert_eq!(status, Some(0), "{stderr}");
    assert_eq!(stdout, "![A](){data-src=x.png}\n");
    assert!(
        stderr.starts_with("<stdin>") && stderr.contains(" warning image-src-unknown "),
        "{stderr}"
    );
    let (status, stdout, stderr) = cli(&["import", "--from", "html", "--strict-losses", "-"], html);
    assert_eq!(status, Some(1), "{stderr}");
    assert_eq!(stdout, "");
    assert!(stderr.starts_with("carve[render-loss]:"), "{stderr}");
}
