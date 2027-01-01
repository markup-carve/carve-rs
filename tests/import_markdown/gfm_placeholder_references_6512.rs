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

#[test]
fn a_backslash_in_an_autolink_stays() {
    for held in ["", "\n§¶¤¿\n"] {
        let source = import(&format!("<https://a.b/[^a\\]b]>\n{held}"));
        let html = carve::api::render(&source, &carve::api::RenderOptions::default()).unwrap();
        let link = r#"<p><a href="https://a.b/[^a\]b]">https://a.b/[^a\]b]</a></p>"#;
        assert!(html.starts_with(link), "{source:?}: {html}");
    }
}

#[test]
fn a_pipe_keeps_a_stand_in_where_the_first_ones_are_taken() {
    let held: String = ['\u{2016}', '\u{2051}', '\u{2e17}', '\u{203b}']
        .into_iter()
        .chain('\u{2020}'..='\u{2027}')
        .chain('\u{2030}'..='\u{203c}')
        .chain('\u{203e}'..='\u{2043}')
        .chain('\u{2e00}'..='\u{2e2e}')
        .collect();
    let source = import(&format!("| t |\n|---|\n| a\\\\|b |\n\n{held}\n"));
    assert!(source.contains("| a\\|b |"), "{source:?}");
}

#[test]
fn only_a_link_that_comrak_read_as_an_autolink_keeps_the_backslash() {
    let definition = "\n\n[^a\\]b]: N\n";
    for text in [
        "See `<std:`[^a\\]b]->x",
        "[x](u<ab:)[^a\\]b]>",
        "<ab:\u{1}[^a\\]b]>",
    ] {
        let source = import(&format!("{text}{definition}"));
        assert!(
            source.contains("[^a\\]b]") && source.ends_with("[^a\\]b]: N\n"),
            "{source:?}"
        );
        assert!(!source.contains("\\[^"), "{source:?}");
    }
    for (text, href) in [
        ("[^q <https://a.b/[^a\\]b]>", r"https://a.b/[^a\]b]"),
        ("<https://a.b/[^a\\]b]>", r"https://a.b/[^a\]b]"),
        ("| <https://a.b/[^a\\]b]> |\n|---|", r"https://a.b/[^a\]b]"),
        ("[t](/u[^a\\]b])", "/u[^a]b]"),
    ] {
        let source = import(&format!("{text}{definition}"));
        let html = carve::api::render(&source, &carve::api::RenderOptions::default()).unwrap();
        assert!(
            html.contains(&format!("href=\"{href}\"")),
            "{text}: {source:?}: {html}"
        );
    }
}
