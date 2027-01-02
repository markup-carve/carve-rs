//! The blocks of an expanded include do not count for the colon run of a div around it: not in the recorded
//! `source.body` (C2-N-081, C2-X-037) and not in the written source (C2-W-039, C2-N-080).
use carve::api::{IncludeAnswer, json};
use carve::include::{Cause, Includes, Request};
use serde_json::{Value, json};
use std::process::Command;
use std::sync::Arc;

const DIV_FILE: &str = "::: a\nx\n:::\n";

fn answer(request: &Value, file: &str) -> Value {
    let file = file.to_string();
    let includes = Includes::new(Arc::new(move |request: &Request<'_>| match request.path {
        "c.crv" => Ok(IncludeAnswer::new(file.clone(), "c.crv".to_string())),
        "outer.crv" => Ok(IncludeAnswer::new(
            "::: o\n{{ c.crv }}\n:::\n".to_string(),
            "outer.crv".to_string(),
        )),
        _ => Err(Cause::NotFound),
    }));
    let reply = json::call_with_includes(&request.to_string(), includes);
    let reply: Value = serde_json::from_str(&reply).expect("an answer");
    assert!(reply.get("error").is_none(), "{request}\n{reply}");
    reply["ok"].clone()
}

fn parsed(source: &str, file: &str, extensions: &[&str]) -> Value {
    let request = json!({"call": "parse", "source": source, "options": {"extensions": extensions}});
    answer(&request, file)["tree"].clone()
}

/// The source of `tree`, which the writer gives without a loss.
fn written(tree: &Value, extensions: &[&str]) -> String {
    let request = json!({
        "call": "writeWithDiagnostics",
        "tree": tree,
        "options": {"extensions": extensions},
    });
    let reply = answer(&request, "");
    assert_eq!(reply["diagnostics"], json!([]), "{reply}");
    reply["output"].as_str().expect("source").to_string()
}

fn assert_stable(source: &str, file: &str, extensions: &[&str]) {
    let tree = parsed(source, file, extensions);
    assert_eq!(written(&tree, extensions), source, "with the extensions");
    assert_eq!(written(&tree, &[]), source, "without them");
}

#[test]
fn a_tabs_block_records_the_body_the_author_wrote() {
    let source = ":::: tabs\n::: tab \"A\"\n{{ c.crv }}\n:::\n::::\n";
    let tree = parsed(source, DIV_FILE, &["carve.tabs"]);
    let include = tree.to_string().contains("\"file\":\"c.crv\"");
    assert!(include, "the include is expanded: {tree}");
    assert_eq!(
        tree["children"][0]["source"]["body"],
        "::: tab \"A\"\n{{ c.crv }}\n:::\n"
    );
    assert_stable(source, DIV_FILE, &["carve.tabs"]);
}

#[test]
fn a_div_around_an_include_keeps_its_run() {
    for source in [
        "::: a\n{{ c.crv }}\n:::\n",
        ":::: a\n::: b\n{{ c.crv }}\n:::\n::::\n",
        "::: a\n- x\n\n  {{ c.crv }}\n:::\n",
        "::: a\n> {{ c.crv }}\n:::\n",
        "::: note\n{{ c.crv }}\n:::\n",
        "::: a\n{{ outer.crv }}\n:::\n",
    ] {
        for file in [DIV_FILE, "::::: a\n:::: b\n::: c\nx\n:::\n::::\n:::::\n"] {
            assert_stable(source, file, &[]);
        }
    }
}

#[test]
fn a_claimed_block_in_the_file_does_not_count() {
    let file = ":::: tabs\n::: tab \"B\"\nx\n:::\n::::\n";
    assert_stable("::: a\n{{ c.crv }}\n:::\n", file, &["carve.tabs"]);
}

#[test]
fn a_div_beside_the_include_still_counts() {
    let source = ":::: a\n{{ c.crv }}\n\n::: b\ny\n:::\n::::\n";
    assert_stable(source, DIV_FILE, &[]);
}

/// C2-T-047: flatten writes the blocks in place of the directive, so they count there.
#[test]
fn flatten_counts_the_divs_it_writes() {
    let dir = std::env::temp_dir().join(format!("carve-rs-run-9041-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a directory");
    for (name, text) in [("a.crv", "::: a\n{{ c.crv }}\n:::\n"), ("c.crv", DIV_FILE)] {
        std::fs::write(dir.join(name), text).expect("a file");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["flatten", "a.crv"])
        .current_dir(&dir)
        .output()
        .expect("carve runs");
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        ":::: a\n::: a\nx\n:::\n::::\n"
    );
}
