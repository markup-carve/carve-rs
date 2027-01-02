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
fn a_symbolic_link_to_an_included_file_is_that_file() {
    let dir = folder("links");
    std::os::unix::fs::symlink("child.crv", dir.join("soft.json")).unwrap();
    refused(
        &dir,
        &["render", "--report-losses", "soft.json", "main.crv"],
    );
}

// The `windows` job of engine.yml runs this file, as Windows compares other facts of a file than Unix.
#[cfg(any(unix, windows))]
#[test]
fn a_hard_link_to_a_file_of_the_run_is_that_file() {
    let dir = folder("hard");
    std::fs::hard_link(dir.join("child.crv"), dir.join("hard.json")).unwrap();
    refused(
        &dir,
        &["render", "--report-losses", "hard.json", "main.crv"],
    );

    std::fs::hard_link(dir.join("main.crv"), dir.join("input.json")).unwrap();
    let before = files(&dir);
    let output = run(
        &dir,
        &["render", "--report-losses", "input.json", "main.crv"],
    );
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(files(&dir), before);

    // The same bytes in another file are not the same file.
    std::fs::copy(dir.join("child.crv"), dir.join("copy.json")).unwrap();
    let output = run(
        &dir,
        &["render", "--report-losses", "copy.json", "main.crv"],
    );
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        std::fs::read_to_string(dir.join("child.crv")).unwrap(),
        "b\n\n{{ sub/leaf.crv }}\n"
    );
}

/// C2-N-083: such a target is not read, so the report says `read: false` of it and can replace it.
#[test]
fn a_target_that_is_no_text_takes_the_report() {
    // The read stops four bytes behind the size limit, where this file ends too.
    let mut broken_end = vec![b'a'; 8_388_608];
    broken_end.extend(b"\xc3\xa9\xe2\x82");
    for (name, bytes) in [
        ("nul", &b"a\0b\n"[..]),
        ("latin", b"a\xffb\n"),
        ("end", &broken_end),
    ] {
        let dir = folder(name);
        std::fs::write(dir.join("data.bin"), bytes).unwrap();
        std::fs::write(dir.join("top.crv"), "{{ data.bin }}\n").unwrap();
        let output = run(
            &dir,
            &["render", "--report-includes", "data.bin", "top.crv"],
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{name}: {stderr}");
        let report = std::fs::read_to_string(dir.join("data.bin")).unwrap();
        assert!(report.contains(r#""read":false"#), "{name}: {report}");
    }
}

/// C2-N-065: the read stops behind the limit, inside a character or not.
#[test]
fn a_text_over_the_size_limit_keeps_its_file() {
    const LIMIT: usize = 8_388_608;
    let dir = folder("size");
    std::fs::write(dir.join("top.crv"), "{{ big.crv }}\n").unwrap();
    for (before, tail) in [
        (LIMIT - 1, "éé"),
        (LIMIT, "é"),
        (LIMIT + 1, "€€"),
        (LIMIT + 2, "€€"),
        (LIMIT + 1, "😀😀"),
        (LIMIT + 3, "😀"),
        (LIMIT, "ab"),
    ] {
        let text = format!("{}{tail}\n", "a".repeat(before));
        std::fs::write(dir.join("big.crv"), text).unwrap();
        refused(&dir, &["render", "--report-includes", "big.crv", "top.crv"]);
        let output = run(&dir, &["render", "--report-includes", "-", "top.crv"]);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains(r#""read":true"#),
            "{before} {tail}: {stderr}"
        );
    }
}

// Other systems refuse such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_lookup_for_a_diagnostic_reads_no_include() {
    use std::os::unix::ffi::OsStrExt;
    let dir = folder("lookup");
    let name = std::ffi::OsStr::from_bytes(b"n\xff.crv");
    std::fs::write(dir.join(name), "[x](javascript:y)\n").unwrap();
    std::os::unix::fs::symlink(name, dir.join("link.crv")).unwrap();
    std::fs::write(dir.join("top.crv"), "{{ link.crv }}\n").unwrap();
    std::fs::write(dir.join("other.crv"), "b\n").unwrap();
    // The id of the included file is the name of this other file.
    let report = "n\u{fffd}.crv";
    std::fs::write(dir.join(report), "old\n").unwrap();
    let output = run(
        &dir,
        &[
            "render",
            "--report-includes",
            report,
            "top.crv",
            "other.crv",
        ],
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    assert!(stderr.contains("n\u{fffd}.crv:"), "{stderr}");
    let text = std::fs::read_to_string(dir.join(report)).unwrap();
    assert!(text.starts_with('{'), "{text}");
}

// Other systems refuse such a name.
#[cfg(target_os = "linux")]
#[test]
fn a_path_outside_utf_8_is_compared_too() {
    use std::os::unix::ffi::OsStrExt;
    let name = |bytes: &[u8]| std::ffi::OsStr::from_bytes(bytes).to_os_string();
    let dir = folder("bytes").join(name(b"d\xff"));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("main.crv"), "{{ child.crv }}\n").unwrap();
    std::fs::write(dir.join("child.crv"), "b\n").unwrap();
    refused(
        &dir,
        &["render", "--report-includes", "child.crv", "main.crv"],
    );

    std::fs::write(dir.join(name(b"n\xff.crv")), "c\n").unwrap();
    std::os::unix::fs::symlink(name(b"n\xff.crv"), dir.join("link.crv")).unwrap();
    std::fs::write(dir.join("other.crv"), "{{ link.crv }}\n").unwrap();
    refused(
        &dir,
        &["render", "--report-losses", "link.crv", "other.crv"],
    );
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
