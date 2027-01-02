//! Flags of `region` and `call`, HTML-only import options and the strict loss count (carve-rs#6422).
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

type Run = (Option<i32>, String, String);

fn run(args: &[&str], input: &str) -> std::io::Result<Run> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all_or_broken_pipe(input.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok((
        output.status.code(),
        text(&output.stdout),
        text(&output.stderr),
    ))
}

fn refused(message: &str) -> Run {
    (Some(2), String::new(), format!("carve[usage]: {message}\n"))
}

#[test]
fn only_an_html_import_takes_an_adapter() -> std::io::Result<()> {
    for (from, adapter) in [
        ("bbcode", "generic"),
        ("bbcode", "word"),
        ("gfm", "word"),
        ("djot", "word"),
    ] {
        let ran = run(&["import", "--from", from, "--adapter", adapter], "x")?;
        assert_eq!(
            ran,
            refused("option adapter: HTML only"),
            "{from} {adapter}"
        );
    }
    for from in ["html", "gfm"] {
        let (status, _, stderr) = run(&["import", "--from", from, "--adapter", "generic"], "x")?;
        assert_eq!((status, stderr.as_str()), (Some(0), ""), "{from}");
    }
    Ok(())
}

#[test]
fn the_json_boundary_refuses_a_given_html_option_for_bbcode() {
    for option in [
        r#""adapter":"generic""#,
        r#""rawHtml":false"#,
        r#""listTable":false"#,
        r#""labels":{}"#,
    ] {
        let call = |from: &str| {
            carve::api::json::call(&format!(
                r#"{{"call":"importDocument","source":"x","from":"{from}","options":{{{option}}}}}"#
            ))
        };
        assert!(
            call("bbcode").contains("HTML only"),
            "{option}: {}",
            call("bbcode")
        );
        assert!(
            call("html").starts_with(r#"{"ok""#),
            "{option}: {}",
            call("html")
        );
    }
}

#[test]
fn a_strict_failure_counts_the_losses_that_are_not_kept() -> std::io::Result<()> {
    let line = |count| {
        format!("carve[render-loss]: <stdin>: {count} render losses under --strict-losses\n")
    };
    let strict = ["render", "--strict-losses", "--max-render-losses"];
    for target in ["html", "markdown"] {
        let ran = run(
            &[&strict[..], &["0", "--to", target]].concat(),
            "{{ missing.crv }}",
        )?;
        assert_eq!(ran, (Some(1), String::new(), line(1)), "{target}");
    }
    let (status, _, stderr) = run(&[&strict[..], &["1"]].concat(), "`c`{=latex} `d`{=latex}")?;
    assert_eq!(status, Some(1));
    assert!(stderr.starts_with(&line(2)), "{stderr}");
    assert_eq!(stderr.lines().count(), 2, "{stderr}");
    Ok(())
}

#[test]
fn region_and_call_read_their_flags_as_every_command() -> std::io::Result<()> {
    let version = (
        Some(0),
        format!("carve-rs {}\n", env!("CARGO_PKG_VERSION")),
        String::new(),
    );
    let request = r#"{"call":"render","source":"hi"}"#;
    for command in ["region", "call"] {
        for flag in ["--version", "-V"] {
            assert_eq!(run(&[command, flag], request)?, version, "{command} {flag}");
        }
        for flag in ["--unknown", "-x"] {
            let message = format!("unknown flag {flag} for {command}");
            assert_eq!(run(&[command, flag], request)?, refused(&message));
            assert_eq!(
                run(&[command, "--version", flag], request)?,
                refused(&message)
            );
        }
    }
    let answer = (
        Some(0),
        "{\"ok\":{\"html\":\"<p>hi</p>\"}}\n".to_string(),
        String::new(),
    );
    assert_eq!(run(&["call"], request)?, answer);
    let (status, lines, _) = run(&["region", "--", "a"], "%% #region a\nx\n%% #endregion\n")?;
    assert_eq!(
        (status, lines.as_str()),
        (Some(0), "{\"end\":2,\"start\":2}\n")
    );
    Ok(())
}
