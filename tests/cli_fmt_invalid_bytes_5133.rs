use std::process::Command;

#[test]
fn fmt_check_and_write_notice_lossy_input_bytes() {
    let dir = std::env::temp_dir().join(format!(
        "carve-fmt-invalid-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input.crv");
    let original = b"a\xed\xa0\x80b *x*\n";
    let expected = "a\u{fffd}\u{fffd}\u{fffd}b *x*\n";
    std::fs::write(&path, original).unwrap();

    let run = |flag: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_carve"));
        command.arg("fmt");
        if let Some(flag) = flag {
            command.arg(flag);
        }
        command.arg(&path).output().unwrap()
    };

    let plain = run(None);
    assert_eq!(plain.status.code(), Some(0));
    assert_eq!(plain.stdout, expected.as_bytes());

    let check = run(Some("--check"));
    assert_eq!(check.status.code(), Some(1));
    assert!(check.stderr.is_empty());
    let report = String::from_utf8(check.stdout).unwrap();
    assert!(report.starts_with(&format!("{}:1\n", path.display())));
    assert!(report.contains("- a\\xED\\xA0\\x80b *x*\n+ a���b *x*\n"));
    assert_eq!(std::fs::read(&path).unwrap(), original);

    let diff = run(Some("--diff"));
    assert_eq!(diff.status.code(), Some(1));
    assert!(
        String::from_utf8(diff.stdout)
            .unwrap()
            .contains("-a\\xED\\xA0\\x80b *x*\n+a���b *x*\n")
    );

    let write = run(Some("--write"));
    assert_eq!(write.status.code(), Some(0));
    assert!(write.stdout.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), expected.as_bytes());

    let clean = run(Some("--check"));
    assert_eq!(clean.status.code(), Some(0));
    assert!(clean.stdout.is_empty());
}
