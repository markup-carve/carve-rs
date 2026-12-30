//! carve#8881: the separator row of a pasted Markdown table holds back no fix of the `+` bullet around it.
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

/// The fixed source and the `line:code` of each finding left in it.
fn fix(input: &str) -> (String, Vec<String>) {
    let rules = r#"{"djot-plus-bullet":"on"}"#;
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fix", "--rules", rules, "-"])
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
    let left = String::from_utf8(output.stderr).unwrap();
    let left = left
        .lines()
        .filter_map(|line| {
            let (place, finding) = line.split_once(": warning ")?;
            let line = place.rsplit(':').nth(1)?;
            Some(format!("{line}:{}", finding.split(' ').next()?))
        })
        .collect();
    (String::from_utf8(output.stdout).unwrap(), left)
}

#[test]
fn a_fix_above_a_pasted_table_is_applied() {
    for (source, expected, line) in [
        (
            "+ | a |\n  |---|\n  | b |\n",
            "- | a |\n  |---|\n  | b |\n",
            2,
        ),
        ("+ + | a |\n    |---|\n", "- - | a |\n    |---|\n", 2),
        (
            "> + | a |\n>   |---|\n>   | b |\n",
            "> - | a |\n>   |---|\n>   | b |\n",
            2,
        ),
        ("+ | **a** |\n  |---|\n", "- | *a* |\n  |---|\n", 2),
        ("**b**\n\n| a |\n|---|\n", "*b*\n\n| a |\n|---|\n", 4),
    ] {
        let left = vec![format!("{line}:markdown-table-separator-row")];
        assert_eq!(fix(source), (expected.to_string(), left), "{source:?}");
    }
}

#[test]
fn a_bullet_that_adds_another_finding_is_still_held_back() {
    let source = "+ | a | c |\n  | b |\n";
    assert_eq!(
        fix(source),
        (source.to_string(), vec!["1:djot-plus-bullet".to_string()])
    );
}
