//! C2-T-010: `lint` and `fix` refuse a `--rules` or `--platforms` value of the wrong type (carve-rs#5334).
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(args: &[&str]) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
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
        .write_all_or_broken_pipe(b"x <b> y\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn assert_refused(flag: &str, value: &str, message: &str) {
    for command in [
        &["lint"][..],
        &["lint", "--json"],
        &["lint", "--fix"],
        &["fix"],
    ] {
        let args = [command, &[flag, value]].concat();
        let expected = format!("carve[usage]: {message}\n");
        assert_eq!(run(&args), (2, String::new(), expected), "{args:?}");
    }
}

#[test]
fn rules_refuse_a_state_that_is_no_string() {
    for state in ["false", "true", "null", "1", "[\"off\"]", "{}"] {
        assert_refused(
            "--rules",
            &format!("{{\"bare-html-tag\":{state}}}"),
            "option rules: invalid rule bare-html-tag",
        );
    }
    for rules in [r#"{"nope":[]}"#, r#"{"bare-html-tag":"off","nope":1}"#] {
        assert_refused("--rules", rules, "option rules: invalid rule nope");
    }
}

#[test]
fn rules_refuse_a_value_that_is_no_map() {
    for rules in ["[]", "[1]", "null", "false", "0", "\"off\""] {
        assert_refused("--rules", rules, "option rules: not a map");
    }
}

#[test]
fn platforms_refuse_a_value_that_is_no_list_of_names() {
    for platforms in [
        "[1]",
        "[null]",
        "[\"github\",1]",
        "{}",
        "{\"0\":\"github\"}",
        "null",
        "false",
        "1",
        "\"github\"",
    ] {
        assert_refused(
            "--platforms",
            platforms,
            "option platforms: not a list of supported platform names",
        );
    }
}

#[test]
fn valid_values_still_apply() {
    let off = run(&["lint", "--rules", r#"{"bare-html-tag":"off"}"#]);
    assert_eq!(off, (0, String::new(), String::new()));
    for args in [
        ["--rules", "{}"],
        ["--platforms", "[]"],
        ["--platforms", "[\"github\"]"],
    ] {
        let (status, stdout, stderr) = run(&["lint", args[0], args[1]]);
        assert_eq!((status, stderr.as_str()), (1, ""), "{args:?}");
        assert!(stdout.contains("bare-html-tag"), "{args:?}: {stdout}");
    }
}
