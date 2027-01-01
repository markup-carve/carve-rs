use crate::cli_stdin::WriteStdin;
use serde_json::{Value, json};
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &str) -> (i32, String, String) {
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
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn supplied_tree_refuses_an_unregistered_required_extension_for_both_commands() {
    let (_, ast, _) = run(
        &[
            "ast",
            "--no-positions",
            "--extensions",
            r#"["carve.wiki"]"#,
            "-",
        ],
        "See :wiki[Main]\n",
    );
    let mut tree: Value = serde_json::from_str(&ast).unwrap();
    tree["extensions"][0]["required"] = json!(true);
    let supplied = tree.to_string();
    // C2-W-167: a reader of the source declares the extension as not required, so `fmt` reports the list.
    for (command, accepted) in [("fmt", 1), ("render", 0)] {
        let (status, stdout, stderr) = run(&[command, "--from-ast", "-"], &supplied);
        assert_eq!((status, stdout.as_str()), (2, ""));
        assert!(
            stderr.contains("carve[ast-json-invalid]: /extensions/0:"),
            "{stderr}"
        );

        let (status, _, stderr) = run(
            &[
                command,
                "--from-ast",
                "--extensions",
                r#"["carve.wiki"]"#,
                "-",
            ],
            &supplied,
        );
        assert_eq!(status, accepted, "{command}: {stderr}");
        assert_eq!(
            stderr.contains("field-unspellable at /extensions"),
            accepted == 1,
            "{stderr}"
        );
    }
}

/// C2-X-038
#[test]
fn a_supplied_tree_is_checked_against_the_extensions_of_the_command() {
    let tree = json!({"type": "document", "astVersion": "3.0",
        "extensions": [{"name": "carve.details", "version": "1", "required": false, "slots": ["title", "body"]}],
        "children": [{"type": "block_extension", "name": "carve.details", "version": "1", "children": [],
            "fallback": [{"type": "paragraph", "children": [{"type": "text", "value": "x"}]}]}]})
    .to_string();
    // Without a registration both read the tree; `fmt` then has no source form for the node.
    for (command, unknown) in [("fmt", 1), ("render", 0)] {
        let (status, _, stderr) = run(&[command, "--from-ast", "-"], &tree);
        assert_eq!(status, unknown, "{command}: {stderr}");
        let known = [
            command,
            "--from-ast",
            "--extensions",
            r#"["carve.details"]"#,
            "-",
        ];
        let (status, stdout, stderr) = run(&known, &tree);
        assert_eq!((status, stdout.as_str()), (2, ""), "{command}: {stderr}");
        assert!(stderr.contains("/children/0"), "{command}: {stderr}");
    }
}

#[test]
fn either_spoiler_name_claims_both_forms_and_inline_has_no_slot() {
    let source = "A :spoiler[secret] word.\n\n::: spoiler \"Hint\"\nHidden body.\n:::\n";
    for name in ["carve.spoiler", "carve.spoilerBlock"] {
        let list = format!("[\"{name}\"]");
        let (status, html, stderr) = run(&["render", "--extensions", &list, "-"], source);
        assert_eq!(status, 0, "{name}: {stderr}");
        assert!(
            html.contains("<span class=\"spoiler\">secret</span>"),
            "{html}"
        );
        assert!(html.contains("<details class=\"spoiler\">"), "{html}");

        let (status, ast, stderr) = run(
            &["ast", "--no-positions", "--extensions", &list, "-"],
            source,
        );
        assert_eq!(status, 0, "{name}: {stderr}");
        let tree: Value = serde_json::from_str(&ast).unwrap();
        let declarations = tree["extensions"].as_array().unwrap();
        assert!(
            declarations
                .iter()
                .any(|d| d["name"] == "carve.spoiler" && d["slots"] == json!([]))
        );
        assert!(
            declarations
                .iter()
                .any(|d| d["name"] == "carve.spoilerBlock")
        );
        let inline = &tree["children"][0]["children"][1];
        assert_eq!(inline["name"], "carve.spoiler");
        assert!(inline.get("slots").is_none(), "{inline}");
    }
}

#[test]
fn heading_slug_ignores_inline_extension_fallback() {
    let (status, ast, stderr) = run(
        &[
            "ast",
            "--no-positions",
            "--extensions",
            r#"["carve.spoiler"]"#,
            "-",
        ],
        "# :spoiler[secret]\n",
    );
    assert_eq!(status, 0, "{stderr}");
    let tree: Value = serde_json::from_str(&ast).unwrap();
    assert_eq!(
        tree["children"],
        json!([{
            "type": "heading", "level": 1, "generatedId": "secret", "children": [{
                "type": "inline_extension", "name": "carve.spoiler", "version": "1",
                "source": {"form": "inline", "name": "spoiler", "body": "secret"},
                "children": [{"type": "text", "value": "secret"}],
                "fallback": [{"type": "text", "value": "secret"}]
            }]
        }])
    );
}

#[test]
fn claimed_heading_re_resolves_references() {
    let (_, ast, stderr) = run(
        &[
            "ast",
            "--no-positions",
            "--extensions",
            r#"["carve.spoiler"]"#,
            "-",
        ],
        "# :spoiler[secret]\n\n[secret][] and </#secret>\n",
    );
    assert!(stderr.is_empty(), "{stderr}");
    let tree: Value = serde_json::from_str(&ast).unwrap();
    assert_eq!(tree["children"][0]["generatedId"], "secret");
    // C2-H-143: the claimed spoiler gives the text of its children, so the
    // heading keeps the id and the implicit reference of the core span.
    assert_eq!(tree["children"][1]["children"][0]["href"], "#secret");
    assert_eq!(tree["children"][1]["children"][2]["href"], "#secret");
}
