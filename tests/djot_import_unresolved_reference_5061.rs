//! carve-rs#5061, port of carve-js#5909: Djot import keeps an unresolved reference link or image as 0.1 did.
//! Expected outputs are carve-js main.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, WriteOptions};

fn import(source: &str) -> String {
    let carve = Carve::new();
    let imported = carve
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("the import succeeds");
    carve
        .write_with_diagnostics(&imported.tree, &WriteOptions::default())
        .expect("the imported tree writes")
        .output
}

#[test]
fn an_unresolved_reference_keeps_its_source() {
    let cases = [
        ("[x][zz]\n", "[x][zz]\n"),
        (
            "![alt text][missing]\n\n[link text][missing]\n",
            "![alt text][missing]\n\n[link text][missing]\n",
        ),
        ("[x][]\n", "[x][]\n"),
        ("[*a* b][] and [*a*][m]\n", "[*a* b][] and [*a*][m]\n"),
        ("![a *b*][]\n", "![a b][]\n"),
        ("[t][MiSSing]{.c}\n", "[t][MiSSing]{.c}\n"),
        ("[x][ ] ![*a*][ ]\n", "[x][ ] ![a][ ]\n"),
        ("> [x][y] `c`\n", "> [x][y] `c`\n"),
        ("| [a][b] | `c` |\n", "| [a][b] | `c` |\n"),
        ("t[^n]\n\n[^n]: [q][r]\n", "t[^n]\n\n[^n]: [q][r]\n"),
        (
            "[t][toString] ![a][constructor]\n",
            "[t][toString] ![a][constructor]\n",
        ),
    ];
    for (source, expected) in cases {
        assert_eq!(import(source), expected, "{source:?}");
    }
}

#[test]
fn a_resolved_reference_is_unchanged() {
    assert_eq!(import("[x][y] [z][]\n\n[y]: /u\n"), "[x](/u) [z][]\n");
}
