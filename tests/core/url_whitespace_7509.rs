//! C2-M-050: whitespace in an HTML destination or link title is spelled, not refused (carve#7509).

use carve::api::{self, ImportOptions, RenderOptions};

const HINT: &str = "import-whitespace-normalized";
const IGNORED: &str = "import-carrier-ignored";

fn check(html: &str, source: &str, codes: &[&str]) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    let found: Vec<&str> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(result.source, source, "{html}");
    assert_eq!(found, codes, "{html}");
}

#[test]
fn whitespace_in_a_destination_is_spelled() {
    for (value, url) in [
        ("my pic.png", "my%20pic.png"),
        ("a  b", "a%20%20b"),
        ("a\tb", "a%09b"),
        ("a\nb", "a%0Ab"),
        ("a&#13;b", "a%0Db"),
        (" /u ", "/u"),
        ("\n  /u\n", "/u"),
        ("  ", ""),
        ("a\u{a0}b", "a\u{a0}b"),
        ("\u{a0}a", "\u{a0}a"),
    ] {
        check(
            &format!("<p>x <a href=\"{value}\">t</a></p>"),
            &format!("x [t]({url})\n"),
            &[],
        );
        check(
            &format!("<p>x <img src=\"{value}\" alt=\"t\"></p>"),
            &format!("x ![t]({url})\n"),
            &[],
        );
        check(
            &format!("<figure><img src=\"{value}\" alt=\"t\"><figcaption>c</figcaption></figure>"),
            &format!("![t]({url})\n^ c\n"),
            &[],
        );
    }
}

#[test]
fn a_scheme_that_whitespace_hides_is_denied() {
    check(
        "<p>x <a href=\" java\nscript:x\">t</a></p>",
        "x t\n",
        &["import-destination-denied"],
    );
}

#[test]
fn an_autolink_carrier_with_whitespace_in_its_destination_is_ignored() {
    check(
        "<p><a href=\"/o b\" data-carve-autolink>/o b</a></p>",
        "[/o b](/o%20b)\n",
        &[IGNORED],
    );
}

#[test]
fn a_reference_to_a_heading_whose_id_holds_a_space_needs_no_definition() {
    let source = "{id=\"a b\"}\n= Kay\n\n[t][Kay] [Kay][]\n";
    let options = {
        let mut value = RenderOptions::default();
        value.roundtrip = true;
        value
    };
    let html = api::render(source, &options).expect("render");
    check(&html, source, &[]);
    check(
        "<h1 id=\"a b\">Kay</h1><p><a href=\"#a c\" data-carve-ref=\"Kay\">t</a></p>",
        "{id=\"a b\"}\n= Kay\n\n[t][Kay]\n\n[Kay]: #a%20c\n",
        &[],
    );
    check(
        "<p><a href=\"#a c\" data-carve-ref=\"a[b\">t</a></p>",
        "[t](#a%20c)\n",
        &[IGNORED],
    );
    check(
        "<p><a href=\"#a b\" data-carve-ref=\"a[b\">t</a> <a href=\"/else\" data-carve-ref=\"a[b\">u</a> <img src=\"/i j\" alt=\"v\" data-carve-ref=\"a[b\"></p>",
        "[t](#a%20b) [u](/else) ![v](/i%20j)\n",
        &[IGNORED, IGNORED, IGNORED],
    );
}

#[test]
fn a_line_break_in_a_title_is_a_space() {
    for (value, title) in [
        ("a\nb", "a b"),
        ("a\r\nb", "a b"),
        ("a&#13;b", "a b"),
        ("a\n\n b", "a   b"),
        ("a\tb", "a\tb"),
    ] {
        let codes: &[&str] = if value == title { &[] } else { &[HINT] };
        check(
            &format!("<p>x <a href=\"/o\" title=\"{value}\">t</a></p>"),
            &format!("x [t](/o \"{title}\")\n"),
            codes,
        );
        check(
            &format!("<p>x <img src=\"/o\" alt=\"t\" title=\"{value}\"></p>"),
            &format!("x ![t](/o \"{title}\")\n"),
            codes,
        );
        check(
            &format!("<p>x <a href=\"/o\" title=\"{value}\" data-carve-ref=\"k\">t</a></p>"),
            &format!("x [t][k]\n\n[k]: /o \"{title}\"\n"),
            codes,
        );
    }
}

#[test]
fn a_title_is_reported_once_where_the_element_is_read_twice() {
    check(
        "<p><a href=\"/o\" title=\"a\nb\" data-carve-ref=\"a[b\">t</a></p>",
        "[t](/o \"a b\")\n",
        &[HINT, IGNORED],
    );
}

#[test]
fn a_title_is_reported_beside_a_ranged_comment() {
    check(
        "<p><span class=\"comment-start\" data-comment-id=\"1\">n</span><a href=\"/o\" title=\"a\nb\">t</a><span class=\"comment-end\" data-comment-id=\"1\"></span></p>",
        "{#n#}[t](/o \"a b\")\n",
        &["import-structure-repaired", HINT],
    );
}

#[test]
fn each_destination_and_title_reads_back_as_the_imported_tree() {
    let parts = [
        "a", " ", "\t", "\n", "&#13;", "\u{a0}", "(", "#", "%20", "&quot;",
    ];
    let options = RenderOptions::default();
    for first in parts {
        for second in parts {
            for third in parts {
                let value = format!("{first}{second}{third}");
                for html in [
                    format!("<p>x <a href=\"{value}\">t</a></p>"),
                    format!("<p>x <img src=\"{value}\" alt=\"t\"></p>"),
                    format!("<p>x <a href=\"/o\" title=\"{value}\">t</a></p>"),
                ] {
                    let result =
                        api::import_document(&html, &ImportOptions::default()).expect("import");
                    assert!(
                        result.diagnostics.iter().all(|d| d.code == HINT),
                        "{html}: {:?}",
                        result.diagnostics
                    );
                    assert_eq!(
                        api::render(result.source.as_str(), &options).expect("source"),
                        api::render_tree(&result.tree, &options).expect("tree"),
                        "{html}"
                    );
                }
            }
        }
    }
}
