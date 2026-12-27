//! C2-H-052: a render that escaped raw HTML prints one line that names `--raw-html`.
use std::path::Path;
use std::process::Command;

const NOTE: &str = "carve: raw HTML escaped; pass --raw-html to allow it";

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, usize) {
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(dir)
        .arg("render")
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    let notes = stderr.lines().filter(|line| *line == NOTE).count();
    (output.status.code(), notes)
}

#[test]
fn a_run_that_escaped_raw_html_prints_one_note() {
    let dir = std::env::temp_dir().join(format!("carve-8872-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, text) in [
        ("block.crv", "Text.\n\n``` =html\n<b>x</b>\n```\n"),
        ("inline.crv", "a `<b>`{=html} c `</b>`{=html}\n"),
        ("include.crv", "a\n\n{{ block.crv }}\n"),
        ("heading.crv", "# H `<b>`{=html}\n"),
        ("extension.crv", "::: carve.none\n`<b>`{=html}\n:::\n"),
        ("details.crv", "::: details\n`<b>`{=html}\n:::\n"),
        ("denied.crv", "[a `<b>`{=html}](javascript:x)\n"),
        ("none.crv", "a `<b>`\n\n``` html\n<b>x</b>\n```\n"),
        ("latex.crv", "a\n\n``` =latex\nx\n```\n"),
        (
            "lossy.crv",
            "``` =html\n<b>x</b>\n```\n\n``` =latex\nx\n```\n",
        ),
    ] {
        std::fs::write(dir.join(name), text).unwrap();
    }
    let details = r#"["carve.details"]"#;
    for (args, status, notes) in [
        (&["block.crv"][..], 0, 1),
        (&["inline.crv"], 0, 1),
        (&["include.crv"], 0, 1),
        (&["block.crv", "inline.crv", "none.crv"], 0, 1),
        (&["--roundtrip", "inline.crv"], 0, 1),
        (&["--strict", "block.crv"], 0, 1),
        // A profile writes the degraded form (C2-H-165), which `--raw-html` does not change.
        (&["--profile", "article", "block.crv"], 0, 0),
        (&["--profile", "article", "inline.crv"], 0, 0),
        (&["--profile", "minimal", "heading.crv"], 0, 0),
        (&["--profile", "comment", "denied.crv"], 0, 0),
        (&["extension.crv"], 0, 1),
        (&["--extensions", details, "details.crv"], 0, 1),
        // The first file is written before the second one ends the run.
        (&["block.crv", "missing.crv"], 2, 1),
        (&["--raw-html", "block.crv", "inline.crv"], 0, 0),
        (&["--raw-html", "--profile", "article", "block.crv"], 0, 0),
        (&["none.crv"], 0, 0),
        (&["latex.crv"], 0, 0),
        (&["--profile", "article", "latex.crv"], 0, 0),
        (&["--to", "markdown", "block.crv"], 0, 0),
        (&["--strict-losses", "lossy.crv"], 1, 0),
    ] {
        assert_eq!(run(&dir, args), (Some(status), notes), "{args:?}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_file_that_cannot_be_written_comes_first_and_a_report_last() {
    let dir = std::env::temp_dir().join(format!("carve-8872-order-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("block.crv"), "``` =html\n<b>x</b>\n```\n").unwrap();
    let stderr = |flag: &str, path: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_carve"))
            .current_dir(&dir)
            .args(["render", flag, path, "block.crv"])
            .output()
            .unwrap();
        String::from_utf8(output.stderr).unwrap()
    };
    for flag in ["--output", "--report-losses", "--report-includes"] {
        let text = stderr(flag, "missing/file");
        assert!(text.starts_with("carve[output-unwritable]: "), "{text}");
        assert!(text.ends_with(&format!("\n{NOTE}\n")), "{text}");
    }
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(&dir)
        .args(["render", "--report-losses", "-"])
        .args(["--report-includes", "missing/file", "block.crv"])
        .output()
        .unwrap();
    assert!(output.stderr.starts_with(b"carve[output-unwritable]: "));
    for flag in ["--report-losses", "--report-includes"] {
        let text = stderr(flag, "-");
        assert!(text.starts_with(&format!("{NOTE}\n{{")), "{text}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_standard_error_does_not_end_the_run() {
    let dir = std::env::temp_dir().join(format!("carve-8872-full-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("block.crv"), "``` =html\n<b>x</b>\n```\n").unwrap();
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .current_dir(&dir)
        .args(["render", "block.crv"])
        .stderr(full)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(!output.stdout.is_empty());
}
