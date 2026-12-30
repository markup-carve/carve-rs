//! `--output` changes its file only when the run gives a result.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "carve-output-kept-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.crv"), "a\n").unwrap();
    fs::write(dir.join("b.crv"), "b\n").unwrap();
    fs::write(dir.join("lossy.html"), "<canvas>z</canvas>").unwrap();
    fs::write(dir.join("out"), "old").unwrap();
    dir
}

fn carve(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_run_without_a_result_leaves_the_file() {
    let dir = folder("failed");
    let before = names(&dir);
    for (args, status) in [
        (vec!["render", "missing.crv"], 2),
        (vec!["fmt", "missing.crv"], 2),
        (vec!["flatten", "missing.crv"], 2),
        (vec!["import", "--from", "html", "missing.html"], 2),
        (vec!["fmt", "--from-ast", "a.crv"], 2),
        (
            vec!["import", "--from", "html", "--strict-losses", "lossy.html"],
            1,
        ),
    ] {
        for target in ["out", "new"] {
            let run = carve(&dir, &[args.as_slice(), &["-o", target]].concat());
            assert_eq!(run.status.code(), Some(status), "{args:?}");
            assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "old");
            assert_eq!(names(&dir), before, "{args:?}");
        }
    }
}

#[test]
fn a_result_replaces_the_file() {
    let dir = folder("written");
    let before = names(&dir);
    let run = carve(&dir, &["render", "a.crv", "b.crv", "-o", "out"]);
    assert!(run.status.success());
    let written = fs::read_to_string(dir.join("out")).unwrap();
    assert_eq!(written, "<p>a</p>\n<p>b</p>\n");
    // The results before a failure are written, as on standard output.
    let run = carve(&dir, &["render", "b.crv", "missing.crv", "-o", "out"]);
    assert_eq!(run.status.code(), Some(2));
    assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "<p>b</p>\n");
    assert_eq!(names(&dir), before);
}

