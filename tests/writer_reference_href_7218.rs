//! carve#7218: a supplied keyed link's href must agree with the source that reads back.

use carve::api::{self, Carve, WriteOptions};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn written(document: &Value) -> (String, Vec<(String, String)>, bool) {
    let tree = api::decode_tree(&document.to_string()).unwrap();
    let writer = Carve::new();
    let result = writer
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let diagnostics = result
        .diagnostics
        .iter()
        .map(|entry| (entry.code.clone(), entry.path.clone().unwrap_or_default()))
        .collect();
    let refused = writer.write(&tree, &WriteOptions::default()).is_err();
    (result.output, diagnostics, refused)
}

fn link(href: &str, key: &str, text: &str) -> Value {
    json!({"type":"link", "href":href, "key":key, "namespace":"link", "refForm":"full",
        "children":[{"type":"text", "value":text}]})
}

fn definition(href: &str, key: &str) -> Value {
    json!({"type":"link_reference_definition", "href":href, "key":key, "namespace":"link"})
}

fn document(children: &[Value]) -> Value {
    json!({"type":"document", "astVersion":"2.0", "srcByteLength":0, "children":children})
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
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        "carve[writer-refused]: writer carve: the source cannot be returned without its loss report: field-unspellable at /children/0/children/0/href\n"
    );
}
