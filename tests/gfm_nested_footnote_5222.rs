use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn gfm(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn reference_to_a_definition_nested_in_another_note_stays_a_reference() {
    assert_eq!(
        gfm("x[^a]\n\n[^a]: outer[^b]\n\n    [^b]: inner\n"),
        "x[^a]\n\n[^a]: outer[^b]\n\n[^b]: inner\n"
    );
}

#[test]
fn isolate_after_a_url_stays_in_the_link() {
    assert_eq!(
        gfm("see http://foo\u{2069} bar\n"),
        "see [http://foo\u{2069}](http://foo\u{2069}) bar\n"
    );
}

#[test]
fn unreferenced_definition_nested_in_a_note_is_kept() {
    assert_eq!(
        gfm("x[^a]\n[^a]: y[^b\n\n    [^b]: z\n"),
        "x[^a]\n\n[^a]: y[^b\n\n[^b]: z\n"
    );
}

#[test]
fn code_line_in_a_note_is_no_definition() {
    assert_eq!(
        gfm("x[^a]\n\n[^a]: y\n\n        [^b]: example\n\n[^b]\n"),
        "x[^a]\n\n\\[^b]\n\n[^a]: y\n\n  ```\n  [^b]: example\n  ```\n"
    );
}

#[test]
fn one_label_www_host_is_a_link() {
    assert_eq!(gfm("www.foo\n"), "[www.foo](http://www.foo)\n");
    assert_eq!(
        gfm("Visit www.commonmarkorg.\n"),
        "Visit [www.commonmarkorg](http://www.commonmarkorg).\n"
    );
    assert_eq!(
        gfm("(www.foo) awww.no www.a_b\n"),
        "([www.foo](http://www.foo)) awww.no www.a_b\n"
    );
    assert_eq!(
        gfm("[www.inlink](u) `www.code`\n"),
        "[www.inlink](u) `www.code`\n"
    );
}
