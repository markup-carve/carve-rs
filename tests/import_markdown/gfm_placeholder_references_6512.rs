//! A character that stands in for another while comrak reads must not be one that a character reference spells.

use carve::api::{Carve, ImportFormat, ImportOptions};

fn import(input: &str) -> String {
    Carve::new()
        .import_document(input, &ImportOptions::new(ImportFormat::Gfm))
        .expect("import")
        .source
}

#[test]
fn a_reference_to_a_stand_in_keeps_its_character() {
    for (input, kept) in [
        ("&Vert; \\\\|\n", "\u{2016} "),
        ("&#x2016; \\\\|\n", "\u{2016} "),
        ("‖⁑⸗※ &dagger; \\\\|\n", "‖⁑⸗※ † "),
        ("‖⁑⸗※ &#8224;&Dagger; \\\\|\n", "‖⁑⸗※ †‡ "),
        ("| a |\n|---|\n| &Vert; \\\\| |\n", "\u{2016} "),
        ("x[^a\\]b] &sect;\n\n[^a\\]b]: N\n", " §"),
        ("www.a.b/\u{2069} &#x206A;\n", " \u{206a}"),
    ] {
        let source = import(input);
        assert!(source.contains(kept), "{input:?}: {source:?}");
    }
}

#[test]
fn references_in_code_do_not_use_up_the_stand_ins() {
    let source = import("x[^a\\]b] `&sect;&para;&curren;&iquest;`\n\n[^a\\]b]: N\n");
    assert!(source.ends_with("]: N\n"), "{source:?}");
    let isolates = "`&#x206A;&#x206B;&#x206C;&#x206D;&#x206E;&#x206F;`";
    let plain = import("www.a.b/\u{2069}x\n");
    let source = import(&format!("www.a.b/\u{2069}x\n\n{isolates}\n"));
    assert_eq!(source, format!("{plain}\n{isolates}\n"));
}
