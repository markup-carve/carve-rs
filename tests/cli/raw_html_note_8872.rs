//! C2-H-052: one line on standard error per run that escaped raw HTML, which names `--raw-html` (carve#8872).

use std::io::{Result, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const NOTE: &str = "carve: raw HTML escaped; pass --raw-html to allow it\n";
const BLOCK: &str = "Text.\n\n``` =html\n<b>x</b>\n```\n\n``` =html\n<i>y</i>\n```\n";

fn files(name: &str) -> Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("carve-rs-raw-note-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    for (file, text) in [
        ("block.crv", BLOCK),
        ("inline.crv", "Text `<b>`{=html} and `<i>`{=html}.\n"),
        (
            "none.crv",
            "Text with `<b>` and `=html`.\n\n``` html\n<b>x</b>\n```\n",
        ),
        ("other.crv", "Text.\n\n``` =latex\n\\x\n```\n"),
        ("includes.crv", "{{ block.crv }}\n"),
        (
            "heading.crv",
            "# A `<b>`{=html}\n\n^[a note `<i>`{=html}]\n",
        ),
        ("lossy.crv", "[x](javascript:x) `<b>`{=html}\n"),
        ("unused.crv", "a\n\n[^a]: `<b>`{=html}\n"),
    ] {
        std::fs::write(dir.join(file), text)?;
    }
    Ok(dir)
}

/// The status, standard output and standard error of `carve` with the words of `arguments`.
fn carve(dir: &Path, arguments: &str, input: &str) -> Result<(Option<i32>, String, String)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(arguments.split(' '))
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // A run that reads files only can end first.
        let _ = stdin.write_all(input.as_bytes());
    }
    let result = child.wait_with_output()?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    Ok((
        result.status.code(),
        text(&result.stdout),
        text(&result.stderr),
    ))
}

#[test]
fn a_run_that_escapes_raw_html_says_so_once() -> Result<()> {
    let dir = files("once")?;
    for arguments in [
        "block.crv",
        "inline.crv",
        "includes.crv",
        "heading.crv",
        "render block.crv",
        "render block.crv inline.crv block.crv none.crv",
        "render includes.crv",
        "render heading.crv",
        "render --to html block.crv",
        "render --no-raw-html inline.crv",
        "render --roundtrip inline.crv",
        "render --source-lines block.crv",
        "render --mode static block.crv",
        "render --extensions [\"carve.toc\"] block.crv",
        "render --extensions [\"carve.cite\"] block.crv",
        "render --report-losses losses.json block.crv",
        "render -o out.html block.crv",
    ] {
        let (status, _, err) = carve(&dir, arguments, "")?;
        assert_eq!((status, err.as_str()), (Some(0), NOTE), "{arguments}");
    }
    Ok(())
}

#[test]
fn any_other_run_writes_no_note() -> Result<()> {
    let dir = files("other")?;
    for arguments in [
        "none.crv",
        "render none.crv",
        "render unused.crv",
        "render --raw-html block.crv inline.crv includes.crv",
        "render --raw-html --source-lines heading.crv",
        "ast block.crv",
        "ast --view render block.crv",
        "fmt block.crv",
    ] {
        let (status, _, err) = carve(&dir, arguments, "")?;
        assert_eq!((status, err.as_str()), (Some(0), ""), "{arguments}");
    }
    // These have their own report of the raw content.
    for (arguments, code) in [
        ("render other.crv", "raw-format-dropped"),
        ("render --to markdown block.crv", "raw-html-escaped"),
        (
            "render --profile article block.crv",
            "profile-construct-degraded",
        ),
        (
            "render --profile comment inline.crv",
            "profile-construct-degraded",
        ),
    ] {
        let (status, _, err) = carve(&dir, arguments, "")?;
        assert_eq!(status, Some(0), "{arguments}");
        assert!(err.contains(code), "{arguments}: {err}");
        assert!(!err.contains("--raw-html"), "{arguments}: {err}");
    }
    Ok(())
}

#[test]
fn standard_input_and_a_tree_are_noted_too() -> Result<()> {
    let dir = files("stdin")?;
    let (_, html, err) = carve(&dir, "render", BLOCK)?;
    assert_eq!(err, NOTE);
    let (_, tree, _) = carve(&dir, "ast", BLOCK)?;
    assert_eq!(
        carve(&dir, "render --from-ast -", &tree)?,
        (Some(0), html, NOTE.to_string())
    );
    Ok(())
}

