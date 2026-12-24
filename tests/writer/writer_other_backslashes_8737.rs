//! C2-W-166 (markup-carve/carve#8737): which other backslashes a written
//! source may hold beside the one a case states.
use crate::written_source::{Engine, conforms, reports_exactly};

use carve::api::{Carve, FormatOptions};
use serde_json::Value;

/// An engine whose `fmt` keeps the backslashes under test, as one that writes
/// them does.
struct Keeping;

impl Engine for Keeping {
    fn stable(&self, _: &str) -> bool {
        true
    }

    fn tree(&self, source: &str) -> Option<Value> {
        FormatOptions::default().tree(source)
    }
}

#[test]
fn text_that_needs_a_repair_takes_other_backslashes() {
    for (expected, written) in [
        ("\\*x*\n", "\\*x\\*\n"),
        ("\\*x*\n", "*x\\*\n"),
        ("[\\[x\\[^](u)\n", "[\\[x[^](u)\n"),
        // Backticks in two paragraphs are no code span.
        ("a ` *x\\*\n\nb `\n", "a ` \\*x*\n\nb `\n"),
    ] {
        assert!(conforms(expected, written, true, &Keeping), "{written}");
    }
}

#[test]
fn bare_text_other_trees_and_other_bytes_stay_strict() {
    for (expected, written) in [
        ("a (b)\n", "a \\(b)\n"),
        // Beside a code span, a literal backslash and a paragraph that needs a repair.
        ("a `\\*` b!\n", "a `\\*` b\\!\n"),
        ("a \\\\* b!\n", "a \\\\* b\\!\n"),
        ("\\*x*\n\na (b)\n", "\\*x*\n\na \\(b)\n"),
        // Beside another list item, and above a comment line that holds a backslash.
        ("- \\*x*\n- a (b)\n", "- \\*x*\n- a \\(b)\n"),
        ("a (b)\n%% \\*\n", "a \\(b)\n%% \\*\n"),
        // An escape outside the text is no repair of it.
        ("[x](a\\)b) a \\(b)\n", "[x](a\\)b) a (b)\n"),
        ("[x]{k=\"a\\\"b\"} a \\(b)\n", "[x]{k=\"a\\\"b\"} a (b)\n"),
        ("> \\*x*\n>\n> a \\(b)\n", "> \\*x*\n>\n> a (b)\n"),
        // A stated escape stays where the bare text reads back.
        ("a \\(b)\n", "a (b)\n"),
        ("\\*x*\n\na \\(b)\n", "\\*x*\n\na (b)\n"),
        ("\\*x*\n", "*x*\n"),
        ("\\*x*\n", "\\*x* \n"),
    ] {
        assert!(!conforms(expected, written, true, &Keeping), "{written}");
    }
}

#[test]
fn an_output_that_a_second_fmt_changes_fails() {
    let options = FormatOptions::default();
    let again = Carve::new().format("\\*x\\*\n", &options).unwrap();
    assert_eq!(again, "\\*x*\n");
    assert!(!conforms("\\*x*\n", "\\*x\\*\n", true, &options));
}

#[test]
fn a_parse_warning_is_no_loss() {
    let warned = "*x\\*\n\n{#x}\na\n\n{#x}\nb\n";
    let options = FormatOptions::default();
    let again = Carve::new()
        .format_with_diagnostics(warned, &options)
        .unwrap();
    assert!(!again.diagnostics.is_empty());
    assert!(conforms(warned, &again.source, true, &options));
}

#[test]
fn a_different_loss_fails() {
    assert!(!conforms("\\*x*\n", "\\*x\\*\n", false, &Keeping));
    // The same bytes leave the losses to their own check.
    assert!(conforms("\\*x*\n", "\\*x*\n", false, &Keeping));
    let exactly = |reported: &[&str]| reports_exactly(reported, &["a", "b"], |a, b| a == b);
    assert!(exactly(&["b", "a"]));
    for reported in [&[][..], &["a"], &["a", "a"], &["a", "b", "b"], &["a", "c"]] {
        assert!(!exactly(reported), "{reported:?}");
    }
    // An entry that fits both reports leaves the right one to the other.
    let fits = |stated: &[&str]| reports_exactly(&["a1", "a2"], stated, |w, r| r.starts_with(w));
    assert!(fits(&["a", "a1"]));
    assert!(!fits(&["a1", "a1"]));
}
