use carve::api::ImportOptions;

fn read(input: &str) -> (String, Vec<String>) {
    let result = carve::api::import_document(input, &ImportOptions::default()).unwrap();
    let codes = result
        .diagnostics
        .iter()
        .map(|e| e.code.to_string())
        .collect();
    (result.source, codes)
}

#[test]
fn carve_7363_sole_edge_break_leaves_an_empty_item_comment() {
    let (source, codes) = read("<ul><li><img src=\"javascript:x\" alt=\"\n\"></li></ul>");
    assert_eq!(source, "- %%\n");
    assert_eq!(
        codes,
        ["import-destination-denied", "import-whitespace-normalized"]
    );
}

#[test]
fn carve_7363_interior_break_is_a_soft_break() {
    let (source, codes) = read("<ul><li><img src=\"javascript:x\" alt=\"a\nb\"></li></ul>");
    assert_eq!(source, "- a\n  b\n");
    assert_eq!(codes, ["import-destination-denied"]);
}

#[test]
fn carve_7363_fallback_span_with_attributes_normalizes_breaks() {
    let (edge, codes) =
        read("<ul><li><img src=\"javascript:x\" alt=\"\na\" title=\"tip\"></li></ul>");
    assert_eq!(edge, "- [a]{title=tip}\n");
    assert_eq!(
        codes,
        ["import-destination-denied", "import-whitespace-normalized"]
    );
    let (interior, codes) = read("<p><img src=\"javascript:x\" alt=\"a \n b\" class=\"c\"></p>");
    assert_eq!(interior, "[a\nb]{.c}\n");
    assert_eq!(
        codes,
        ["import-destination-denied", "import-whitespace-normalized"]
    );
}

#[test]
fn carve_7363_caption_figure_and_footnote_keep_the_line() {
    let alt = "<img src=\"javascript:x\" alt=\"a\nb\">";
    let (caption, _) = read(&format!(
        "<table><caption>{alt}</caption><tr><td>c</td></tr></table>"
    ));
    assert_eq!(caption, "| c |\n^ a\n  b\n");
    let (figure, _) = read(&format!(
        "<figure>{alt}<figcaption>cap</figcaption></figure>"
    ));
    assert_eq!(figure, "::: figure\na\nb\n:::\n^ cap\n");
    let (note, _) = read(&format!(
        "<section role=\"doc-endnotes\"><ol><li id=\"fn1\"><p>{alt}</p></li></ol></section>\
         <p><a role=\"doc-noteref\" href=\"#fn1\">1</a></p>"
    ));
    assert!(note.contains("[^1]: a\n  b\n"), "{note}");
}

#[test]
fn carve_7363_fallback_matches_plain_text_across_1000_variants() {
    let wraps = [
        ("<p>", "</p>"),
        ("<ul><li>", "</li></ul>"),
        ("<ol><li>", "</li></ol>"),
        ("<blockquote><p>", "</p></blockquote>"),
        ("<ul><li><p>", "</p></li></ul>"),
    ];
    let alts = [
        "\n", "a\nb", "\na", "a\n", "a\n\nb", " a\nb ", "a\r\nb", "a\tb\nc",
    ];
    for index in 0..1000 {
        let (open, close) = wraps[index % wraps.len()];
        let alt = alts[(index / wraps.len()) % alts.len()];
        let lead = if (index / 40) % 2 == 1 { "x " } else { "" };
        let tail = if (index / 80) % 2 == 1 { " y" } else { "" };
        let (nested, end) = if (index / 160) % 2 == 1 {
            ("<em>", "</em>")
        } else {
            ("", "")
        };
        let shift = "z".repeat((index / 320) % 4);
        let content =
            format!("{shift}{lead}{nested}<img src=\"javascript:x\" alt=\"{alt}\">{end}{tail}");
        let text = format!("{shift}{lead}{nested}{alt}{end}{tail}");
        let (image, codes) = read(&format!("{open}{content}{close}"));
        let (plain, _) = read(&format!("{open}{text}{close}"));
        assert_eq!(image, plain, "{index}: {content}");
        assert!(
            !codes.iter().any(|c| c.ends_with("-unspellable")),
            "{index}: {content}: {codes:?}"
        );
    }
}
