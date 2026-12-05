//! C2-H-186: an HTML form carrier survives only when its written form reads
//! back as a reference of that form with its key.

use carve::api::{self, ImportOptions};

fn import(html: &str) -> (String, Vec<String>) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    (
        result.source,
        result
            .diagnostics
            .into_iter()
            .map(|d| d.code.to_string())
            .collect(),
    )
}

#[test]
fn mismatched_links_and_images_use_full_form() {
    for form in ["collapsed", "shortcut"] {
        let link =
            format!("<p>a <a data-carve-ref=\"u\" data-carve-ref-{form} href=\"/u\">x</a> b</p>");
        assert_eq!(
            import(&link),
            (
                "a [x][u] b\n\n[u]: /u\n".into(),
                vec!["import-carrier-ignored".into()]
            )
        );
        let image = format!(
            "<p>a <img data-carve-ref=\"u\" data-carve-ref-{form} src=\"/u\" alt=\"x\"> b</p>"
        );
        assert_eq!(
            import(&image),
            (
                "a ![x][u] b\n\n[u]: /u\n".into(),
                vec!["import-carrier-ignored".into()]
            )
        );
    }
}

#[test]
fn nested_and_break_labels_are_checked_after_import() {
    assert_eq!(
        import("<p>a <a data-carve-ref=\"u\" data-carve-ref-collapsed href=\"/u\"><br></a> b</p>"),
        (
            "a [\\\n][u] b\n\n[u]: /u\n".into(),
            vec!["import-carrier-ignored".into()]
        )
    );
    assert_eq!(
        import(
            "<p>a <a data-carve-ref=\"u\" data-carve-ref-collapsed href=\"/u\"><em></em></a> b</p>"
        ),
        (
            "a [][u] b\n\n[u]: /u\n".into(),
            vec!["import-carrier-ignored".into()]
        )
    );
    assert_eq!(
        import(
            "<p><a href=\"/u\" data-carve-ref=\"*x*\" data-carve-ref-collapsed><strong>x</strong></a></p>"
        ),
        ("[*x*][]\n\n[*x*]: /u\n".into(), vec![])
    );
    assert_eq!(
        import("<p><a href=\"/u\" data-carve-ref=\"a -- b\" data-carve-ref-shortcut>a – b</a></p>"),
        (
            "[a – b][a -- b]\n\n[a -- b]: /u\n".into(),
            vec!["import-carrier-ignored".into()]
        )
    );
}

#[test]
fn shortcut_requires_a_written_definition() {
    assert_eq!(
        import("<p><a data-carve-ref=\"x\" data-carve-ref-shortcut>x</a></p>"),
        ("[x][x]\n".into(), vec!["import-carrier-ignored".into()])
    );
    assert_eq!(
        import(
            "<section id=\"Foo\"><h1>Foo</h1><p><a href=\"#Foo\" data-carve-ref=\"Foo\" data-carve-ref-collapsed>Foo</a> and <a href=\"#Foo\" data-carve-ref=\"Foo\" data-carve-ref-shortcut>Foo</a></p></section>"
        ),
        (
            "{#Foo}\n= Foo\n\n[Foo][] and [Foo][Foo]\n".into(),
            vec!["import-carrier-ignored".into()]
        )
    );
}

#[test]
fn repaired_lone_image_takes_block_role() {
    assert_eq!(
        import(
            "<blockquote><p><img data-carve-ref=\"u\" data-carve-ref-shortcut src=\"/u\" alt=\"x\"></p></blockquote>"
        ),
        (
            "> ![x][u]\n\n[u]: /u\n".into(),
            vec!["import-carrier-ignored".into()]
        )
    );
    assert_eq!(
        import(
            "<ul><li><img data-carve-ref=\"u\" data-carve-ref-shortcut src=\"/u\" alt=\"u\"></li></ul>"
        ),
        ("- ![u]\n\n[u]: /u\n".into(), vec![])
    );
}

#[test]
fn simple_wrapped_labels_keep_their_forms() {
    for (tag, mark) in [("strong", "*"), ("em", "/")] {
        for form in ["collapsed", "shortcut"] {
            let html = format!(
                "<p><a href=\"/u\" data-carve-ref=\"{mark}r 1{mark}\" data-carve-ref-{form}><{tag}>r 1</{tag}></a></p>"
            );
            let suffix = if form == "collapsed" { "[]" } else { "" };
            assert_eq!(
                import(&html),
                (
                    format!("[{mark}r 1{mark}]{suffix}\n\n[{mark}r 1{mark}]: /u\n"),
                    vec![]
                )
            );
        }
    }
}

#[test]
fn mismatched_simple_wrapper_still_repairs() {
    assert_eq!(
        import(
            "<p><a href=\"/u\" data-carve-ref=\"other\" data-carve-ref-collapsed><strong>r 1</strong></a></p>"
        ),
        (
            "[*r 1*][other]\n\n[other]: /u\n".into(),
            vec!["import-carrier-ignored".into()]
        )
    );
}