/// C2-T-039: a failure line stays first. A render that a loss refuses writes no HTML, so nothing of it was escaped.
#[test]
fn a_failure_stands_before_the_note() -> Result<()> {
    let dir = files("failure")?;
    let (status, out, err) = carve(&dir, "render block.crv none-such.crv", "")?;
    assert_eq!(status, Some(2));
    assert!(out.contains("&lt;b&gt;"), "{out}");
    assert!(err.starts_with("carve[input-unreadable]"), "{err}");
    assert!(err.ends_with(&format!("\n{NOTE}")), "{err}");
    let (status, out, err) = carve(&dir, "render --strict-losses lossy.crv", "")?;
    assert_eq!((status, out.as_str()), (Some(1), ""));
    assert!(!err.contains("--raw-html"), "{err}");
    Ok(())
}

/// A consumer reads the report from the last line of standard error.
#[test]
fn a_report_on_standard_error_stands_behind_the_note() -> Result<()> {
    let dir = files("report")?;
    for (arguments, reports) in [
        ("render --report-losses - block.crv", 1),
        ("render --report-includes - includes.crv", 1),
        ("render --report-losses - --report-includes - block.crv", 2),
        ("render --report-losses - -o out.html block.crv", 1),
    ] {
        let (status, _, err) = carve(&dir, arguments, "")?;
        assert_eq!(status, Some(0), "{arguments}: {err}");
        let behind = err.strip_prefix(NOTE).unwrap_or_default();
        assert_eq!(behind.lines().count(), reports, "{arguments}: {err}");
        assert!(
            behind.lines().all(|line| line.starts_with("{\"files\":")),
            "{arguments}: {err}"
        );
    }
    // C2-T-039: a report file that cannot be written is a failure, and its line stays first.
    for arguments in [
        "render --report-losses none-such/r.json block.crv",
        "render --report-losses - --report-includes none-such/r.json block.crv",
    ] {
        let (status, _, err) = carve(&dir, arguments, "")?;
        assert_eq!(status, Some(2), "{arguments}: {err}");
        assert!(
            err.starts_with("carve[output-unwritable]"),
            "{arguments}: {err}"
        );
        assert!(err.ends_with(&format!("\n{NOTE}")), "{arguments}: {err}");
    }
    Ok(())
}

/// HTML that reaches no output file was not output, so the run has nothing to note.
#[test]
fn a_discarded_output_has_no_note() -> Result<()> {
    let dir = files("discarded")?;
    let last = "Last.\n";
    std::fs::write(dir.join("last.crv"), last)?;
    let arguments = "render -o last.crv block.crv none-such.crv last.crv";
    let (status, _, err) = carve(&dir, arguments, "")?;
    assert_eq!(status, Some(2));
    assert_eq!(std::fs::read_to_string(dir.join("last.crv"))?, last);
    assert!(err.starts_with("carve[input-unreadable]"), "{err}");
    assert!(!err.contains("--raw-html"), "{err}");
    let (status, _, err) = carve(&dir, "render -o none-such/out.html block.crv", "")?;
    assert_eq!(status, Some(2));
    assert!(err.starts_with("carve[output-unwritable]"), "{err}");
    assert!(!err.contains("--raw-html"), "{err}");
    // The results before a failure are written, so their note stays.
    let (status, _, err) = carve(&dir, "render -o out.html block.crv none-such.crv", "")?;
    assert_eq!(status, Some(2));
    assert!(err.ends_with(&format!("\n{NOTE}")), "{err}");
    Ok(())
}

/// A note that standard error does not take leaves the written output and its status alone.
#[cfg(target_os = "linux")]
#[test]
fn an_unwritable_note_fails_no_run() -> Result<()> {
    let dir = files("full")?;
    let full = std::fs::OpenOptions::new().write(true).open("/dev/full")?;
    let result = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["render", "inline.crv"])
        .current_dir(&dir)
        .stderr(full)
        .output()?;
    assert_eq!(result.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&result.stdout).contains("&lt;b&gt;"));
    Ok(())
}
