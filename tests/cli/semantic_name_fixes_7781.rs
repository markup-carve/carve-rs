use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn fixed(source: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fix", "--upgrade", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start carve");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all_or_broken_pipe(source.as_bytes())
        .expect("write source");
    let output = child.wait_with_output().expect("wait for carve");
    assert!(matches!(output.status.code(), Some(0 | 1)));
    String::from_utf8(output.stdout).expect("utf8 output")
}

#[test]
fn nested_caret_and_literal_brackets_preserve_source_meaning() {
    for (source, expected) in [
        (":kbd[^x]\n", "[\\^x]{kbd}\n"),
        ("^:kbd[x]\n", "\\^[x]{kbd}\n"),
        ("{^:kbd[x]^}\n", "{^[x]{kbd}^}\n"),
        ("\\^:kbd[x]\n", "\\^[x]{kbd}\n"),
        ("[x]:kbd[y]\n", "\\[x\\][y]{kbd}\n"),
        ("[x]:kbd[y]\n\n[y]: /u\n", "\\[x\\][y]{kbd}\n\n[y]: /u\n"),
        (
            "::: note \"T :kbd[x]\"\nbody\n:::\n",
            "::: note \"T [x]{kbd}\"\nbody\n:::\n",
        ),
        (
            "|= A |= B |\n| c | d |\n^ :kbd[x]\n",
            "|= A |= B |\n| c | d |\n^ [x]{kbd}\n",
        ),
        (":abbr[:kbd[^x]]\n", "[[\\^x]{kbd}]{abbr}\n"),
        (":kbd[[x]:abbr[y]]\n", "[\\[x\\][y]{abbr}]{kbd}\n"),
        (":kbd[foo[x]:abbr[y]]\n", "[foo\\[x\\][y]{abbr}]{kbd}\n"),
    ] {
        assert_eq!(fixed(source), expected, "{source}");
    }
    let source = format!("{}x{}\n", ":kbd[".repeat(11), "]".repeat(11));
    let expected = format!("{}x{}\n", "[".repeat(11), "]{kbd}".repeat(11));
    assert_eq!(fixed(&source), expected);
}

#[test]
fn semantic_suffix_attributes_and_unresolved_references_stay_literal() {
    for (source, expected) in [
        (":kbd[x]{abbr}\n", "[x]{kbd}{ABBR}\n"),
        (":kbd[x]{kbd=\"v\"}\n", "[x]{kbd}{KBD=\"v\"}\n"),
        (
            ":kbd[x]{.foo}{abbr title=\"z\"}\n",
            "[x]{kbd}{.foo}{ABBR title=\"z\"}\n",
        ),
        (":kbd[x]{title=\"abbr\"}\n", "[x]{kbd}{title=\"abbr\"}\n"),
        (":kbd[x]{}{abbr}\n", "[x]{kbd}\\{}\\{abbr}\n"),
        (":kbd[x]{}\n", "[x]{kbd}\\{}\n"),
        (":kbd[x]{  }{abbr}\n", "[x]{kbd}{  }{ABBR}\n"),
        (":kbd[x]{ }{q}\n", "[x]{kbd}{ }{Q}\n"),
        (":kbd[x]{ }{}{abbr}\n", "[x]{kbd}{ }\\{}\\{abbr}\n"),
        (":kbd[x]{.foo}{}{q}\n", "[x]{kbd}{.foo}\\{}\\{q}\n"),
        (":kbd[x]{abbr}{}{time}\n", "[x]{kbd}{ABBR}\\{}\\{time}\n"),
        (":kbd[x]{}{abbr}{q}\n", "[x]{kbd}\\{}\\{abbr}\\{q}\n"),
        ("[:kbd[x]][z]\n", "[:kbd[x]][z]\n"),
        ("[:kbd[x]][z]\n\n[z]: /u\n", "[[x]{kbd}][z]\n\n[z]: /u\n"),
        (":kbd[^[x]]\n", ":kbd[^[x]]\n"),
        (":kbd[^[x] :abbr[y]]\n", ":kbd[^[x] :abbr[y]]\n"),
    ] {
        assert_eq!(fixed(source), expected, "{source}");
    }
    let source = format!(":kbd[x]{}\n", "{abbr}".repeat(512));
    let expected = format!("[x]{{kbd}}{}\n", "{ABBR}".repeat(512));
    assert_eq!(fixed(&source), expected);
}
