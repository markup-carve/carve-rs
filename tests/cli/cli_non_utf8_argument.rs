//! Non-UTF-8 paths are usage errors before command dispatch, never panics.
#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::process::Command;

#[test]
fn non_utf8_paths_are_rejected_across_commands_and_path_flags() {
    let path = OsStr::from_bytes(b"caf\xe9.md");
    let cases: &[&[&OsStr]] = &[
        &[path],
        &[OsStr::new("render"), path],
        &[OsStr::new("ast"), path],
        &[OsStr::new("fmt"), path],
        &[OsStr::new("diagnostics"), path],
        &[OsStr::new("import"), path],
        &[OsStr::new("migrate-ast"), path],
        &[OsStr::new("lint"), path],
        &[OsStr::new("fix"), path],
        &[OsStr::new("flatten"), path],
        &[OsStr::new("region"), path],
        &[OsStr::new("render"), OsStr::new("-o"), path],
        &[OsStr::new("render"), OsStr::new("--include-root"), path],
        &[OsStr::new("import"), OsStr::new("--directory"), path],
    ];
    for args in cases {
        let out = Command::new(env!("CARGO_BIN_EXE_carve"))
            .args(*args)
            .output()
            .expect("spawn carve binary");
        assert_eq!(out.status.code(), Some(2), "args: {args:?}");
        assert!(out.stdout.is_empty(), "args: {args:?}");
        assert_eq!(
            out.stderr, b"carve[usage]: path is not valid UTF-8\n",
            "args: {args:?}"
        );
    }
}
