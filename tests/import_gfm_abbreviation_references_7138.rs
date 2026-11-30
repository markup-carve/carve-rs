//! carve#7138: a reference link in a GFM abbreviation expansion resolves
//! against the document's definitions. Expected values are carve-js 837065a2
//! (`gfm-abbreviation-references-7138.test.ts`), the carve-js 0.1.17 output.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

const DEFINITIONS: &str = "[x]: /url \"T\"\n[foo]: /f\n[y]: /i.png";
const WRITTEN: &str = "[x]: /url \"T\"\n\n[foo]: /f\n\n[y]: /i.png\n";

const EXPANSIONS: &[(&str, &str)] = &[
    ("[foo][x]", "[foo][x]"),
    ("[foo][]", "[foo][]"),
    ("[foo]", "[foo][]"),
    ("[Foo][X]", "[Foo][x]"),
    ("![i][y]", "![i][y]"),
    ("![y][]", "![y][y]"),
    ("![y]", "![y][y]"),
    ("[a *b*][x]", "[a /b/][x]"),
    ("[`c`][x]", "[`c`][x]"),
    ("[foo] [x]", "[foo][] [x][]"),
    ("[_u_][foo]", "[/u/][foo]"),
    ("![*alt*][y]", "![alt][y]"),
    (
        "[foo][x] and [x](/inline) `code`",
        "[foo][x] and [x](/inline) `code`",
    ),
    ("[foo][x] *em* [foo][x]", "[foo][x] /em/ [foo][x]"),
];

fn gfm(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("GFM import")
        .source
}

#[test]
fn expansion_reference_links_import_as_released() {
    for &(input, expected) in EXPANSIONS {
        assert_eq!(
            gfm(&format!("*[A]: {input}\n\n{DEFINITIONS}\n\nA\n")),
            format!("*[A]: {expected}\n\nA\n\n{WRITTEN}"),
            "{input:?}"
        );
    }
}

#[test]
fn reported_document_keeps_its_reference_link() {
    assert_eq!(
        gfm("*[A]: [foo][x]\n\n[x]: /url\n\nA\n"),
        "*[A]: [foo][x]\n\nA\n\n[x]: /url\n"
    );
}

#[test]
fn restored_expansion_link_does_not_pair_with_a_later_link() {
    assert_eq!(
        gfm("*[A]: [foo][foo]\n\n[foo]: /f\n\nA [foo][]\n"),
        "*[A]: [foo][foo]\n\nA [foo][]\n\n[foo]: /f\n"
    );
}

#[test]
fn expansion_in_a_quote_and_after_paragraph_text() {
    assert_eq!(
        gfm(&format!(
            "> *[A]: [foo][x]\n\n{DEFINITIONS}\n\nA [foo][x]\n"
        )),
        format!(">\n\n*[A]: [foo][x]\n\nA [foo][x]\n\n{WRITTEN}")
    );
    assert_eq!(
        gfm(&format!("Para\n*[A]: [foo][x]\n\n{DEFINITIONS}\n\nA\n")),
        format!("Para\n\n*[A]: [foo][x]\n\nA\n\n{WRITTEN}")
    );
}
