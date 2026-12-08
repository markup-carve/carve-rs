use carve::api::{self, Carve, Entry, ImportOptions, WriteOptions};

/// The writer's record of the imported tree with the destination `x y`, which an import spells (C2-M-050).
fn written(html: &str) -> Vec<Entry> {
    let imported = api::import_document(html, &ImportOptions::default()).expect("HTML import");
    let json = api::encode_tree(&imported.tree).replace("x%20y", "x y");
    let tree = api::decode_tree(&json, &api::TreeReadOptions::default()).expect("tree");
    Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("written")
        .diagnostics
}

#[test]
fn reports_each_unspellable_link_in_one_paragraph() {
    let html = "<p><a href=\"x y\"> </a><a href=\"x y\"> </a></p>";
    let losses: Vec<_> = written(html)
        .iter()
        .map(|entry| format!("{} {}", entry.code, entry.path.as_deref().unwrap_or("")))
        .collect();
    assert_eq!(
        losses,
        [
            "structure-unspellable /children/0/children/0",
            "structure-unspellable /children/0/children/1",
        ]
    );
}

#[test]
fn reports_each_link_with_text_and_container_context() {
    let cases: [(&str, [&str; 2]); 3] = [
        (
            "<p>a<a href=\"x y\"> </a><a href=\"x y\"> </a></p>",
            ["/children/0/children/1", "/children/0/children/2"],
        ),
        (
            "<p><a href=\"x y\"> </a>v<a href=\"x y\"> </a></p>",
            ["/children/0/children/0", "/children/0/children/2"],
        ),
        (
            "<blockquote><p><a href=\"x y\"> </a><a href=\"x y\"> </a></p></blockquote>",
            [
                "/children/0/children/0/children/0",
                "/children/0/children/0/children/1",
            ],
        ),
    ];
    for (html, paths) in cases {
        let actual: Vec<_> = written(html)
            .into_iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .map(|entry| entry.path.unwrap_or_default())
            .collect();
        assert_eq!(actual, paths, "{html}");
    }
}
