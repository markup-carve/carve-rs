use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(source: &str, flags: &[&str]) -> (i32, String, String) {
    let binary =
        std::env::var_os("CARVE_TEST_BIN").unwrap_or_else(|| env!("CARGO_BIN_EXE_carve").into());
    let mut child = Command::new(binary)
        .arg("lint")
        .arg("--llms")
        .args(flags)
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
    (
        output.status.code().unwrap_or(-1),
        String::from_utf8(output.stdout).expect("UTF-8 stdout"),
        String::from_utf8(output.stderr).expect("UTF-8 stderr"),
    )
}

#[test]
fn compact_lint_summary_matches_c2_t_062_examples() {
    assert_eq!(
        run("Plain text.\n", &[]),
        (0, "No lint findings.\n".into(), String::new())
    );
    assert_eq!(
        run("<b>raw</b>\n", &[]),
        (
            1,
            "1 lint finding across 1 rule.\nbare-html-tag (1) [C2-I-073, C2-I-124, C2-B-116]\n  Fix: use a raw HTML block if markup is intended.\n  At: 1:1\n".into(),
            String::new(),
        ),
    );
    let (status, stdout, stderr) = run(&"<b>raw</b>\n".repeat(10), &[]);
    assert_eq!(status, 1);
    assert!(stderr.is_empty());
    assert!(stdout.contains("At: 1:1, 2:1, 3:1, 4:1, 5:1, 6:1, 7:1, 8:1, +2 more"));
}

#[test]
fn compact_lint_summary_rejects_incompatible_modes() {
    for flag in ["--json", "--fix"] {
        let (status, stdout, stderr) = run("Plain text.\n", &[flag]);
        assert_eq!(status, 2, "{flag}");
        assert!(stdout.is_empty(), "{flag}: {stdout}");
        assert!(stderr.contains("carve[usage]"), "{flag}: {stderr}");
    }
}

#[test]
fn negative_switch_overrides_the_compact_lint_mode() {
    assert_eq!(
        run("Plain text.\n", &["--no-llms"]),
        (0, String::new(), String::new())
    );
    assert_eq!(
        run("Plain text.\n", &["--no-llms", "--llms"]),
        (0, "No lint findings.\n".into(), String::new())
    );
}