#[cfg(unix)]
mod targets {
    use super::{carve, folder, names, refused};
    use std::fs::{self, Permissions};
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    #[test]
    fn a_link_stays_a_link() {
        let dir = folder("links");
        symlink("out", dir.join("soft")).unwrap();
        fs::hard_link(dir.join("out"), dir.join("hard")).unwrap();
        for (target, source, html) in [
            ("soft", "a.crv", "<p>a</p>\n"),
            ("hard", "b.crv", "<p>b</p>\n"),
        ] {
            assert!(
                carve(&dir, &["render", source, "-o", target])
                    .status
                    .success()
            );
            for name in ["out", "soft", "hard"] {
                assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), html);
            }
        }
        let soft = fs::symlink_metadata(dir.join("soft")).unwrap();
        assert!(soft.is_symlink());
    }

    #[test]
    fn the_permissions_stay() {
        let dir = folder("mode");
        let out = dir.join("out");
        fs::set_permissions(&out, Permissions::from_mode(0o640)).unwrap();
        assert!(
            carve(&dir, &["render", "a.crv", "-o", "out"])
                .status
                .success()
        );
        assert_eq!(fs::metadata(&out).unwrap().mode() & 0o7777, 0o640);
        assert_eq!(fs::read_to_string(&out).unwrap(), "<p>a</p>\n");
    }

    #[test]
    fn a_locked_folder_takes_a_result_and_a_locked_file_does_not() {
        let dir = folder("locked");
        let before = names(&dir);
        fs::set_permissions(&dir, Permissions::from_mode(0o555)).unwrap();
        let locked = fs::write(dir.join("probe"), "").is_err();
        let run = carve(&dir, &["render", "a.crv", "-o", "out"]);
        fs::set_permissions(&dir, Permissions::from_mode(0o755)).unwrap();
        assert!(run.status.success());
        assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "<p>a</p>\n");
        // Root writes to both.
        if locked {
            fs::set_permissions(dir.join("out"), Permissions::from_mode(0o444)).unwrap();
            let run = carve(&dir, &["render", "b.crv", "-o", "out"]);
            assert_eq!(run.status.code(), Some(2));
            assert_eq!(fs::read_to_string(dir.join("out")).unwrap(), "<p>a</p>\n");
            assert_eq!(names(&dir), before);
        }
    }

    #[test]
    fn an_unreadable_input_is_not_overwritten() {
        let dir = folder("unreadable");
        let input = dir.join("b.crv");
        fs::set_permissions(&input, Permissions::from_mode(0o200)).unwrap();
        // Root reads it.
        if fs::read(&input).is_err() {
            let run = carve(&dir, &["fmt", "a.crv", "b.crv", "-o", "b.crv"]);
            assert_eq!(run.status.code(), Some(2));
            fs::set_permissions(&input, Permissions::from_mode(0o600)).unwrap();
            assert_eq!(fs::read_to_string(&input).unwrap(), "b\n");
        }
    }

    #[test]
    fn a_device_takes_a_result() {
        let dir = folder("device");
        let run = carve(&dir, &["render", "a.crv", "b.crv", "-o", "/dev/stdout"]);
        assert!(run.status.success());
        assert_eq!(run.stdout, b"<p>a</p>\n<p>b</p>\n");
    }

    #[test]
    fn c2_t_015_a_report_behind_a_link_replaces_nothing() {
        let dir = folder("report-links");
        fs::create_dir(dir.join("sub")).unwrap();
        fs::hard_link(dir.join("a.crv"), dir.join("hard")).unwrap();
        for (target, link) in [
            ("a.crv", "soft"),
            ("soft", "twice"),
            ("out", "to-out"),
            ("sub/new", "to-new"),
            ("to-new", "to-new-twice"),
            ("sub", "folder"),
            ("loop-b", "loop-a"),
            ("loop-a", "loop-b"),
        ] {
            symlink(target, dir.join(link)).unwrap();
        }
        for flag in ["--report-losses", "--report-includes"] {
            for report in ["hard", "soft", "twice"] {
                refused(&dir, &["render", flag, report, "a.crv"]);
                refused(&dir, &["render", flag, "a.crv", report]);
            }
            for (output, report) in [
                ("out", "to-out"),
                ("to-out", "out"),
                ("sub/new", "to-new"),
                ("to-new-twice", "folder/new"),
            ] {
                refused(&dir, &["render", "a.crv", "-o", output, flag, report]);
            }
            let run = carve(&dir, &["render", "a.crv", flag, "loop-a"]);
            assert_eq!(run.status.code(), Some(2));
            assert!(run.stderr.starts_with(b"carve[output-unwritable]"));
        }
        for (includes, losses) in [("out", "to-out"), ("to-new", "sub/new")] {
            refused(
                &dir,
                &[
                    "render",
                    "a.crv",
                    "--report-includes",
                    includes,
                    "--report-losses",
                    losses,
                ],
            );
        }
    }

    #[test]
    fn c2_t_015_streams_and_devices_are_not_compared_by_file() {
        let dir = folder("report-streams");
        for (output, report) in [
            ("/dev/stdout", "/dev/stderr"),
            ("/dev/fd/1", "/proc/self/fd/2"),
        ] {
            if !std::path::Path::new(report).exists() {
                continue;
            }
            let log = fs::File::create(dir.join("log")).unwrap();
            let run = std::process::Command::new(env!("CARGO_BIN_EXE_carve"))
                .args(["render", "a.crv", "-o", output, "--report-losses", report])
                .current_dir(&dir)
                .stdout(log.try_clone().unwrap())
                .stderr(log)
                .status()
                .unwrap();
            assert!(run.success(), "{output} {report}");
        }
        if std::path::Path::new("/proc/self/fd").exists() {
            // A file below the descriptor of a folder is compared.
            let before = fs::read(dir.join("a.crv")).unwrap();
            fs::create_dir_all(dir.join("sub/nested")).unwrap();
            fs::write(dir.join("fd"), &before).unwrap();
            for (input, report) in [
                ("a.crv", "3/a.crv 3<."),
                ("a.crv", "3/../a.crv 3<sub"),
                ("fd", "3/../../fd 3<sub/nested"),
            ] {
                let run = std::process::Command::new("sh")
                    .arg("-c")
                    .arg(format!(
                        "exec \"$0\" render {input} --report-losses /proc/self/fd/{report}"
                    ))
                    .arg(env!("CARGO_BIN_EXE_carve"))
                    .current_dir(&dir)
                    .output()
                    .unwrap();
                assert_eq!(run.status.code(), Some(2), "{report}");
                assert_eq!(fs::read(dir.join(input)).unwrap(), before);
            }
        }
        symlink("/dev/null", dir.join("null")).unwrap();
        let run = carve(
            &dir,
            &[
                "render",
                "a.crv",
                "-o",
                "/dev/null",
                "--report-losses",
                "null",
            ],
        );
        assert!(run.status.success());
    }
}

fn refused(dir: &Path, args: &[&str]) {
    let texts = |dir: &Path| {
        names(dir)
            .into_iter()
            .map(|name| (fs::read(dir.join(&name)).ok(), name))
            .collect::<Vec<_>>()
    };
    let before = texts(dir);
    let run = carve(dir, args);
    assert_eq!(run.status.code(), Some(2), "{args:?}");
    assert!(run.stdout.is_empty(), "{args:?}");
    assert!(run.stderr.starts_with(b"carve[usage]"), "{args:?}");
    assert_eq!(texts(dir), before, "{args:?}");
}

#[test]
fn c2_t_015_a_report_does_not_replace_an_input() {
    let dir = folder("report-input");
    for flag in ["--report-losses", "--report-includes"] {
        for (report, input) in [
            ("a.crv", "a.crv"),
            ("./a.crv", "a.crv"),
            ("sub/../a.crv", "a.crv"),
            ("missing.crv", "missing.crv"),
        ] {
            refused(&dir, &["render", flag, report, "b.crv", input]);
        }
        let run = carve(&dir, &["render", "a.crv", "-o", "a.crv", flag, "report"]);
        assert!(run.status.success());
        assert!(
            carve(&dir, &["render", "a.crv", flag, "-"])
                .status
                .success()
        );
    }
    for command in ["ast", "diagnostics"] {
        refused(&dir, &[command, "--report-includes", "a.crv", "a.crv"]);
    }
    let import = ["import", "--from", "html", "lossy.html", "--report-losses"];
    refused(&dir, &[&import[..], &["./lossy.html"]].concat());
    refused(
        &dir,
        &[&import[..], &["lossy.html", "--strict-losses"]].concat(),
    );
}
