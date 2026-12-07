use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

#[test]
fn fix_does_not_apply_an_included_files_range_to_the_entry() {
    let root = std::env::temp_dir().join(format!("carve-semantic-name-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("include root");
    std::fs::write(root.join("a.crv"), ":kbd[x]\n").expect("included source");
    let source = ":foo[x]\n\n{{ a.crv }}\n";
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fix", "--upgrade", "--include-root"])
        .arg(&root)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start carve");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all_or_broken_pipe(source.as_bytes())
        .expect("write source");
    let output = child.wait_with_output().expect("wait for carve");
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("a.crv:1:1: warning deprecated-semantic-name-form")
    );
    assert_eq!(
        String::from_utf8(output.stdout).expect("utf8 output"),
        source
    );
}
