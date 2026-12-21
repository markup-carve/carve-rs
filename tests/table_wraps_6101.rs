//! Formatting preserves physical fragments and their first-line syntax.
fn format_twice(source: &str, expected: &str) {
    for input in [source, expected] {
        let request = format!(
            r#"{{"call":"format","source":{}}}"#,
            serde_json::to_string(input).expect("source")
        );
        let output = carve::api::json::call(&request);
        let encoded = serde_json::to_string(expected).expect("expected");
        assert!(
            output.contains(&format!(r#""source":{encoded}"#)),
            "{input:?} {output}"
        );
    }
}

#[test]
fn alignment_is_outside_the_wrapped_text() {
    for mark in ["<", ">", "~", "?^", ">v"] {
        format_twice(
            &format!("|{{{mark}}}|\n+b|"),
            &format!("|{{{mark}}} |\n+ b |\n"),
        );
        format_twice(
            &format!("|={{{mark}}}a|\n+b|"),
            &format!("|={{{mark}}} a |\n+ b |\n"),
        );
    }
}

#[test]
fn literal_mark_on_first_physical_line_is_escaped() {
    for mark in ["^", "<"] {
        format_twice(&format!("|{mark}|\n+a|"), &format!("| \\{mark} |\n+ a |\n"));
    }
}
