//! C2-B-146 and C2-W-117: an empty caption has no Carve spelling.

use carve::api::{self, Carve, EncodeOptions, ImportOptions, Options, WriteOptions};
use serde_json::{Value, json};

fn written(tree: &Value) -> (String, Vec<String>) {
    let tree = api::decode_tree(&tree.to_string()).unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .unwrap();
    let losses = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    (result.output, losses)
}

fn host_at(value: &mut Value, kind: &str, path: &str) -> Option<String> {
    if let Some(children) = value.get_mut("children").and_then(Value::as_array_mut) {
        for (index, child) in children.iter_mut().enumerate() {
            if let Some(found) = host_at(child, kind, &format!("{path}/children/{index}")) {
                return Some(found);
            }
        }
    }
    if value["type"] == kind
        && (kind != "paragraph" || value["role"] == "image" || value["role"] == "math")
    {
        value["caption"] = json!({"type": "caption", "children": []});
        return Some(path.to_string());
    }
    None
}

fn with_empty_caption(source: &str, kind: &str) -> (String, Vec<String>, String, String) {
    let tree = api::parse(source, &Options::default()).unwrap();
    let mut value: Value = serde_json::from_str(&api::encode_tree_with(
        &tree,
        EncodeOptions { positions: false },
    ))
    .unwrap();
    let baseline = written(&value).0;
    let path = host_at(&mut value, kind, "").unwrap_or_else(|| panic!("no host {kind}: {value}"));
    let (source, losses) = written(&value);
    (source, losses, baseline, path)
}

#[test]
fn imported_empty_figure_caption_loses_only_the_caption() {
    let imported = api::import_document(
        "<figure><img src=\"i.png\" alt=\"\"><figcaption><a></a></figcaption></figure>",
        &ImportOptions::default(),
    )
    .unwrap();
    let result = Carve::new()
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .unwrap();
    assert_eq!(result.output, "![](i.png)\n");
    let losses: Vec<_> = result
        .diagnostics
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(losses, ["structure-unspellable /children/0/caption"]);
}

#[test]
fn caption_hosts_keep_their_source_and_report_one_loss() {
    for (source, kind) in [
        ("![](i.png)", "paragraph"),
        ("```\nx\n```", "code_block"),
        ("| a |\n| b |", "table"),
        ("> q", "block_quote"),
        ("::: figure\n![a](b)\n:::", "figure_group"),
        ("$$`x`", "paragraph"),
    ] {
        let (actual, losses, baseline, path) = with_empty_caption(source, kind);
        assert_eq!(actual, baseline, "{source:?}");
        assert_eq!(losses, [format!("structure-unspellable {path}/caption")]);
    }
}

#[test]
fn thousand_caption_host_variants_keep_their_baseline_source() {
    let hosts = [
        ("![alt](img.png)", "paragraph"),
        ("```\ncode\n```", "code_block"),
        ("| cell |\n| row |", "table"),
        ("> quote", "block_quote"),
        ("::: figure\n![alt](img.png)\n:::", "figure_group"),
    ];
    for variant in 0..1_000 {
        let (host, kind) = hosts[variant / 200];
        let n = (variant % 200) / 20;
        let wrapper = (variant % 20) / 4;
        let sibling = variant % 4;
        let body = host.replace("img.png", &format!("img{n}.png"));
        let lines: Vec<_> = body.lines().collect();
        let body = match wrapper {
            1 => lines
                .iter()
                .map(|line| format!("> {line}"))
                .collect::<Vec<_>>()
                .join("\n"),
            2 => format!(
                "- {}{}",
                lines[0],
                lines[1..]
                    .iter()
                    .map(|line| format!("\n  {line}"))
                    .collect::<String>()
            ),
            3 => format!("::: note\n{body}\n:::"),
            4 => format!(
                "- > {}{}",
                lines[0],
                lines[1..]
                    .iter()
                    .map(|line| format!("\n  > {line}"))
                    .collect::<String>()
            ),
            _ => body,
        };
        let source = format!(
            "{}{}{}",
            if sibling & 1 != 0 { "before\n\n" } else { "" },
            body,
            if sibling & 2 != 0 { "\n\nafter" } else { "" }
        );
        let (actual, losses, baseline, path) = with_empty_caption(&source, kind);
        assert_eq!(actual, baseline, "variant {variant}: {source:?}");
        assert_eq!(
            losses,
            [format!("structure-unspellable {path}/caption")],
            "variant {variant}: {source:?}"
        );
    }
}
