use carve::api::{Carve, FormatOptions};

#[test]
fn formatting_reports_every_link_that_loses_its_resolved_destination() {
    let source = "[hi][k]\n\n[k]: u\r";
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format");
    assert_eq!(result.source, format!("{source}\n"));
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == "field-unspellable")
        .map(|d| d.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            Some("/children/0/children/0/href"),
            Some("/children/1/href")
        ],
        "{:?}",
        result.diagnostics
    );
}

#[test]
fn a_definition_before_repeated_links_reports_paths_in_document_order() {
    let source = "[k]: u\r \n\n[hi][k] and [again][k]\n";
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert_eq!(
        paths,
        [
            "/children/0/href",
            "/children/1/children/0/href",
            "/children/1/children/2/href"
        ]
    );
}

#[test]
fn losing_a_shadowed_destination_keeps_the_first_target() {
    let source = "[hi][k]\n\n[k]: /one\n[k]: u\r";
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|d| d.code == "field-unspellable")
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert_eq!(paths, ["/children/2/href"]);
}

#[test]
fn an_unrelated_heading_reference_keeps_its_resolved_target() {
    let source = "= ![Hello](pic)\n\n[go][Hello]\n\n[k]: u\r";
    let result = Carve::new()
        .format_with_diagnostics(source, &FormatOptions::default())
        .expect("format");
    let paths: Vec<_> = result
        .diagnostics
        .iter()
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert_eq!(paths, ["/children/2/href"]);
}
