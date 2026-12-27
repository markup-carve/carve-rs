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
    use super::{carve, folder, names};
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
}
