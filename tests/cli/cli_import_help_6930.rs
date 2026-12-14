use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn run(args: &[&str], input: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn import_help_describes_each_accepted_engine_flag_once() {
    let (status, stdout, stderr) = run(&["import", "--help"], "");
    assert_eq!(status, 0);
    assert_eq!(stderr, "");
    assert_eq!(
        stdout,
        r"Usage: carve import [FLAG...] [FILE...]

Convert another format to Carve source.
Use - or omit FILE to read standard input.

Flags:
      --adapter <generic|tiptap|prosemirror|ckeditor|tinymce|word|google-docs>
                              Editor that wrote the HTML (default: generic)
      --allow-loss <code>     Accept this loss code; repeatable
      --directory <path>      Import this Markdown directory into the directory of --output
      --from <html|markdown|gfm|djot|bbcode>
                              Input format; required
      --list-table            Import tables with block content in their cells as list tables
      --math                  Read dollar math in Markdown
      --max-render-losses <count>
                              Losses to keep per file (default: 100)
  -o, --output <path>         Write the result to this file, or to this directory with --directory
      --raw-html              Keep HTML without a Carve form as raw HTML (off by default)
      --report-losses <path>  Write the losses as JSON; - is standard error
      --strict-losses         Fail instead of writing output that loses content
  -h, --help                  Show this help
  -V, --version               Show the engine name and version

A flag without a value, except --help and --version, also has a --no- form that turns it off,
such as --no-list-table.
"
    );
}

#[test]
fn help_says_what_the_command_and_each_flag_do() {
    let (status, stdout, stderr) = run(&["fmt", "--help"], "");
    assert_eq!((status, stderr.as_str()), (0, ""));
    assert_eq!(
        stdout,
        r"Usage: carve fmt [FLAG...] [FILE...]

Print the source in canonical form, or rewrite the files with --write.
Use - or omit FILE to read standard input; --write needs a file.

Flags:
      --align-tables          Pad table cells to the width of their column
      --check                 Write nothing; show the first changed line and exit 1 if a file differs
      --diff                  Write nothing; show the changes as a unified diff
      --extension-options <json>
                              Renderer options of the standard extensions, by extension name
      --extensions <json>     Standard extensions to turn on
      --from-ast              Read the files as JSON trees instead of Carve source
      --normalize             Write one standard spelling where fmt would keep the author's
  -o, --output <path>         Write the result to this file instead of standard output
  -w, --write                 Replace the files instead of printing the result
  -h, --help                  Show this help
  -V, --version               Show the engine name and version

A flag without a value, except --help and --version, also has a --no- form that turns it off,
such as --no-align-tables.
"
    );
}

#[test]
fn help_describes_a_flag_as_the_command_reads_it() {
    let needs_fix =
        "--write                 With --fix, replace the files instead of printing the result\n";
    let replaces = "--write                 Replace the files instead of printing the result\n";
    assert!(run(&["lint", "--help"], "").1.contains(needs_fix));
    let fix = run(&["fix", "--help"], "").1;
    assert!(fix.contains(replaces), "{fix}");
    assert!(!fix.contains("      --fix "), "{fix}");
    let merge = run(&["merge", "--help"], "").1;
    assert!(merge.starts_with("Usage: carve merge [--json | --keep-layout] BASE OURS THEIRS\n"));
    assert!(merge.contains("--json                  Print the merge result as JSON\n"));
}
