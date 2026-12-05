//! carve#7059: `carve import` keeps GFM construct assessments off its output,
//! as carve-js `import/test/import.test.ts` does.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &str) -> (i32, String, String) {
    let binary = std::env::var("CARVE_CLI_TEST_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_carve").to_string());
    let mut child = Command::new(binary)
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
fn import_leaves_construct_assessments_out() {
    assert_eq!(
        run(&["import", "--from", "gfm", "-"], "# H *e*\n\n[l](/u)\n"),
        (0, "= H /e/\n\n[l](/u)\n".into(), String::new())
    );
}
