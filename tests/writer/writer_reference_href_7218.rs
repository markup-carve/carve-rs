//! carve#7218: a supplied keyed link's href must agree with the source that reads back.

use crate::cli_stdin::WriteStdin;
use carve::api::{self, Carve, ParseOptions, WriteOptions};
use serde_json::{Value, json};
use std::process::{Command, Stdio};

fn written(document: &Value) -> (String, Vec<(String, String)>, bool) {
    let tree = api::decode_tree(&document.to_string(), &api::TreeReadOptions::default()).unwrap();
    let writer = Carve::new();
    let result = writer
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let diagnostics = result
        .diagnostics
        .iter()
        .map(|entry| {
            (
                entry.code.to_string(),
                entry.path.clone().unwrap_or_default(),
            )
        })
        .collect();
    let refused = writer.write(&tree, &WriteOptions::default()).is_err();
    (result.source, diagnostics, refused)
}

fn link(href: &str, key: &str, text: &str) -> Value {
    json!({"type":"link", "href":href, "key":key, "namespace":"link", "refForm":"full",
        "children":[{"type":"text", "value":text}]})
}

fn definition(href: &str, key: &str) -> Value {
    json!({"type":"link_reference_definition", "href":href, "key":key, "namespace":"link"})
}

fn document(children: &[Value]) -> Value {
    json!({"type":"document", "astVersion":"3.0", "srcByteLength":0, "children":children})
}

fn first_link(value: &mut Value) -> Option<&mut Value> {
    if value.get("type").and_then(Value::as_str) == Some("link") {
        return Some(value);
    }
    if let Some(children) = value.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            if let Some(link) = first_link(child) {
                return Some(link);
            }
        }
    }
    None
}

fn parsed(source: &str) -> Value {
    let writer = Carve::new();
    let tree = writer.parse(source, &ParseOptions::default()).unwrap();
    serde_json::from_str(&api::encode_tree(&tree)).unwrap()
}

fn written_with_href(source: &str, href: &str) -> (String, Vec<(String, String)>, bool) {
    let mut tree = parsed(source);
    first_link(&mut tree).unwrap()["href"] = json!(href);
    written(&tree)
}

#[test]
fn first_definition_decides_every_nested_and_sibling_href() {
    let quote = json!({"type":"block_quote", "children":[{"type":"paragraph", "children":[
        link("/b", "x", "a"), {"type":"text", "value":" "}, link("/a", "x", "b"),
        {"type":"text", "value":" "}, link("/b", "x", "c")]}]});
    let (source, losses, refused) = written(&document(&[
        quote,
        definition("/a", "x"),
        definition("/b", "x"),
    ]));
    assert_eq!(source, "> [a][x] [b][x] [c][x]\n\n[x]: /a\n\n[x]: /b\n");
    assert_eq!(
        losses,
        [
            (
                "field-unspellable".into(),
                "/children/0/children/0/children/0/href".into()
            ),
            (
                "field-unspellable".into(),
                "/children/0/children/0/children/4/href".into()
            ),
        ]
    );
    assert!(refused);
}

#[test]
fn absent_definition_and_heading_targets_are_checked() {
    let cases = [
        (
            vec![json!({"type":"paragraph", "children":[link("/b", "x", "t")]})],
            vec![(
                "field-unspellable".into(),
                "/children/0/children/0/href".into(),
            )],
        ),
        (
            vec![
                json!({"type":"heading", "level":1, "generatedId":"Heading",
                "children":[{"type":"text", "value":"Heading"}]}),
                json!({"type":"paragraph", "children":[link("#Heading", "Heading", "t")]}),
            ],
            vec![],
        ),
        (
            vec![
                json!({"type":"heading", "level":1, "generatedId":"Heading",
                "children":[{"type":"text", "value":"Heading"}]}),
                json!({"type":"paragraph", "children":[link("/other", "Heading", "t")]}),
            ],
            vec![(
                "field-unspellable".into(),
                "/children/1/children/0/href".into(),
            )],
        ),
    ];
    for (children, expected) in cases {
        let (_, losses, refused) = written(&document(&children));
        assert_eq!(losses, expected);
        assert_eq!(refused, !expected.is_empty());
    }
}

#[test]
fn lost_definition_changes_the_effective_first_target() {
    let (source, losses, refused) = written(&document(&[
        json!({"type":"paragraph", "children":[link("/b", "x", "t")]}),
        definition("", "x"),
        definition("/b", "x"),
    ]));
    assert!(source.contains("[x]: /b"), "{source:?}");
    assert_eq!(
        losses,
        [("field-unspellable".into(), "/children/1/href".into())]
    );
    assert!(refused);
}

#[test]
fn edited_heading_uses_the_written_target() {
    let heading = json!({"type":"heading", "level":1, "generatedId":"Old",
        "children":[{"type":"text", "value":"New"}]});
    let paragraph = json!({"type":"paragraph", "children":[link("#Old", "New", "t")]});
    let (source, losses, refused) = written(&document(&[heading, paragraph]));
    assert_eq!(source, "= New\n\n[t][New]\n");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/1/children/0/href".into()
        )]
    );
    assert!(refused);
}

#[test]
fn cli_refuses_without_writing_source() {
    let input = document(&[
        json!({"type":"paragraph", "children":[link("/b", "x", "t")]}),
        definition("/a", "x"),
    ]);
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fmt", "--from-ast", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "carve[writer-refused]: writer carve: the source cannot be returned without its loss report: field-unspellable at /children/0/children/0/href\n"
    );
}

