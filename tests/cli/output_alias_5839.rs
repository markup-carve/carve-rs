use std::process::Command;

fn check_alias(kind: &str, link: impl FnOnce(&std::path::Path, &std::path::Path)) {
    let dir = std::env::temp_dir().join(format!(
        "carve-output-alias-5839-{kind}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let source = dir.join("source.crv");
    let alias = dir.join("alias.crv");
    std::fs::write(&source, "a **b**\n").unwrap();
    link(&source, &alias);

    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fmt", "--output", "source.crv", "alias.crv"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read_to_string(&source).unwrap(), "a \\*\\*b**\n");
    assert_eq!(std::fs::read_to_string(&alias).unwrap(), "a \\*\\*b**\n");
}

#[cfg(unix)]
#[test]
fn symlink_input_is_staged_before_output_is_truncated() {
    check_alias("symlink", |source, alias| {
        std::os::unix::fs::symlink(source, alias).unwrap();
    });
}

#[cfg(unix)]
#[test]
fn hard_link_input_is_staged_before_output_is_truncated() {
    check_alias("hardlink", |source, alias| {
        std::fs::hard_link(source, alias).unwrap();
    });
}

#[test]
fn c2_t_053_a_run_leaves_an_input_that_it_has_no_result_for() {
    let run = |command: &[&str], output: &str, inputs: &[&str]| {
        let dir = std::env::temp_dir().join(format!(
            "carve-output-8904-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        for (name, text) in [
            ("a.crv", "a\n"),
            ("z.crv", "z\n"),
            ("lossy.crv", "[x](javascript:x)\n"),
            ("include.crv", "{{ missing.crv }}\n"),
            ("empty.crv", ""),
            ("out", "KEEP\n"),
        ] {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let status = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(command)
            .args(["-o", output])
            .args(inputs)
            .current_dir(&dir)
            .output()
            .unwrap()
            .status;
        let text = std::fs::read_to_string(dir.join(output)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        (status.code().unwrap(), text)
    };
    let expect = |status: i32, text: &str| (status, text.to_string());
    assert_eq!(
        run(&["fmt"], "z.crv", &["a.crv", "missing.crv", "./z.crv"]),
        expect(2, "z\n")
    );
    assert_eq!(
        run(&["fmt"], "z.crv", &["a.crv", "z.crv", "missing.crv"]),
        expect(2, "a\nz\n")
    );
    assert_eq!(
        run(&["fmt"], "out", &["a.crv", "missing.crv", "z.crv"]),
        expect(2, "a\n")
    );
    assert_eq!(
        run(&["fmt"], "z.crv", &["a.crv", "z.crv"]),
        expect(0, "a\nz\n")
    );
    assert_eq!(
        run(&["fmt"], "empty.crv", &["a.crv", "empty.crv"]),
        expect(0, "a\n\n")
    );
    let lossy = run(
        &["render", "--strict-losses"],
        "lossy.crv",
        &["a.crv", "lossy.crv"],
    );
    assert_eq!(lossy, expect(1, "[x](javascript:x)\n"));
    let include = run(&["flatten"], "include.crv", &["a.crv", "include.crv"]);
    assert_eq!(include, expect(1, "{{ missing.crv }}\n"));
}

#[cfg(unix)]
#[test]
fn an_input_behind_a_linked_directory_is_not_the_output() {
    let dir = std::env::temp_dir().join(format!("carve-output-link-8904-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub/nested")).unwrap();
    std::os::unix::fs::symlink("sub/nested", dir.join("link")).unwrap();
    for (name, text) in [("a.crv", "a\n"), ("z.crv", "KEEP\n"), ("sub/z.crv", "z\n")] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args([
            "fmt",
            "-o",
            "z.crv",
            "a.crv",
            "missing.crv",
            "link/../z.crv",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    let text = std::fs::read_to_string(dir.join("z.crv")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        (output.status.code().unwrap(), text),
        (2, "a\n".to_string())
    );
}
