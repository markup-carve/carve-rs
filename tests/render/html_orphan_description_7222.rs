//! carve#7222: leading HTML descriptions retain their bodies before the term-led list.

use carve::api::{self, ImportOptions, RenderOptions};

fn imported(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).unwrap()
}

fn check(html: &str, expected: &str, repairs: usize) {
    let got = imported(html);
    assert_eq!(got.source, expected, "{html}");
    assert_eq!(
        got.diagnostics
            .iter()
            .filter(|entry| entry.code == "import-structure-repaired")
            .count(),
        repairs,
        "{html}: {:?}",
        got.diagnostics
    );
    let rendered = api::render(&got.source, &RenderOptions::default()).unwrap();
    let tree_rendered = api::render_tree(&got.tree, &RenderOptions::default()).unwrap();
    assert_eq!(rendered, tree_rendered, "{html}");
}

#[test]
fn keeps_orphan_body_and_remaining_list() {
    check(
        "<dl><dd>Orphan</dd><dt>T</dt><dd>D</dd></dl>",
        "Orphan\n\n:: T\n: D\n",
        1,
    );
    check(
        "<dl><dd><dl><dt>x</dt><dd>y</dd></dl></dd><dt>t</dt><dd>d</dd></dl>",
        ":: x\n: y\n\n\n\n:: t\n: d\n",
        1,
    );
}

#[test]
fn handles_groups_multiple_orphans_and_siblings() {
    check(
        "<p>Before</p><dl><div><dd>A</dd><dd>B</dd></div><div><dt>T</dt><dd>D</dd></div></dl><p>After</p>",
        "Before\n\nA\n\nB\n\n:: T\n: D\n\nAfter\n",
        2,
    );
    check("<dl><dd>A</dd><dd><p>B</p></dd></dl>", "A\n\nB\n", 2);
}

#[test]
fn retains_orphan_and_list_metadata() {
    check(
        "<dl><dd id=\"orphan\" lang=\"fr\">Orphan</dd><dt>T</dt><dd>D</dd></dl>",
        "{#orphan :fr}\n:::\nOrphan\n:::\n\n:: T\n: D\n",
        1,
    );
    check(
        "<dl id=\"list\" lang=\"fr\"><dd>Orphan</dd></dl>",
        "{#list :fr}\n:::\nOrphan\n:::\n",
        1,
    );
    check(
        "<dl id=\"list\" lang=\"fr\"><dd>Bonjour</dd><dt>T</dt><dd>D</dd></dl>",
        "{#list :fr}\n:::\nBonjour\n\n:: T\n: D\n:::\n",
        1,
    );
}