#[test]
fn unused_footnote_heading_does_not_supply_a_target() {
    let source = "[t][Hidden]\n\n[^n]: {#h}\n  = Hidden\n";
    let (output, losses, refused) = written_with_href(source, "#h");
    assert_eq!(output, source);
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/href".into()
        )]
    );
    assert!(refused);
}

#[test]
fn body_headings_precede_used_note_headings() {
    let source = "[t][Hidden] [^n]\n\n[^n]: {#note}\n  = Hidden\n\n{#body}\n= Hidden\n";
    let (_, losses, refused) = written_with_href(source, "#body");
    assert!(losses.is_empty());
    assert!(!refused);
    let (_, losses, refused) = written_with_href(source, "#note");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/href".into()
        )]
    );
    assert!(refused);
}

#[test]
fn nested_reached_note_heading_is_visible() {
    let active = "[t][Hidden] [^outer]\n\n[^outer]: [^inner]\n[^inner]: {#h}\n  = Hidden\n";
    let (_, losses, refused) = written_with_href(active, "#h");
    assert!(losses.is_empty());
    assert!(!refused);
    let inactive = "[t][Hidden]\n\n[^outer]: [^inner]\n[^inner]: {#h}\n  = Hidden\n";
    let (_, losses, refused) = written_with_href(inactive, "#h");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/href".into()
        )]
    );
    assert!(refused);
}

#[test]
fn quote_body_note_precedes_its_caption_note_for_a_heading_reference() {
    let source =
        "[t][Hidden]\n\n> x [^b]\n^ cap [^a]\n\n[^a]: {#a}\n  = Hidden\n\n[^b]: {#b}\n  = Hidden\n";
    let mut tree = parsed(source);
    assert_eq!(first_link(&mut tree).unwrap()["href"], "#b");
    let (output, losses, refused) = written(&tree);
    assert_eq!(output, source);
    assert!(losses.is_empty());
    assert!(!refused);

    let (_, losses, refused) = written_with_href(source, "#a");
    assert_eq!(
        losses,
        [(
            "field-unspellable".into(),
            "/children/0/children/0/href".into()
        )]
    );
    assert!(refused);
}

#[test]
fn thousand_body_and_caption_note_mixes_match_readback() {
    for variant in 0..1000 {
        let label = format!("Hidden{variant}");
        let body = if (variant / 4) % 2 == 0 { "b" } else { "a" };
        let caption = if body == "b" { "a" } else { "b" };
        let host = match variant % 4 {
            0 => format!("> x [^{body}]\n^ cap [^{caption}]"),
            1 => format!("> x [^{body}]\n> y [^{body}]\n^ cap [^{caption}]"),
            2 => format!("| x [^{body}] |\n^ cap [^{caption}]"),
            _ => format!("| x [^{body}] |\n| y [^{body}] |\n^ cap [^{caption}]"),
        };
        let source = format!(
            "[t][{label}]\n\n{host}\n\n[^a]: {{#a}}\n  = {label}\n[^b]: {{#b}}\n  = {label}\n"
        );
        let href = if variant % 5 == 0 { caption } else { body };
        let href = format!("#{href}");
        let (output, losses, refused) = written_with_href(&source, &href);
        if std::env::var_os("CARVE_7218_SLOT_PARITY").is_some() {
            println!(
                "{}",
                serde_json::to_string(&(output.as_str(), &losses)).unwrap()
            );
        }
        let mut reread = parsed(&output);
        let readback = first_link(&mut reread)
            .and_then(|link| link.get("href"))
            .and_then(Value::as_str);
        assert_eq!(
            losses
                .iter()
                .any(|(code, path)| code == "field-unspellable" && path.ends_with("/href")),
            Some(href.as_str()) != readback,
            "variant {variant}: {source:?}"
        );
        assert_eq!(refused, !losses.is_empty(), "variant {variant}");
    }
}

#[test]
fn thousand_heading_and_note_variants_report_readback_href_loss() {
    for variant in 0..1000 {
        let label = format!("Hidden{}", (variant / 10) % 20);
        let note_id = format!("note{}", variant % 10);
        let body = format!("{{#body}}\n= {label}\n");
        let source = match variant / 200 {
            0 => format!("[t][{label}]\n\n[^n]: {{#{note_id}}}\n  = {label}\n"),
            1 => format!("[t][{label}] [^n]\n\n[^n]: {{#{note_id}}}\n  = {label}\n"),
            2 => format!("[t][{label}]\n\n[^n]: {{#{note_id}}}\n  = {label}\n\n{body}"),
            3 => format!("[t][{label}] [^n]\n\n[^n]: {{#{note_id}}}\n  = {label}\n\n{body}"),
            _ => format!("> [t][{label}]\n\n[^n]: {{#{note_id}}}\n  = {label}\n"),
        };
        let href = if variant % 2 == 0 {
            format!("#{note_id}")
        } else {
            "#other".into()
        };
        let (output, losses, _) = written_with_href(&source, &href);
        if std::env::var_os("CARVE_7218_PARITY").is_some() {
            println!(
                "{}",
                serde_json::to_string(&(output.as_str(), &losses)).unwrap()
            );
        }
        let mut reread = parsed(&output);
        let readback = first_link(&mut reread)
            .and_then(|link| link.get("href"))
            .and_then(Value::as_str);
        assert_eq!(
            losses
                .iter()
                .any(|(code, path)| code == "field-unspellable" && path.ends_with("/href")),
            Some(href.as_str()) != readback,
            "variant {variant}: {source:?}"
        );
    }
}
