//! The JSON of a valid tree nests past the default depth limit of `serde_json`.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &str) -> String {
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
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(output.status.success(), "{args:?}: {stderr}");
    String::from_utf8(output.stdout).unwrap()
}

fn quotes(depth: usize) -> String {
    format!("{}x\n", "> ".repeat(depth))
}

#[test]
fn an_envelope_without_positions_holds_a_deep_tree() {
    let source = quotes(99);
    let tree = run(&["ast", "--no-positions"], &source);
    assert_eq!(tree.matches("block_quote").count(), 99);
    assert_eq!(
        run(&["ast", "--envelope", "--no-positions"], &source),
        format!(
            "{{\"astVersion\":\"3.0\",\"document\":{}}}\n",
            tree.trim_end()
        )
    );
}

#[test]
fn flatten_writes_a_deep_tree() {
    let source = quotes(99);
    assert_eq!(run(&["flatten"], &source), source);
}

#[test]
fn a_merge_result_in_json_holds_a_deep_tree() {
    let file = std::env::temp_dir().join(format!("carve-deep-merge-{}.crv", std::process::id()));
    std::fs::write(&file, quotes(99)).unwrap();
    let file = file.to_str().unwrap();
    let merged = run(&["merge", "--json", file, file, file], "");
    assert_eq!(merged.matches("block_quote").count(), 99);
}
