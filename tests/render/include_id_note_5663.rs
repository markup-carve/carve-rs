//! carve-rs#5663: an include writes no element, so its authored id does not
//! push a footnote or admonition id to a suffix.

use carve::lint::{LintOptions, lint};

fn html(src: &str) -> String {
    carve::render(src, &carve::RenderOptions::default())
}

#[test]
fn unexpanded_include_id_leaves_note_id_free() {
    let out = html("{#fn1}\n{{ missing.txt }}\n\na[^x]\n\n[^x]: n\n");
    assert!(out.contains("<li id=\"fn1\">"), "{out}");
    assert!(out.contains("href=\"#fn1\""), "{out}");
    assert!(!out.contains("fn1-2"), "{out}");

    let mark = html("{#fnref1}\n{{ missing.txt }}\n\na[^x]\n\n[^x]: n\n");
    assert!(mark.contains("id=\"fnref1\" href=\"#fn1\""), "{mark}");

    let adm = html("{#adm-1}\n{{ missing.txt }}\n\n::: note \"Title\"\nbody\n:::\n");
    assert!(adm.contains("adm-1") && !adm.contains("adm-1-2"), "{adm}");
}

#[test]
fn unexpanded_include_id_is_no_fragment_target_for_notes() {
    let source = "{#fn1}\n{{ missing.txt }}\n\na[^x] [go](#fn1) [g2](#fn1-2)\n\n[^x]: n\n";
    let broken: Vec<_> = lint(source, &LintOptions::default())
        .into_iter()
        .filter(|finding| finding.code == "broken-fragment-link")
        .map(|finding| finding.message)
        .collect();
    assert_eq!(broken.len(), 1, "{broken:?}");
    assert!(broken[0].contains("#fn1-2"), "{broken:?}");
}

#[test]
fn unexpanded_include_id_is_no_fragment_target() {
    let broken: Vec<_> = lint(
        "{#foo}\n{{ missing.txt }}\n\n[x](#foo)\n",
        &LintOptions::default(),
    )
    .into_iter()
    .filter(|finding| finding.code == "broken-fragment-link")
    .collect();
    assert_eq!(broken.len(), 1, "{broken:?}");
}
