use carve::api::{self, ImportOptions};

fn imported(html: &str) -> (String, Vec<String>) {
    let result = api::import_document(html, &ImportOptions::default()).unwrap();
    let codes = result
        .diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect();
    (result.source, codes)
}

#[test]
fn rowspan_zero_spans_remaining_rows_of_implied_body() {
    let html = "<table><tr><th>A</th><th>B</th></tr><tr><td rowspan=\"0\">x</td><td>1</td></tr><tr><td>2</td></tr></table>";
    assert_eq!(
        imported(html),
        ("|= A |= B |\n| x | 1 |\n| ^ | 2 |\n".into(), vec![])
    );
}

#[test]
fn rowspan_zero_in_last_row_has_no_span_or_report() {
    let html = "<table><tr><td>A</td></tr><tr><td rowspan=\"0\">x</td></tr></table>";
    assert_eq!(imported(html), ("| A |\n| x |\n".into(), vec![]));
}

#[test]
fn rowspan_zero_ends_at_explicit_thead() {
    let html = "<table><thead><tr><th rowspan=\"0\">A</th><th>B</th></tr><tr><th>C</th></tr></thead><tbody><tr><td>1</td><td>2</td></tr></tbody></table>";
    assert_eq!(
        imported(html),
        ("|= A |= B |\n|= ^ |= C |\n| 1 | 2 |\n".into(), vec![])
    );
}

#[test]
fn rowspan_zero_clamped_at_promoted_head() {
    let html = "<table><tr><th rowspan=\"0\">A</th><th>B</th></tr><tr><th>C</th></tr><tr><td>1</td><td>2</td></tr></table>";
    assert_eq!(
        imported(html),
        (
            "|= A |= B |\n|= ^ |= C |\n| 1 | 2 |\n".into(),
            vec!["import-structure-repaired".into()]
        )
    );
}

#[test]
fn rowspan_zero_clamped_to_one_promoted_head_row() {
    let html = "<table><tbody><tr><th rowspan=\"0\">A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></tbody></table>";
    assert_eq!(
        imported(html),
        (
            "|= A |= B |\n| 1 | 2 |\n".into(),
            vec!["import-structure-repaired".into()]
        )
    );
}
