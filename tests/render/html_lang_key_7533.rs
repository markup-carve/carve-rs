//! C2-M-052, C2-M-043: a `lang` that is no language tag is a key (carve#7533, CC-2948 to CC-2951).

use carve::api::{Carve, ImportOptions, RenderOptions, import_document};

fn import(html: &str) -> (String, Vec<String>) {
    let got = import_document(html, &ImportOptions::default()).expect("HTML import");
    let codes = got.diagnostics.iter().map(|d| d.code.to_string()).collect();
    (got.source, codes)
}

fn render(source: &str) -> String {
    Carve::new()
        .render(source, &RenderOptions::default())
        .unwrap()
}

#[test]
fn the_clause_cases_import() {
    let dropped = vec!["import-attribute-dropped".to_string()];
    for (html, source, codes) in [
        (
            "<p>x <span lang=\"en_US\">t</span></p>\n<p lang=\"en_US\">y</p>",
            "x [t]{lang=en_US}\n\n{lang=en_US}\ny\n",
            vec![],
        ),
        (
            "<p title=\"t\" lang=\"C.UTF-8\" id=\"i\">x</p>\n<p title=\"t\" lang=\"de-CH\">y</p>",
            "{#i title=t lang=C.UTF-8}\nx\n\n{:de-CH title=t}\ny\n",
            vec![],
        ),
        (
            "<figure lang=\"en_US\"><blockquote lang=\"de\"><p>x</p></blockquote><figcaption>c</figcaption></figure>",
            "{:de}\n> x\n^ c\n",
            dropped.clone(),
        ),
        (
            "<figure lang=\"de\"><blockquote lang=\"en_US\"><p>x</p></blockquote><figcaption>c</figcaption></figure>",
            "{lang=en_US}\n> x\n^ c\n",
            dropped,
        ),
    ] {
        assert_eq!(import(html), (source.to_string(), codes), "{html}");
    }
}

#[test]
fn a_language_tag_stays_the_language_part() {
    for tag in ["de", "de-CH-1996", "", "12"] {
        let (source, _) = import(&format!("<p lang=\"{tag}\">y</p>"));
        assert_eq!(source, format!("{{:{tag}}}\ny\n"));
    }
}

#[test]
fn every_other_value_reads_back() {
    for value in [
        "en_US", "en.US", "en:US", "en--US", "-en", "en-", "日本", " en", "a b", "x}y", "a&quot;b",
    ] {
        let (source, codes) = import(&format!("<p id=\"i\" lang=\"{value}\" title=\"t\">y</p>"));
        assert!(codes.is_empty(), "{value}: {codes:?}");
        let html = render(&source);
        assert!(html.contains(&format!("lang=\"{value}\"")), "{html}");
    }
}

#[test]
fn a_figure_keeps_its_language_beside_a_block_without_one() {
    let (source, codes) = import(
        "<figure lang=\"en_US\"><blockquote><p>x</p></blockquote><figcaption>c</figcaption></figure>",
    );
    assert_eq!(source, "{lang=en_US}\n> x\n^ c\n");
    assert!(codes.is_empty(), "{codes:?}");
}
