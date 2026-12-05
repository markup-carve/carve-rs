//! C2-T-054: the CLI exposes the transient view and keeps use provenance.

use crate::cli_stdin::WriteStdin;
use serde_json::Value;
use std::process::{Command, Stdio};

fn ast(flags: &[&str]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(flags)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"{$v}: X\n\n{{ $v }}\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn no_positions_retains_origin_use_position() {
    let (status, out, err) = ast(&["ast", "--view", "render", "--no-positions"]);
    assert_eq!(status, 0, "{err}");
    let view: Value = serde_json::from_str(&out).unwrap();
    assert!(view["children"][0].get("pos").is_none());
    assert!(view["children"][1].get("pos").is_none());
    assert_eq!(view["children"][1]["origin"]["use"]["startLine"], 3);
}

#[test]
fn render_view_envelope_is_refused() {
    let (status, _, err) = ast(&["ast", "--view", "render", "--envelope"]);
    assert_eq!(status, 2);
    assert!(err.contains("--envelope needs --view parsed"), "{err}");
}
