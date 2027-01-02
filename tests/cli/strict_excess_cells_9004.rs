//! C2-T-085, carve#9004: `import --strict-losses` fails on a GFM row with more cells than its header.
use std::io::{self, Write};
use std::process::{Command, Output, Stdio};

fn import(input: &[u8], args: &[&str]) -> io::Result<Output> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["import", "--from", "gfm"])
        .args(args)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child.stdin.take().expect("piped stdin").write_all(input)?;
    child.wait_with_output()
}

#[test]
fn an_excess_cell_fails_only_under_strict_losses() -> io::Result<()> {
    let table = "|= a |= b |\n| 1 | `x |\n";
    let cases: [(&[&str], i32, &str); 3] = [
        (&[], 0, table),
        (&["--strict-losses"], 1, ""),
        (
            &[
                "--strict-losses",
                "--allow-loss",
                "import-structure-repaired",
            ],
            0,
            table,
        ),
    ];
    for (args, status, output) in cases {
        let result = import(b"| a | b |\n|---|---|\n| 1 | `x | y` |\n", args)?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(status), "{args:?}: {stderr}");
        assert_eq!(String::from_utf8_lossy(&result.stdout), output, "{args:?}");
        let reported = stderr.contains("dropped: y`");
        assert_eq!(reported, args.len() < 2, "{args:?}: {stderr}");
    }
    Ok(())
}

#[test]
fn a_dropped_cell_writes_no_control_character_to_the_terminal() -> io::Result<()> {
    let result = import(b"| a |\n|---|\n| 1 | \x1b[31mred |\n", &[])?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("dropped: \\u{1b}[31mred\n"), "{stderr}");
    Ok(())
}
