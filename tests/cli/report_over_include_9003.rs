//! C2-T-015: a report never replaces a file that an include of the run read.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "carve-report-9003-{name}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for (file, text) in [
        (
            "main.crv",
            "a\n\n{{ child.crv }}\n\n{{ sub/code.txt @code }}\n",
        ),
        ("child.crv", "b\n\n{{ sub/leaf.crv }}\n"),
        ("sub/leaf.crv", "c\n"),
        ("sub/code.txt", "code\n"),
        ("sub/top.crv", "{{ ../child.crv }}\n"),
        ("gone.crv", "{{ new.json }}\n"),
        ("loss.crv", "{{ child.crv }}\n\n[x](javascript:y)\n"),
    ] {
        std::fs::write(dir.join(file), text).unwrap();
    }
    dir
}

fn run(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

/// Every file of the folder with its bytes.
fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in [dir.to_path_buf(), dir.join("sub")]
        .iter()
        .flat_map(|dir| std::fs::read_dir(dir).unwrap())
    {
        let path = entry.unwrap().path();
        if path.is_file() {
            found.push((path.clone(), std::fs::read(path).unwrap()));
        }
    }
    found.sort();
    found
}

fn refused(dir: &Path, args: &[&str]) {
    let before = files(dir);
    let output = run(dir, args);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {stderr}");
    assert!(
        stderr.starts_with("carve[usage]: a report cannot replace an included file: "),
        "{args:?}: {stderr}"
    );
    assert_eq!(stderr.lines().count(), 1, "{args:?}: {stderr}");
    assert!(output.stdout.is_empty(), "{args:?}");
    assert_eq!(files(dir), before, "{args:?}");
}

#[test]
fn every_command_with_a_report_refuses_it() {
    let dir = folder("commands");
    for args in [
        &["render", "--report-includes", "child.crv", "main.crv"][..],
        &["render", "--report-losses", "sub/leaf.crv", "main.crv"],
        &[
            "render",
            "--report-losses",
            "./sub/../sub/code.txt",
            "main.crv",
        ],
        &[
            "render",
            "--to",
            "markdown",
            "--report-losses",
            "child.crv",
            "main.crv",
        ],
        &[
            "render",
            "--strict",
            "--strict-losses",
            "--report-losses",
            "child.crv",
            "loss.crv",
        ],
        &[
            "render",
            "--output",
            "out.html",
            "--report-losses",
            "child.crv",
            "main.crv",
        ],
        &[
            "render",
            "--report-losses",
            "ok.json",
            "--report-includes",
            "child.crv",
            "main.crv",
        ],
        &[
            "render",
            "--include-root",
            ".",
            "--report-losses",
            "child.crv",
            "sub/top.crv",
        ],
        &["ast", "--report-includes", "child.crv", "main.crv"],
        &[
            "ast",
            "--view",
            "render",
            "--report-includes",
            "child.crv",
            "main.crv",
        ],
        &["diagnostics", "--report-includes", "child.crv", "main.crv"],
        &[
            "diagnostics",
            "--json",
            "--report-includes",
            "child.crv",
            "main.crv",
        ],
    ] {
        refused(&dir, args);
    }
}

#[cfg(unix)]
#[test]
fn a_link_to_an_included_file_is_that_file() {
    let dir = folder("links");
    std::os::unix::fs::symlink("child.crv", dir.join("soft.json")).unwrap();
    std::fs::hard_link(dir.join("child.crv"), dir.join("hard.json")).unwrap();
    for report in ["soft.json", "hard.json"] {
        refused(&dir, &["render", "--report-losses", report, "main.crv"]);
    }
}

#[test]
fn a_file_that_no_include_read_takes_the_report() {
    let dir = folder("unread");
    for (report, args) in [
        (
            "new.json",
            &["render", "--report-includes", "new.json", "gone.crv"][..],
        ),
        (
            "child.crv",
            &[
                "render",
                "--no-includes",
                "--report-losses",
                "child.crv",
                "main.crv",
            ],
        ),
        (
            "sub/leaf.crv",
            &["render", "--report-losses", "sub/leaf.crv", "gone.crv"],
        ),
    ] {
        let output = run(&dir, args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = std::fs::read_to_string(dir.join(report)).unwrap();
        assert!(text.starts_with(['{', '[']), "{args:?}: {text}");
    }
}
