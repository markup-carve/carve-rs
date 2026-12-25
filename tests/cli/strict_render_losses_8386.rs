//! C2-H-130 applies to the losses retained for both CLI reports.
use std::io::Write;
use std::process::{Command, Stdio};

#[test]
fn strict_render_loss_is_an_error_in_both_reports() -> std::io::Result<()> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["render", "--strict-losses", "--report-losses", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(b"`c`{=latex}")?;
    let result = child.wait_with_output()?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("error raw-format-dropped"), "{stderr}");
    assert!(result.stdout.is_empty());
    let report = stderr.lines().last().expect("JSON report");
    assert!(report.contains(r#""severity":"error""#), "{report}");
    Ok(())
}
