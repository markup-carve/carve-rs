use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn fix(input: &str) -> (String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["fix", "-"])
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
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

#[test]
fn a_fix_that_adds_a_finding_is_left_out() {
    for (source, finding) in [
        (
            "See [**Note**].\n\n[**Note**]: /u\n",
            "<stdin>:1:6: warning markdown-strong-double-star",
        ),
        (
            "# a ##\n\n[a ##][]\n",
            "<stdin>:1:5: warning heading-closing-hashes",
        ),
        (
            "See [**N**] and [**N**].\n\n[**N**]: /u\n",
            "markdown-strong-double-star",
        ),
        (
            "[**N**]\n\n[**N**][]\n\n[**N**]\n\n[**N**]: /u\n",
            "markdown-strong-double-star",
        ),
        (
            "[**N**]: /u\n\nSee [**N**].\n",
            "markdown-strong-double-star",
        ),
        (
            "See [**N**] and [^**N**].\n\n[**N**]: /u\n\n[^**N**]: foot\n",
            "markdown-strong-double-star",
        ),
        (
            "# **N**\n\nSee [x][**N**].\n",
            "markdown-strong-double-star",
        ),
        (
            "See [~~N~~].\n\n[~~N~~]: /u\n",
            "markdown-strikethrough-double-tilde",
        ),
    ] {
        let (output, errors) = fix(source);
        assert_eq!(output, source);
        assert!(errors.contains(finding), "{source:?}: {errors}");
        assert!(!errors.contains("fixed "), "{source:?}: {errors}");
    }
}

#[test]
fn another_rule_is_still_fixed() {
    let (output, errors) = fix("~~old~~ and [**N**].\n\n[**N**]: /u\n");
    assert_eq!(output, "{~old~} and [**N**].\n\n[**N**]: /u\n");
    assert!(errors.contains("fixed markdown-strikethrough-double-tilde 1\n"));
}

#[test]
fn a_label_changed_in_every_place_is_fixed() {
    let (output, _) = fix("# **N**\n\nSee [**N**][].\n");
    assert_eq!(output, "# *N*\n\nSee [*N*][].\n");
}

#[test]
fn a_span_that_ends_a_caption_is_no_attribute_of_its_paragraph() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(["lint", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(b"|= A |\n^ [x]{kbd}\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "");
}
