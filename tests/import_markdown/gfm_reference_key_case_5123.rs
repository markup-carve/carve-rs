use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn case_different_reference_uses_its_definition_key() {
    assert_eq!(
        imported("[ref]: /u\n\nSee [REF][] and ![x][ref].\n"),
        "See [REF][ref] and ![x][ref].\n\n[ref]: /u\n"
    );
    assert_eq!(
        imported("[Foo]\n\n[foo]: /url \"title\"\n"),
        "[Foo][foo]\n\n[foo]: /url \"title\"\n"
    );
    assert_eq!(
        imported("![Foo]\n\n[foo]: /i\n"),
        "![Foo][foo]\n\n[foo]: /i\n"
    );
    assert_eq!(
        imported("![foo *bar*]\n\n[foo *bar*]: train.jpg \"train & tracks\"\n"),
        "![foo bar][foo *bar*]\n\n[foo *bar*]: train.jpg \"train & tracks\"\n"
    );
    assert_eq!(imported("[ß]\n\n[SS]: /u\n"), "[ß][SS]\n\n[SS]: /u\n");
}

#[test]
fn matching_text_keeps_its_source_form() {
    for source in [
        "[foo]\n\n[foo]: /u\n",
        "[Foo][]\n\n[Foo]: /u\n",
        "[a  b]\n\n[a b]: /u\n",
        "[a\\]b]\n\n[a\\]b]: /u\n",
    ] {
        assert_eq!(imported(source), source);
    }
}
