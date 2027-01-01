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
