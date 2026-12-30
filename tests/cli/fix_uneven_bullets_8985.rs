//! carve#8985: a `+` bullet that opens an item is fixed, also where the columns of the list are uneven (C2-T-049).
use crate::cli_stdin::WriteStdin;
use std::process::{Command, Stdio};

fn carve(args: &[&str], input: &str) -> (String, String) {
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
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

/// The fixed source and what the run reports.
fn fix(input: &str) -> (String, String) {
    let rules = r#"{"djot-plus-bullet":"on"}"#;
    carve(&["fix", "--rules", rules, "-"], input)
}

/// Each list becomes `expected` with `fixes` bullets fixed, and only the finding `left` remains, `times` times.
fn assert_fixed(source: &str, expected: &str, fixes: usize, left: &str, times: usize) {
    let (output, report) = fix(source);
    assert_eq!(output, expected, "{source:?}");
    let counted = report.lines().find_map(|line| {
        let (_, count) = line.split_once("fixed djot-plus-bullet ")?;
        count.split(',').next()?.parse().ok()
    });
    assert_eq!(counted, Some(fixes), "{source:?}: {report}");
    let findings: Vec<&str> = report
        .lines()
        .filter_map(|line| {
            let (_, finding) = line
                .split_once(": warning ")
                .or_else(|| line.split_once(": hint "))?;
            finding.split(' ').next()
        })
        .collect();
    assert_eq!(findings, vec![left; times], "{source:?}: {report}");
}

#[test]
fn a_list_that_moves_left_is_fixed() {
    for (source, expected, fixes, times) in [
        (" + a\n+ b\n+ c\n", " - a\n- b\n- c\n", 3, 1),
        ("  + a\n\n+ b\n", "  - a\n\n- b\n", 2, 1),
        ("   + a\n + b\n+ c\n", "   - a\n - b\n- c\n", 3, 2),
        (">  + a\n> + b\n", ">  - a\n> - b\n", 2, 1),
        ("  + a\n- b\n", "  - a\n- b\n", 1, 1),
        (" + **a**\n+ b ~~c~~\n", " - *a*\n- b {~c~}\n", 2, 1),
    ] {
        assert_fixed(source, expected, fixes, "uneven-list-indent", times);
    }
}

#[test]
fn a_bullet_below_the_content_column_is_fixed() {
    for (source, expected, fixes) in [
        ("+ a\n + b\n", "- a\n - b\n", 2),
        ("1. a\n  + b\n  + c\n", "1. a\n  - b\n  - c\n", 2),
        ("+ a\n\n  t\n\n + b\n", "- a\n\n  t\n\n - b\n", 2),
    ] {
        let left = "list-item-body-below-content-column";
        assert_fixed(source, expected, fixes, left, 1);
    }
    assert_fixed(
        "+ a\n\n    + b\n\n  + c\n",
        "- a\n\n    - b\n\n  - c\n",
        3,
        "list-marker-below-content-column",
        1,
    );
}

#[test]
fn many_uneven_bullets_are_fixed() {
    let left = "uneven-list-indent";
    let long = format!(" + a\n{}", "+ b\n".repeat(40));
    assert_fixed(&long, &long.replace('+', "-"), 41, left, 1);
    let lists = " + a\n+ b\n\nT\n\n".repeat(40);
    assert_fixed(&lists, &lists.replace('+', "-"), 80, left, 40);
}

#[test]
fn an_aligned_list_in_a_quote_of_an_item_is_fixed() {
    for source in ["- > + a\n  > + b\n", "- > 1. + a\n  >    + b\n"] {
        assert_eq!(fix(source).0, source.replace('+', "-"));
    }
}

#[test]
fn a_bullet_beside_uneven_ones_holds_back_no_other_rule() {
    for (source, expected) in [
        ("+ # h\n   + z\n  + b\n+ c\n", "- # h\n   - z\n  - b\n- c\n"),
        (
            "**y**\n\n  + a\n  + **q**\n+ b\n- c\n\n**z**\n",
            "*y*\n\n  - a\n  - *q*\n- b\n- c\n\n*z*\n",
        ),
        (
            "**y**\n\n+ | a | c |\n  | b |\n\n**z**\n",
            "*y*\n\n+ | a | c |\n  | b |\n\n*z*\n",
        ),
    ] {
        assert_eq!(fix(source).0, expected, "{source:?}");
    }
}

#[test]
fn a_bullet_above_a_split_table_row_is_fixed() {
    assert_fixed(
        "+ | a |\n  %% c\n  +b |\n",
        "- | a |\n  %% c\n  +b |\n",
        1,
        "comment-splits-table-row",
        1,
    );
}
