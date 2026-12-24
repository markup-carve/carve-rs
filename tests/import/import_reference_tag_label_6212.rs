//! carve-rs#6212: a reference link keeps its reference when its text holds raw HTML.
use carve::api::{Carve, ImportFormat, ImportOptions};

const DEFINITION: &str = "\n\n[ref]: https://x.example/a\n";

fn source(label: &str, format: ImportFormat) -> String {
    Carve::new()
        .import_document(&format!("{label}{DEFINITION}"), &ImportOptions::new(format))
        .expect("import")
        .source
}

#[test]
fn the_reproduction_keeps_its_references() {
    assert_eq!(
        source(
            "[<br/>x][ref], [<!-- c -->y][ref] and [<img src=\"z\" alt=\"a > b\">][ref]",
            ImportFormat::Gfm
        ),
        format!(
            "[`<br/>`{{=html}}x][ref], [`<!-- c -->`{{=html}}y][ref] and [`<img src=\"z\" alt=\"a > b\">`{{=html}}][ref]{DEFINITION}"
        )
    );
}

#[test]
fn a_label_counts_the_tags_the_import_keeps_raw() {
    let cases = [
        ("`<i>`", "`<i>`"),
        ("*`<i>`*", "/`<i>`/"),
        ("`<i>` <i>x</i>", "`<i>` /x/"),
        (
            "<img src=\"a?x=1&amp;b=2\">",
            "`<img src=\"a?x=1&amp;b=2\">`{=html}",
        ),
        (
            "<img alt=\"x  \ny\" src=z>",
            "`<img alt=\"x\ny\" src=z>`{=html}",
        ),
        ("<?p x?>x", "`<?p x?>`{=html}x"),
        ("`a`<br>", "`a`{%%}`<br>`{=html}"),
        (
            "<b><i>x</b></i>",
            "`<b>`{=html}`<i>`{=html}x`</b>`{=html}`</i>`{=html}",
        ),
    ];
    for (label, content) in cases {
        assert_eq!(
            source(&format!("[{label}][ref]"), ImportFormat::Gfm),
            format!("[{content}][ref]{DEFINITION}"),
            "{label:?}"
        );
    }
}

#[test]
fn a_link_split_by_a_tag_takes_no_reference_of_a_later_link() {
    for split in ["<b>[x</b>y][one]", "[x<b>y][one]</b>"] {
        let input = format!("{split} [xy][two]\n\n[one]: /u \"one\"\n[two]: /u \"two\"\n");
        let got = Carve::new()
            .import_document(&input, &ImportOptions::new(ImportFormat::Gfm))
            .expect("import")
            .source;
        assert!(got.contains("[xy][two]"), "{input:?}: {got}");
    }
}

#[test]
fn alt_text_drops_raw_html_and_keeps_the_reference() {
    for format in [ImportFormat::Markdown, ImportFormat::Gfm] {
        for label in ["a<!-- c -->b", "a<br>b", "a<b>b</b>", "a<i>b"] {
            assert_eq!(
                source(&format!("![{label}][ref]"), format),
                format!("![ab][ref]{DEFINITION}"),
                "{format:?} {label:?}"
            );
        }
    }
}

#[test]
fn an_abbreviation_with_an_angle_bracket_in_its_title_keeps_the_reference() {
    let got = source("[<abbr title=\"a > b\">X</abbr>][ref]", ImportFormat::Gfm);
    assert!(got.contains(&format!("][ref]{DEFINITION}")), "{got}");
}

#[test]
fn markdown_keeps_a_pair_raw_that_gfm_reads_as_markup() {
    assert_eq!(
        source("[<b>x</b>][ref]", ImportFormat::Markdown),
        format!("[`<b>`{{=html}}x`</b>`{{=html}}][ref]{DEFINITION}")
    );
    assert_eq!(
        source("[<b>x</b>][ref]", ImportFormat::Gfm),
        format!("[*x*][ref]{DEFINITION}")
    );
}
