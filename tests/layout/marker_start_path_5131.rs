use crate::cli_stdin::WriteStdin;
use carve::reader::{TreeError, read_tree_value};
use serde_json::{Value, json};
use std::process::{Command, Stdio};

fn tree(start: &Value) -> Value {
    json!({
        "type": "document", "astVersion": "3.0", "children": [{
            "type": "list", "marker": {
                "kind": "ordered", "style": "1", "delimiter": ".", "start": start
            },
            "spacing": "tight", "children": [{
                "type": "list_item", "children": [{
                    "type": "paragraph", "children": [{"type": "text", "value": "a"}]
                }]
            }]
        }]
    })
}

#[test]
fn ordered_marker_errors_name_the_start_field() {
    for start in [json!(1), json!(-1), json!(1_000_000_000), json!("1")] {
        assert!(matches!(
            read_tree_value(tree(&start)),
            Err(TreeError::Schema { path, .. }) if path == "/children/0/marker/start"
        ));
    }
    for start in [json!(0), json!(2), json!(7)] {
        assert!(read_tree_value(tree(&start)).is_ok());
    }
}

#[test]
fn call_reports_the_start_pointer_and_status() {
    let request = json!({"call": "validateTree", "tree": tree(&json!(1))}).to_string();
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .arg("call")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(request.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(response["error"]["category"], "ast-json-invalid");
    assert_eq!(response["error"]["name"], "CarveTreeError");
    assert_eq!(response["error"]["path"], "/children/0/marker/start");
    assert_eq!(response["error"]["status"], 2);
}
