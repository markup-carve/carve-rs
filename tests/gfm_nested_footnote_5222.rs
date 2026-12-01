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
