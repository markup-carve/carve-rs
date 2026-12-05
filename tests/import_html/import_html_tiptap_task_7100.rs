//! carve#7100: a Tiptap task item reads its labeled box as the task box
//! (C2-M-032, C2-M-102). Ports carve-php 0.1.18
//! `tests/TestCase/Converter/AConsumedCheckboxIsNotReportedAsDroppedTest.php`
//! (`testALabelWrappedCheckboxReportsNothingAboutItself`), as carve-js#5886 does.

use carve::api::{ImportAdapter, ImportOptions, import_document};

fn import(html: &str, adapter: ImportAdapter) -> (String, Vec<String>) {
    let options = {
        let mut value = ImportOptions::default();
        value.adapter = adapter;
        value
    };
    let got = import_document(html, &options).expect("HTML import");
    let codes = got
        .diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect();
    (got.source, codes)
}

fn tiptap(html: &str) -> (String, Vec<String>) {
    import(html, ImportAdapter::Tiptap)
}

fn item(attrs: &str, tick: &str, body: &str) -> String {
    format!(
        r#"<ul data-type="taskList"><li{attrs}><label>{tick}</label><div>{body}</div></li></ul>"#
    )
}

#[test]
fn imports_the_0_1_reproduction_as_a_task_item() {
    let html = item(
        r#" data-checked="false""#,
        r#"<input type="checkbox">"#,
        "a",
    );
    assert_eq!(tiptap(&html), ("- [ ] a\n".into(), vec![]));
    assert_eq!(import(&html, ImportAdapter::Generic).0, "- [ ] a\n");
}

#[test]
fn reads_the_box_type_without_case() {
    for spelling in ["CHECKBOX", "Checkbox", "chEckBox"] {
        let html = item(
            r#" data-checked="false""#,
            &format!(r#"<input type="{spelling}">"#),
            "a",
        );
        assert_eq!(tiptap(&html), ("- [ ] a\n".into(), vec![]), "{spelling}");
    }
}

#[test]
fn reads_the_checked_state_from_data_checked_or_the_box() {
    let plain = r#"<input type="checkbox">"#;
    let checked = r#"<input type="checkbox" checked="checked">"#;
    assert_eq!(
        tiptap(&item(r#" data-checked="true""#, plain, "a")).0,
        "- [x] a\n"
    );
    assert_eq!(
        tiptap(&item(r#" data-checked="true""#, checked, "a")).0,
        "- [x] a\n"
    );
}

#[test]
fn reads_the_markup_tiptap_writes() {
    let html = concat!(
        r#"<ul data-type="taskList"><li data-checked="true" data-type="taskItem"><label><input type="checkbox""#,
        r#" checked="checked"><span></span></label><div><p>a</p></div></li><li data-checked="false" data-type="taskItem">"#,
        r#"<label><input type="checkbox"><span></span></label><div><p>b</p></div></li></ul>"#,
    );
    assert_eq!(tiptap(html), ("- [x] a\n- [ ] b\n".into(), vec![]));
}

#[test]
fn keeps_editor_attributes_with_other_values() {
    let html = r#"<ul data-type="x"><li data-checked="maybe" class="c"><label><input type="checkbox"></label><div>a</div></li></ul>"#;
    assert_eq!(
        tiptap(html).0,
        "{data-type=x}\n-{.c data-checked=maybe} [ ] a\n"
    );
}

#[test]
fn leaves_a_label_with_other_content_and_a_list_without_a_task() {
    let (source, _) = tiptap(r#"<ul><li><label><input type="checkbox"> x</label></li></ul>"#);
    assert!(!source.contains("[ ]"), "{source:?}");
    let html = r#"<ul data-type="taskList"><li data-checked="false">a</li></ul>"#;
    assert_eq!(
        tiptap(html).0,
        "{data-type=taskList}\n-{data-checked=false} a\n"
    );
}

#[test]
fn drops_a_further_box_after_a_labeled_one() {
    let html = item(
        "",
        r#"<input type="checkbox">"#,
        r#"<input type="checkbox">a"#,
    );
    let (source, codes) = tiptap(&html);
    assert_eq!(source, "- [ ] a\n");
    assert!(
        codes.iter().any(|c| c == "import-element-dropped"),
        "{codes:?}"
    );
}

#[test]
fn list_spacing_around_a_labeled_box() {
    let items = concat!(
        r#"<li><label><input type="checkbox"></label><div><p>a</p></div></li>"#,
        r#"<li><label><input type="checkbox"></label><div><p>b</p></div></li></ul>"#,
    );
    let tight = format!(r#"<ul data-type="taskList">{items}"#);
    assert_eq!(tiptap(&tight), ("- [ ] a\n- [ ] b\n".into(), vec![]));
    let loose = format!("<ul data-carve-loose>{items}");
    assert_eq!(tiptap(&loose), ("- [ ] a\n\n- [ ] b\n".into(), vec![]));
}

#[test]
fn a_body_div_of_text_is_no_bare_run_for_data_carve_loose() {
    let items = concat!(
        r#"<li data-checked="true" data-type="taskItem"><label><input type="checkbox" checked></label><div>a</div></li>"#,
        r#"<li data-checked="true" data-type="taskItem"><label><input type="checkbox" checked></label><div>a</div></li></ul>"#,
    );
    let loose = format!("<ul data-carve-loose>{items}");
    assert_eq!(tiptap(&loose), ("- [x] a\n\n- [x] a\n".into(), vec![]));
}
