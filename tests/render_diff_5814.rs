use carve::api::{self, Options};
use std::fmt::Write as _;

#[test]
fn a_changed_late_note_reference_keeps_its_document_number() {
    let mut references = String::new();
    let mut definitions = String::new();
    for n in 0..64 {
        write!(references, "Claim {n}[^n{n}].\n\n").expect("string write");
        write!(definitions, "[^n{n}]: Note {n}.\n\n").expect("string write");
    }
    let before = format!("{references}{definitions}");
    let after = format!(
        "{}{}",
        references.replace("Claim 63[^n63].", "Claim 63[^n63]!"),
        definitions
    );
    let opts = Options::default();
    let old = api::parse(&before, &opts).expect("before parses");
    let next = api::parse(&after, &opts).expect("after parses");
    let html = api::render_diff(&old, &next, &opts).expect("diff renders");

    assert!(html.contains("<p>Claim 63<a id=\"fnref64\" href=\"#fn64\" role=\"doc-noteref\"><sup>64</sup></a><del class=\"carve-diff\">.</del><ins class=\"carve-diff\">!</ins></p>"));
    assert_eq!(html.matches("<section role=\"doc-endnotes\"").count(), 1);
    assert!(html.contains("<li id=\"fn64\">"));
}
