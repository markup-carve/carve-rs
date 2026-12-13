use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn bare_help_lists_supported_commands() {
    let expected = concat!(
        "Usage: carve COMMAND [FLAG...] [FILE...]\n\n",
        "Commands:\n",
        "  render       Render Carve to HTML or another format\n",
        "  ast          Print the document tree\n",
        "  fmt          Format Carve source\n",
        "  diagnostics  Report document diagnostics\n",
        "  import       Import another format to Carve\n",
        "  migrate-ast  Migrate an older document tree\n",
        "  lint         Check Carve source\n",
        "  fix          Apply lint fixes\n",
        "  flatten      Expand includes\n",
        "  merge        Merge three Carve documents\n",
        "  region       Report a named region's lines\n",
        "  call         Call the JSON API\n\n",
        "Use carve COMMAND --help for command flags.\n",
    );
    for args in [&["--help"][..], &["-h"][..]] {
        assert_eq!(run(args), (0, expected.into(), String::new()));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn bare_terminal_command_shows_command_list() {
    let output = Command::new("script")
        .args(["-q", "-e", "-c", env!("CARGO_BIN_EXE_carve"), "/dev/null"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("Usage: carve COMMAND"));
}

#[test]
fn empty_piped_input_still_renders() {
    assert_eq!(run(&[]), (0, "\n".into(), String::new()));
}

#[test]
fn explicit_render_help_keeps_its_flags() {
    let (status, stdout, stderr) = run(&["render", "--help"]);
    assert_eq!(status, 0);
    assert!(stderr.is_empty());
    assert!(stdout.starts_with("Usage: carve render [FLAG...] [FILE...]\n"));
    assert!(stdout.contains("      --to <html|markdown|plain|ansi>\n"));
}

#[test]
fn bare_command_renders_piped_input() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"# Title\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        output.stdout,
        b"<section id=\"Title\">\n  <h1>Title</h1>\n</section>\n"
    );
}

#[test]
fn call_help_explains_the_json_entry() {
    for args in [&["call", "--help"][..], &["call", "-h"][..]] {
        assert_eq!(
            run(args),
            (
                0,
                "Usage: carve call\nRead one JSON API request from standard input.\n".into(),
                String::new(),
            )
        );
    }
}
