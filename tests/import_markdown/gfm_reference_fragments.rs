//! A reference definition gets the heading's own spelling and the report (carve#3323).

use carve::api::{Carve, ImportFormat, ImportOptions};

fn imported(source: &str) -> (String, Vec<String>) {
    let result = Carve::new()
        .import_document(source, &ImportOptions::new(ImportFormat::Gfm))
        .unwrap();
    let paths = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "link-fragment-case-rewritten")
        .map(|entry| {
            let record = serde_json::to_value(entry).unwrap();
            record["path"].as_str().unwrap().to_owned()
        })
        .collect();
    (result.source, paths)
}

fn check(input: &str, source: &str, paths: &[&str]) {
    let (actual, reported) = imported(input);
    assert_eq!(actual, source, "{input:?}");
    assert_eq!(reported, paths, "{input:?}");
}

#[test]
fn the_definition_is_rewritten_and_reported_once() {
    check(
        "# Hello\n\n[go][r]\n\n[r]: #hello\n",
        "= Hello\n\n[go][r]\n\n[r]: #Hello\n",
        &["/children/2"],
    );
    check(
        "# Hello\n\n![x][i] [go][r] [r][] [r]\n\n[r]: #hello\n[i]: #HELLO \"t\"\n",
        "= Hello\n\n![x][i] [go][r] [r][] [r]\n\n[r]: #Hello\n\n[i]: #Hello \"t\"\n",
        &["/children/2", "/children/3"],
    );
    check(
        "# Hello\n\n| [a][r] |\n|---|\n\n[r]: #hello\n",
        "= Hello\n\n|= [a][r] |\n\n[r]: #Hello\n",
        &["/children/2"],
    );
}

#[test]
fn an_unused_definition_follows_and_an_unclear_one_stays() {
    check(
        "# Hello\n\n[u]: #hellO\n[n]: #nope\n",
        "= Hello\n\n[u]: #Hello\n\n[n]: #nope\n",
        &["/children/1"],
    );
    check(
        "# Foo\n\n# FOO\n\n[a][r]\n\n[r]: #foo\n",
        "= Foo\n\n= FOO\n\n[a][r]\n\n[r]: #foo\n",
        &[],
    );
}

#[test]
fn a_published_heading_id_is_the_one_that_fragments_match() {
    let mut options = ImportOptions::new(ImportFormat::Gfm);
    options.preserve_heading_ids = Some(vec!["hello".to_owned()]);
    let result = Carve::new()
        .import_document("# Hello\n\n[go][r] [in](#Hello)\n\n[r]: #hello\n", &options)
        .unwrap();
    assert_eq!(
        result.source,
        "{#hello}\n= Hello\n\n[go][r] [in](#hello)\n\n[r]: #hello\n"
    );
}

#[test]
fn inline_notes_and_abbreviations_of_the_finished_tree_count() {
    let mut options = ImportOptions::new(ImportFormat::Gfm);
    options.dialect.inline_footnotes = true;
    let result = Carve::new()
        .import_document("# Fn1\n\ntext^[note] [go][r]\n\n[r]: #fn1\n", &options)
        .unwrap();
    assert_eq!(result.source, "= Fn1\n\ntext^[note] [go][r]\n\n[r]: #fn1\n");
    check(
        "# Hello\n\nABC [a](#hello)\n\n*[ABC]: x\n",
        "= Hello\n\nABC [a](#Hello)\n\n*[ABC]: x\n",
        &["/children/1/children/2"],
    );
}
