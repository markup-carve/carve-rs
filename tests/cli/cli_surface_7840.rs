//! The command line surface of carve#7840: the version line (C2-T-081), the
//! short forms (C2-T-008) and the engine flags of `data/cli.json` (C2-T-003).
use crate::cli_stdin::WriteStdin;
use serde_json::Value;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &str) -> (i32, String, String) {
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
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn catalog() -> Value {
    serde_json::from_str(include_str!("../../spec-data/cli.json")).unwrap()
}

fn names(rows: &Value, command: &str) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .filter(|row| {
            row["commands"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c == command)
        })
        .map(|row| row["name"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn version_line_names_the_engine() {
    let want = format!("carve-rs {}\n", env!("CARGO_PKG_VERSION"));
    for args in [
        &["--version"][..],
        &["-V"],
        &["fmt", "-V"],
        &["merge", "--version"],
    ] {
        let (status, stdout, stderr) = run(args, "");
        assert_eq!(
            (status, stdout.as_str(), stderr.as_str()),
            (0, want.as_str(), ""),
            "{args:?}"
        );
    }
}

#[test]
fn short_help_and_version_work_on_every_catalog_command() {
    let catalog = catalog();
    for command in catalog["commands"].as_array().unwrap() {
        if command["specified"] != true {
            continue;
        }
        let name = command["name"].as_str().unwrap();
        let (status, stdout, _) = run(&[name, "-h"], "");
        assert_eq!(status, 0, "{name} -h");
        assert!(
            stdout.starts_with(&format!("Usage: carve {name}")),
            "{name} -h: {stdout}"
        );
        let (status, stdout, _) = run(&[name, "-V"], "");
        assert_eq!(status, 0, "{name} -V");
        assert!(stdout.starts_with("carve-rs "), "{name} -V: {stdout}");
    }
}

#[test]
fn help_lists_the_catalog_and_engine_flags_of_each_command() {
    let catalog = catalog();
    let engine_rows: Vec<Value> = catalog["engine_flags"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| {
            row["engines"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e == "carve-rs")
        })
        .cloned()
        .collect();
    let engine_rows = Value::Array(engine_rows);
    for command in ["render", "import", "lint", "fmt", "ast"] {
        let mut want = names(&catalog["flags"], command);
        want.extend(names(&engine_rows, command));
        want.sort_by_key(|name| (matches!(name.as_str(), "help" | "version"), name.clone()));
        let (status, stdout, _) = run(&[command, "--help"], "");
        assert_eq!(status, 0);
        let listed: Vec<String> = stdout
            .lines()
            .filter(|line| line.starts_with("      --") || line.starts_with("  -"))
            .map(|line| {
                let (_, flag) = line.split_once("--").unwrap();
                flag.split(' ').next().unwrap().to_string()
            })
            .collect();
        assert_eq!(listed, want, "{command}");
    }
}

#[test]
fn engine_flags_of_other_engines_are_usage_errors() {
    let catalog = catalog();
    for row in catalog["engine_flags"].as_array().unwrap() {
        if row["engines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e == "carve-rs")
        {
            continue;
        }
        let name = row["name"].as_str().unwrap();
        let command = row["commands"][0].as_str().unwrap();
        let mut args = vec![command, "--from", "html"];
        if command != "import" {
            args.truncate(1);
        }
        let flag = format!("--{name}");
        args.push(&flag);
        let (status, _, stderr) = run(&args, "a\n");
        assert_eq!(status, 2, "{args:?}");
        assert!(stderr.starts_with("carve[usage]: "), "{args:?}: {stderr}");
        if let Some(short) = row["short"].as_str() {
            let (status, _, stderr) = run(&[command, short], "a\n");
            assert_eq!(status, 2, "{short}");
            assert!(stderr.starts_with("carve[usage]: "), "{short}: {stderr}");
        }
    }
}

#[test]
fn rust_engine_flags_keep_working() {
    let (status, stdout, _) = run(&["render", "--quote-locale=de"], "\"a\"\n");
    assert_eq!(status, 0);
    assert_eq!(stdout, "<p>„a“</p>\n");
    let (status, _, _) = run(&["render", "--to", "ansi", "--no-color"], "a\n");
    assert_eq!(status, 0);
    let (status, stdout, _) = run(&["import", "--from", "markdown", "--math"], "$x$\n");
    assert_eq!(status, 0, "{stdout}");
}

#[test]
fn fix_refuses_its_own_switch() {
    for flag in ["--fix", "--no-fix"] {
        let (status, stdout, stderr) = run(&["fix", flag], "a\n");
        assert_eq!((status, stdout.as_str()), (2, ""), "{flag}");
        assert!(stderr.starts_with("carve[usage]: "), "{flag}: {stderr}");
    }
}

#[test]
fn short_forms_come_from_the_catalog() {
    let (status, _, stderr) = run(&["fmt", "-o"], "a\n");
    assert_eq!(status, 2);
    assert!(stderr.contains("--output"), "{stderr}");
    let (status, _, stderr) = run(&["ast", "-w"], "a\n");
    assert_eq!(status, 2);
    assert!(stderr.starts_with("carve[usage]: "), "{stderr}");
}

#[test]
fn help_and_version_have_no_negative_form() {
    for command in ["render", "fmt", "migrate-ast"] {
        for flag in ["--no-help", "--no-version"] {
            let (status, stdout, stderr) = run(&[command, flag], "a\n");
            assert_eq!((status, stdout.as_str()), (2, ""), "{command} {flag}");
            assert!(
                stderr.starts_with("carve[usage]: "),
                "{command} {flag}: {stderr}"
            );
        }
    }
}
