//! 0.1 HTML empty-language import port for carve#7066.
//! The assertion comes from the 0.1.24
//! `carve-grammars/tests/parse-test.js` empty-language test.

use carve::api::{ImportOptions, import_document};

#[test]
fn explicit_empty_html_language_is_kept() {
    let got = import_document(
        "<p><span lang=\"\">text</span></p>",
        &ImportOptions::default(),
    )
    .expect("HTML import");
    assert_eq!(got.source, "[text]{:}\n");
    assert!(got.diagnostics.is_empty(), "{:?}", got.diagnostics);
}

#[test]
fn five_hundred_empty_language_variants_keep_presence() {
    for index in 0..500 {
        let text = format!("word{index}");
        let span = format!("<span lang=\"\">{text}</span>");
        let input = match index % 5 {
            0 => format!("<p>before {span} after</p>"),
            1 => format!("<blockquote><p>before {span} after</p></blockquote>"),
            2 => format!("<ul><li>before {span} after</li></ul>"),
            3 => format!("<div><p>before {span} after</p></div>"),
            _ => format!("<section><p>before {span} after</p></section>"),
        };
        let got = import_document(&input, &ImportOptions::default()).expect("HTML import");
        assert!(
            got.source.contains(&format!("[{text}]{{:}}")),
            "variant {index}: {}",
            got.source
        );
    }
}
