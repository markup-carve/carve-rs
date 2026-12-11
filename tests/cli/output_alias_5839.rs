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
