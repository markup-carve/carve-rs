//! carve#7871 (option 1): C2-T-018 refuses an empty `--include-root`, or one
//! that names no directory, before any document is read.
use crate::cli_stdin::WriteStdin;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(dir: &Path, args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(dir)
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

fn dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("carve-7871-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.crv"), "a\n").unwrap();
    dir
}

#[test]
fn an_empty_or_file_root_is_usage_without_an_include() {
    let dir = dir("refused");
    let cases: &[(&[&str], &str, &str)] = &[
        (
            &["ast", "--include-root=", "a.crv"],
            "",
            "the include root is empty",
        ),
        (
            &["ast", "--include-root", "a.crv", "a.crv"],
            "",
            "the include root is not a directory: a.crv",
        ),
        (
            &["lint", "--include-root", "a.crv"],
            "b\n",
            "the include root is not a directory: a.crv",
        ),
        (
            &["flatten", "--include-root", "a.crv", "a.crv"],
            "",
            "the include root is not a directory: a.crv",
        ),
        (
            &["diagnostics", "--include-root", "", "a.crv"],
            "",
            "the include root is empty",
        ),
        (
            &["render", "--no-includes", "--include-root=", "a.crv"],
            "",
            "the include root is empty",
        ),
        (
            &["render", "--include-root=", "missing.crv"],
            "",
            "the include root is empty",
        ),
    ];
    for (args, input, message) in cases {
        let (status, stdout, stderr) = run(&dir, args, input);
        assert_eq!(status, 2, "{args:?}");
        assert_eq!(stdout, "", "{args:?}");
        assert_eq!(stderr, format!("carve[usage]: {message}\n"), "{args:?}");
    }
}

#[test]
fn a_missing_root_is_usage_and_a_directory_is_accepted() {
    let dir = dir("missing");
    let (status, _, stderr) = run(&dir, &["render", "--include-root", "nodir", "a.crv"], "");
    assert_eq!(status, 2);
    assert!(
        stderr.starts_with("carve[usage]: the include root cannot be read: "),
        "{stderr}"
    );
    assert_eq!(
        run(&dir, &["render", "--include-root", ".", "a.crv"], ""),
        (0, "<p>a</p>\n".to_string(), String::new())
    );
}
