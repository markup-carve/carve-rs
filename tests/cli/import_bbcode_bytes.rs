//! C2-T-078: malformed `BBCode` bytes are refused, not replaced.
use std::process::Command;

#[test]
fn malformed_bbcode_bytes_are_refused() {
    let file = std::env::temp_dir().join(format!("carve-bbcode-bytes-{}.txt", std::process::id()));
    std::fs::write(&file, b"A\xffB").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "bbcode"])
        .arg(&file)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(output.stdout, b"");
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.starts_with("carve[import-input-invalid]: "),
        "{stderr}"
    );
}
