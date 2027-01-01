//! carve#8930: `--strict-losses` passes a table without a header row where the span loss is allowed (port of
//! carve-js#7083).
use std::io::{self, Write};
use std::process::{Command, Output, Stdio};

fn render(source: &str) -> io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["render", "--to", "markdown", "--strict-losses"])
        .args(["--allow-loss", "table-span-flattened", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(source.as_bytes())?;
    child.wait_with_output()
}

#[test]
fn an_allowed_span_loss_passes_without_a_header_row() -> io::Result<()> {
    let result = render("| a |\n| ^ |\n")?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(0), "{stderr}");
    assert_eq!(stderr, "");
    assert_eq!(
        String::from_utf8_lossy(&result.stdout),
        "|  |\n| --- |\n| a |\n|  |\n"
    );
    Ok(())
}

#[test]
fn a_demoted_header_row_fails() -> io::Result<()> {
    let result = render("| a |\n|= b |\n")?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("2:1: error table-header-row-demoted "),
        "{stderr}"
    );
    Ok(())
}
