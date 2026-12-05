//! C2-H-223, C2-T-010: the CLI exposes the HTML-only id prefix.

use std::io::Write;
use std::process::{Command, Stdio};

fn run(args: &[&str], source: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(source.as_bytes());
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn html_accepts_safe_prefix_and_other_exports_refuse_it() {
    let source = "= H\n\n[x](#H)\n";
    let (status, html, err) = run(&["render", "--id-prefix", "u-", "-"], source);
    assert_eq!(status, 0, "{err}");
    assert!(html.contains("id=\"u-H\""), "{html}");
    assert!(html.contains("href=\"#u-H\""), "{html}");
    for args in [
        &["render", "--id-prefix", "bad%", "-"][..],
        &["render", "--to", "markdown", "--id-prefix", "u-", "-"][..],
    ] {
        let (status, html, err) = run(args, source);
        assert_eq!((status, html.as_str()), (2, ""));
        assert!(err.starts_with("carve[usage]:"), "{err}");
    }
}
