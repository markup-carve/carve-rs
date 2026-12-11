//! C2-H-185: a `data-carve-ref` that would define its key with an empty destination is ignored (carve#7510).

use carve::api::{self, Carve, ImportOptions, RenderOptions};

const IGNORED: &str = "import-carrier-ignored";

fn check(html: &str, source: &str, codes: &[&str]) {
    let result = api::import_document(html, &ImportOptions::default()).expect("import");
    let found: Vec<String> = result
        .diagnostics
        .into_iter()
        .map(|d| d.code.to_string())
        .collect();
    assert_eq!(result.source, source, "{html}");
    assert_eq!(found, codes, "{html}");
}

#[test]
fn an_element_that_defines_nothing_is_inline() {
    for (element, source) in [
        ("<a href=\"\" data-carve-ref=\"k\">t</a>", "[t]()"),
        (
            "<a href=\"\" data-carve-ref=\"k\" data-carve-ref-collapsed>k</a>",
            "[k]()",
        ),
        ("<img src=\"\" alt=\"t\" data-carve-ref=\"k\">", "![t]()"),
        (
            "<img src=\"\" alt=\"k\" data-carve-ref=\"k\" data-carve-ref-shortcut>",
            "![k]()",
        ),
    ] {
        check(
            &format!("<p>x {element}</p>"),
            &format!("x {source}\n"),
            &[IGNORED],
        );
    }
}

#[test]
fn a_reference_with_a_denied_destination_reads_back() {
    let html = Carve::new()
        .render("[t][k] ![i][k] [k][]\n\n[k]: javascript:a\n", &{
            let mut value = RenderOptions::default();
            value.roundtrip = true;
            value
        })
        .expect("render");
    check(&html, "[t]() ![i]() [k]()\n", &[IGNORED; 3]);
}

#[test]
fn the_next_element_with_a_destination_defines_the_key() {
    check(
        "<p><a href=\"\" data-carve-ref=\"k\">t</a> <a href=\"/o\" data-carve-ref=\"k\">u</a></p>",
        "[t]() [u][k]\n\n[k]: /o\n",
        &[IGNORED],
    );
}

#[test]
fn a_reference_without_a_destination_attribute_stays() {
    check("<p>x <a data-carve-ref=\"k\">t</a></p>", "x [t][k]\n", &[]);
}

/// C2-H-192: a later element resolves through the definition.
#[test]
fn a_later_element_does_not_read_its_own_destination() {
    for url in ["/v", "", "#v"] {
        check(
            &format!(
                "<p><a href=\"/u\" data-carve-ref=\"r\">a</a> <a href=\"{url}\" data-carve-ref=\"r\">b</a> <img src=\"{url}\" alt=\"c\" data-carve-ref=\"r\"></p>"
            ),
            "[a][r] [b][r] ![c][r]\n\n[r]: /u\n",
            &[],
        );
    }
}

#[test]
fn an_ignored_carrier_leaves_each_element_its_own_destination() {
    check(
        "<p><a href=\"/o\" data-carve-ref=\"a[b\">t</a> <a href=\"/p\" data-carve-ref=\"a[b\">t</a> <img src=\"/q\" alt=\"z\" data-carve-ref=\"a[b\"></p>",
        "[t](/o) [t](/p) ![z](/q)\n",
        &[IGNORED; 3],
    );
}
