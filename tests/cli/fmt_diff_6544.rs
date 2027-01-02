//! carve-rs#6544: the patch of `fmt --diff` holds every changed line and applies.
use crate::cli_stdin::WriteStdin;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn run(program: &str, args: &[&str], input: &str) -> (Option<i32>, String) {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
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
        output.status.code(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

fn carve(args: &[&str], input: &str) -> (Option<i32>, String) {
    run(env!("CARGO_BIN_EXE_carve"), args, input)
}

fn hunk(input: &str) -> String {
    let (status, diff) = carve(&["fmt", "--diff", "-"], input);
    assert_eq!(status, Some(1), "{input:?}");
    diff.split_once("\n@@").unwrap().1.to_string()
}

#[test]
fn removed_blank_lines_at_the_end_are_in_the_hunk() {
    assert_eq!(
        hunk("= Notes\n\nText.\n\n\n"),
        " -1,5 +1,3 @@\n-= Notes\n-\n-Text.\n-\n-\n+= Notes\n+\n+Text.\n"
    );
}

#[test]
fn a_missing_last_line_ending_has_its_marker() {
    assert_eq!(
        hunk("=  Café"),
        " -1,1 +1,1 @@\n-=  Café\n\\ No newline at end of file\n+= Café\n"
    );
}

#[test]
fn an_empty_side_starts_at_line_zero() {
    assert_eq!(hunk(""), " -0,0 +1,1 @@\n+\n");
}

#[test]
fn git_applies_each_patch_and_gets_the_formatted_file() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join(format!("diff-6544-{}", std::process::id()));
    for (index, input) in [
        "",
        "\n\n",
        "=  Café",
        "=  Café\n",
        "= Notes\n\nText.\n\n\n",
        "-  a\r\n-  b\r\n",
        "-  a\r\n-  b",
        "```\na\n\n\n```\n\n\n\n",
        "\\  a\n-  b\n \n",
    ]
    .into_iter()
    .enumerate()
    {
        let dir = root.join(index.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.crv");
        std::fs::write(&file, input).unwrap();
        let at = ["-C", dir.to_str().unwrap()];
        run("git", &[&at[..], &["init", "-q"]].concat(), "");
        let formatted = carve(&["fmt", "-"], input).1;
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(["fmt", "--diff", "a.crv"])
            .current_dir(&dir)
            .output()
            .unwrap();
        let diff = String::from_utf8(output.stdout).unwrap();
        if input == formatted {
            assert_eq!(diff, "", "{input:?}");
            continue;
        }
        let applied = run("git", &[&at[..], &["apply", "-"]].concat(), &diff).0;
        assert_eq!(applied, Some(0), "{input:?}\n{diff}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), formatted);
    }
}
