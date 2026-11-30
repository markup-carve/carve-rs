//! 0.1 port regressions in GFM and Djot import. Expected values are carve-js
//! main `importDocument` output.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn import(source: &str, format: ImportFormat) -> String {
    let carve = Carve::new();
    let imported = carve
        .import_from(
            source,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds");
    carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes")
        .output
}

fn check(format: ImportFormat, cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(import(source, format), *expected, "{source:?}");
    }
}

/// carve-rs#5016, 0.1.14 `src/markdown_import/destination_encoding_tests.rs`.
#[test]
fn angle_destinations_keep_their_spaces() {
    check(
        ImportFormat::Gfm,
        &[
            ("[x](< >)\n", "[x](%20)\n"),
            ("![y](< >)\n", "![y](%20)\n"),
            ("[x](< >) ![y](< >)\n", "[x](%20) ![y](%20)\n"),
            ("[x](<a b>)\n", "[x](a%20b)\n"),
            ("[x](< a >)\n", "[x](%20a%20)\n"),
            ("[x](<\t>)\n", "[x](%09)\n"),
            ("[x](< > \"t\")\n", "[x](%20 \"t\")\n"),
            ("[x](< >\n\"t\")\n", "[x](%20 \"t\")\n"),
            ("[x](<&#32;\t>)\n", "[x](%20%09)\n"),
            ("[x](<>)\n", "[x]()\n"),
            ("> - [x](< >)\n", "> - [x](%20)\n"),
            ("[![a](< >)](< b >)\n", "[![a](%20)](%20b%20)\n"),
            (
                "| h |\n|---|\n| [x](< \\| >) |\n",
                "|= h |\n| [x](%20%7C%20) |\n",
            ),
            (
                "| h |\n|---|\n| a \\| [x](< y >) |\n",
                "|= h |\n| a \\| [x](%20y%20) |\n",
            ),
        ],
    );
}

/// carve-rs#5017, 0.1.14 `tests/markdown_import_regressions.rs`
/// `task_markers_take_precedence_over_reference_links` (carve#2273).
#[test]
fn task_boxes_win_over_reference_links() {
    check(
        ImportFormat::Gfm,
        &[
            (
                "- [x] done\n\n[x]: /u \"Title\"\n",
                "- [x] done\n\n[x]: /u \"Title\"\n",
            ),
            ("- [x] done\n", "- [x] done\n"),
            ("- [x]\tdone\n\n[x]: /u\n", "- [x] done\n\n[x]: /u\n"),
            ("1. [x] done\n\n[x]: /u\n", ". [x] done\n\n[x]: /u\n"),
            (
                "- [ ] a\n- [X] b\n\n[X]: /u\n",
                "- [ ] a\n- [x] b\n\n[X]: /u\n",
            ),
            ("- [x] *d*\n\n[x]: /u\n", "- [x] /d/\n\n[x]: /u\n"),
            ("> - [x] d\n\n[x]: /u\n", "> - \\[x] d\n\n[x]: /u\n"),
            ("- [x]d\n\n[x]: /u\n", "- [x]d\n\n[x]: /u\n"),
            ("- [x] \n\n[x]: /u\n", "- [x]\n\n[x]: /u\n"),
        ],
    );
}

/// carve-rs#5018, 0.1.14 `src/djot_migrate/attribute_list_tests.rs`.
#[test]
fn class_assignment_resets_classes_within_its_group() {
    check(
        ImportFormat::Djot,
        &[
            ("word{.a class=b .c}\n", "[word]{.b .c}\n"),
            ("word{.a class=b .c class=d .e}\n", "[word]{.d .e}\n"),
            ("word{.a title=x class=b .c}\n", "[word]{.b .c title=x}\n"),
            ("word{.a\n.md:flex}\n", "[word]{.a class=\"md:flex\"}\n"),
            ("word{.a\n.-dash}\n", "[word]{.a .-dash}\n"),
            ("word{.a\n.md:flex class=b .c}\n", "[word]{.b .c}\n"),
            (
                "word{.a\nclass=b .md:flex}\n",
                "[word]{.b class=\"md:flex\"}\n",
            ),
            ("word{class=a}{class=b}\n", "[word]{.a .b}\n"),
            ("{.a class=b .c}\npara\n", "{.b .c}\npara\n"),
            ("[w]{.a class=\"q r\" .c}\n", "[w]{.q .r .c}\n"),
        ],
    );
}
