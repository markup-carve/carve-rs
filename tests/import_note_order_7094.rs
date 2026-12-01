//! Port of carve-js 0.1 `a-djot-item-on-a-note-marker-line-keeps-its-content-column.test.ts`.

use carve::api::json::call;
use serde_json::{Value, json};

fn imported(from: &str, source: &str) -> Value {
    let result: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": from, "source": source}).to_string(),
    ))
    .unwrap();
    result
        .get("ok")
        .cloned()
        .unwrap_or_else(|| panic!("{source:?}: {result}"))
}

#[test]
fn authored_djot_note_position_survives() {
    let got = imported("djot", "[^1]: - a\n\n        > q\n\nt[^1]\n");
    assert_eq!(got["source"], "[^1]: - a\n\n        > q\n\nt[^1]\n");
}

#[test]
fn duplicate_djot_note_uses_the_last_definition_position() {
    let got = imported("djot", "[^a]: first\n\nmiddle\n\n[^a]: second\n\nt[^a]");
    assert_eq!(got["source"], "middle\n\n[^a]: second\n\nt[^a]\n");
}

#[test]
fn overridden_note_references_do_not_shift_surviving_notes() {
    let got = imported(
        "djot",
        "[^a]: old[^b]\n\n[^c]: C\n\n[^a]: new[^c]\n\nlast[^a]",
    );
    assert_eq!(got["source"], "[^c]: C\n\n[^a]: new[^c]\n\nlast[^a]\n");
}

#[test]
fn nested_winning_definition_follows_its_container() {
    let got = imported("djot", "[^a]: first\n\n> [^a]: second\n\ntext[^a]");
    let source = got["source"].as_str().unwrap_or("");
    let quote = source.find('>').unwrap_or(usize::MAX);
    let note = source.find("[^a]: second").unwrap_or(usize::MAX);
    let reference = source.find("text[^a]").unwrap_or(0);
    assert!(quote < note && note < reference, "{source}");
}

#[test]
fn neighboring_blocks_do_not_move_authored_definitions() {
    let cases: [(&str, &[&str]); 3] = [
        (
            "before\n\n[^1]: one\n\nafter[^1]",
            &["before", "[^1]: one", "after[^1]"],
        ),
        (
            "# Header\n\na\n\n[^1]: note\n\nb[^1]",
            &["= Header", "a\n", "[^1]: note", "b[^1]"],
        ),
        (
            "a\n\n[^2]: B\n\n[^1]: A\n\nz[^1][^2]",
            &["a\n", "[^2]: B", "[^1]: A", "z[^1][^2]"],
        ),
    ];
    for (input, pieces) in cases {
        let got = imported("djot", input);
        let source = got["source"].as_str().unwrap_or("");
        let mut end = 0;
        for piece in pieces {
            let at = source[end..].find(piece).map_or(usize::MAX, |at| end + at);
            assert_ne!(at, usize::MAX, "{input:?}: {source}");
            end = at + piece.len();
        }
    }
}

#[test]
fn section_carrier_counts_its_imported_children() {
    let input = "{#h .c}\n# H\n\npara\n\n[^a]: note\n\nref[^a]\n";
    let got = imported("djot", input);
    assert_eq!(
        got["source"],
        "{#h}\n= H\n\npara\n\n[^a]: note\n\nref[^a]\n"
    );
}

#[test]
fn hidden_unresolved_image_reference_does_not_shift_note_positions() {
    let input = "![x[^a]][missing]\n\n[^b]: B\n\nmid[^b]\n\n[^c]: C\n\nend[^c]\n";
    let got = imported("djot", input);
    // carve-js#5909 (carve-rs#5061): the unresolved image keeps its source, not `![]()`.
    assert_eq!(
        got["source"],
        "![x][missing]\n\n[^b]: B\n\nmid[^b]\n\n[^c]: C\n\nend[^c]\n"
    );
}

#[test]
fn thousand_hidden_image_references_leave_authored_notes_in_place() {
    for n in 0..1000 {
        let before = if n % 2 == 0 {
            format!("intro{n}\n\n")
        } else {
            String::new()
        };
        let body = match n % 3 {
            0 => format!("B{n}"),
            1 => format!("- item{n}"),
            _ => format!("> quote{n}"),
        };
        let input = format!(
            "{before}![x{n}[^ghost{n}]][missing{n}]\n\n[^b{n}]: {body}\n\nmid{n}[^b{n}]\n\n[^c{n}]: C{n}\n\nend{n}[^c{n}]\n"
        );
        let got = imported("djot", &input);
        let source = got["source"].as_str().unwrap_or("");
        let b = source.find(&format!("[^b{n}]:")).unwrap_or(usize::MAX);
        let middle = source.find(&format!("mid{n}")).unwrap_or(0);
        let c = source.find(&format!("[^c{n}]:")).unwrap_or(usize::MAX);
        let end = source.find(&format!("end{n}")).unwrap_or(0);
        assert!(b < middle && middle < c && c < end, "{input:?}: {got}");
    }
}

