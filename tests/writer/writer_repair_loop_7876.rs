use carve::api::{self, ImportOptions};

fn import(html: &str) -> (String, Vec<String>) {
    let imported = api::import_document(html, &ImportOptions::default()).unwrap();
    let losses = imported
        .diagnostics
        .iter()
        .filter(|entry| entry.channel != api::DiagnosticChannel::ImportAssessment)
        .map(|entry| format!("{:?}", entry.code))
        .collect();
    (imported.source, losses)
}

// carve#7876 (C2-W-088): the kind rescue takes the row-five backslash the fallback asked for on the second line.
#[test]
fn strong_closer_on_the_next_line_reads_back() {
    let (source, losses) =
        import("<p><strong>a &lt;/#x*}&gt; b</strong>\n<strong>a &lt;/#x*}&gt; b</strong></p>");
    assert_eq!(source, "{*a \\</\\#x\\*}> b*}\n{*a \\</\\#x\\*}> b*}\n");
    assert!(losses.is_empty(), "{losses:?}");
}

// Three lines repeat the same repair on each line.
#[test]
fn strong_closer_on_three_lines_reads_back() {
    let line = "<strong>a &lt;/#x*}&gt; b</strong>";
    let (source, losses) = import(&format!("<p>{line}\n{line}\n{line}</p>"));
    assert_eq!(source, "{*a \\</\\#x\\*}> b*}\n".repeat(3));
    assert!(losses.is_empty(), "{losses:?}");
}
