use carve::api::{Carve, ImportOptions};

#[test]
fn reports_each_unspellable_link_in_one_paragraph() {
    let html = "<p><a href=\"x y\"> </a><a href=\"x y\"> </a></p>";
    let imported = Carve::new()
        .import_document(html, &ImportOptions::default())
        .expect("HTML import");
    let losses: Vec<_> = imported
        .diagnostics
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
        let imported = Carve::new()
            .import_document(html, &ImportOptions::default())
            .expect("HTML import");
        let actual: Vec<_> = imported
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "structure-unspellable")
            .map(|entry| entry.path.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(actual, paths, "{html}");
    }
}