#[test]
fn thousand_section_carriers_keep_notes_after_their_children() {
    for n in 0..1000 {
        let marks = "#".repeat(n % 3 + 1);
        let lead = match n % 5 {
            0 => format!("para{n}"),
            1 => format!("para{n}\n\nsecond{n}"),
            2 => format!("> quote{n}"),
            3 => format!("- item{n}"),
            _ => format!("```\ncode{n}\n```"),
        };
        let input =
            format!("{{#h{n} .c}}\n{marks} H{n}\n\n{lead}\n\n[^n{n}]: note{n}\n\nref{n}[^n{n}]\n");
        let got = imported("djot", &input);
        let source = got["source"].as_str().unwrap_or("");
        let last_child = match n % 5 {
            0 => format!("para{n}"),
            1 => format!("second{n}"),
            2 => format!("quote{n}"),
            3 => format!("item{n}"),
            _ => format!("code{n}"),
        };
        let lead_end = source.find(&last_child).unwrap_or(usize::MAX);
        let note = source.find(&format!("[^n{n}]:")).unwrap_or(0);
        let reference = source.find(&format!("ref{n}")).unwrap_or(0);
        assert!(lead_end < note && note < reference, "{input:?}: {got}");
    }
}

#[test]
fn thousand_authored_note_positions_stay_before_their_references() {
    for n in 0..1000 {
        let body = match n % 5 {
            0 => format!("text{n}"),
            1 => format!("- item{n}"),
            2 => format!("> quote{n}"),
            3 => format!("`code{n}`"),
            _ => format!("a{n}\n  b{n}"),
        };
        let input = format!("[^n{n}]: {body}\n\ntail{n}[^n{n}]\n");
        let got = imported("djot", &input);
        let source = got["source"].as_str().unwrap_or("");
        assert!(
            source
                .find(&format!("[^n{n}]:"))
                .is_some_and(|at| at < source.find(&format!("tail{n}")).unwrap_or(0)),
            "{input:?}: {got}"
        );
    }
}

#[test]
fn block_final_djot_hard_break_survives() {
    for (input, want) in [
        ("x\\\n", "x\\\n"),
        ("x\\", "x\\\n"),
        ("x \\  \n", "x\\\n"),
        ("# h\\\n", "= h\\\n"),
        ("\\\n", "\\\n"),
        ("*x\\\n*\n", "*x\\\n*\n"),
        ("[^1]: a\\\n\nt[^1]\n", "[^1]: a\\\n\nt[^1]\n"),
        (": x\\\n\n  d\n", ":: x\n: d\n"),
    ] {
        assert_eq!(imported("djot", input)["source"], want, "{input:?}");
    }
}

#[test]
fn authored_comment_matching_the_break_marker_is_kept() {
    let input = "x\\\n`<!--carve-hub-break-->`{=html}\n";
    assert_eq!(imported("djot", input)["source"], input);
}

#[test]
fn single_terminal_definition_keeps_reference_order() {
    let got = imported("djot", "t[^x]\n\nr[^a]\n\n[^x]:\n");
    assert_eq!(got["source"], "t[^x]\n\nr[^a]\n\n[^x]: %%\n\n[^a]: %%\n");
}

#[test]
fn image_alt_references_call_no_note() {
    for (input, want) in [
        ("![x[^ghost]](u)\n", "![x](u)\n"),
        (
            "t[^a]\n\n[^a]: ![x[^b]](u)\n\n[^b]: B\n",
            "t[^a]\n\n[^a]: ![x](u)\n\n[^b]: B\n",
        ),
    ] {
        assert_eq!(imported("djot", input)["source"], want, "{input:?}");
    }
}

#[test]
fn hidden_reference_in_a_note_keeps_later_labels() {
    let got = imported(
        "djot",
        "x[^a]\n\n[^b]: B\n\n[^a]: ![x[^ghost]][missing] b[^b]\n\ntail\n",
    );
    let source = got["source"].as_str().unwrap_or("");
    assert!(source.starts_with("x[^a]\n\n[^b]: B\n\n[^a]: "), "{got}");
    assert!(source.ends_with(" b[^b]\n\ntail\n"), "{got}");
}

#[test]
fn unreferenced_djot_definitions_keep_their_position() {
    for input in [
        "t\n\n[^a]: body\n",
        "[^a]: body\n\nt\n",
        "[^b]: B\n\nt[^a]\n\n[^a]: A\n\n[^c]: C[^d]\n\n[^d]: D\n",
        "[^2]: two\n\n[^1]: one\n\nt\n",
    ] {
        assert_eq!(imported("djot", input)["source"], input, "{input:?}");
    }
}
