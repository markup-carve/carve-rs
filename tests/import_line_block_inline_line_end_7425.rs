//! carve#7425: a line end inside an inline element of an imported stanza. Port of carve-js#6123.
use carve::api::{self, Error, ImportOptions};

const OPEN: &str = "<div class=\"line-block\" data-carve-line-block=\"\">";

fn stanza(html: &str) -> String {
    format!("{OPEN}<p>{html}</p></div>")
}

fn import(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).expect(html)
}

/// The entries the command line refuses the import for.
fn unspellable(got: &api::Imported) -> bool {
    got.diagnostics
        .iter()
        .any(|e| e.code.ends_with("unspellable"))
}

fn check(html: &str, body: &str, codes: &[&str]) {
    let got = import(&stanza(html));
    assert_eq!(got.source, format!("::: |\n{body}\n:::\n"), "{html}");
    let found: Vec<&str> = got.diagnostics.iter().map(|e| e.code.as_str()).collect();
    assert_eq!(found, codes, "{html}");
}

#[test]
fn a_line_end_splits_the_element() {
    check("<em>a\nb</em>", "/a/\n/b/", &[]);
    check("<em>a<br>b</em>", "/a/\n/b/", &[]);
    check("<em>a\n</em>b", "/a/\nb", &[]);
    check(
        "x <em>a<br>\nb</em> y",
        "x /a/\n/b/ y",
        &["import-whitespace-normalized"],
    );
}

#[test]
fn each_copy_keeps_the_fields_and_the_first_the_id() {
    check(
        "<em id=\"i\" class=\"c\">a\nb</em>",
        "/a/{#i .c}\n/b/{.c}",
        &[],
    );
    check("<em id=\"i\"><br>a<br>b</em>", "\\\n/a/{#i}\n/b/", &[]);
    check(
        "<a href=\"u\" title=\"t\" id=\"i\">a<br>b</a>",
        "[a](u \"t\"){#i}\n[b](u \"t\")",
        &[],
    );
    check(
        "<em><strong id=\"k\">a\nb<br>c</strong>\nd</em> e",
        "/*a*{#k}/\n/*b*/\n/*c*/\n/d/ e",
        &[],
    );
}

#[test]
fn an_element_of_line_ends_only_is_an_empty_one() {
    check("a<span id=\"x\"><br></span>b", "a[]{#x}\nb", &[]);
    check("a<em><br></em>b", "a\nb", &[]);
    check(
        "a<em id=\"x\"><br></em>b",
        "a\nb",
        &["import-structure-repaired"],
    );
}

#[test]
fn a_split_reference_is_checked_per_copy_and_reported_once() {
    let link = |key: &str| {
        format!("<a href=\"/u\" data-carve-ref=\"{key}\" data-carve-ref-collapsed=\"\">a\nb</a>")
    };
    let both = import(&stanza(&link("a b")));
    assert_eq!(both.source, "::: |\n[a][a b]\n[b][a b]\n:::\n\n[a b]: /u\n");
    assert_eq!(both.diagnostics.len(), 1);
    // The first copy still spells the key.
    let one = import(&stanza(&link("a")));
    assert_eq!(one.source, "::: |\n[a][]\n[b][a]\n:::\n\n[a]: /u\n");
    assert_eq!(one.diagnostics.len(), 1);
}

#[test]
fn elements_outside_a_stanza_stay_whole() {
    let got = import(&format!("{}<p><em>a\nb</em></p>", stanza("<em>a\nb</em>")));
    assert_eq!(got.source, "::: |\n/a/\n/b/\n:::\n\n/a\nb/\n");
}

#[test]
fn the_copies_count_against_max_nodes() {
    let html = stanza(&format!("<em>{}b</em>", "a\n".repeat(50)));
    let run = |max| {
        api::Carve::default().import_document_with_node_budget(
            &html,
            &ImportOptions::default(),
            &api::LossOptions::default(),
            max,
        )
    };
    assert!(matches!(run(20), Err(Error::ImportLimit)));
    assert!(run(1000).is_ok());
}

#[test]
fn the_copies_stay_within_the_derived_text_budget() {
    let attribute = "t".repeat(20_000);
    let html = |lines: usize| {
        stanza(&format!(
            "<em title=\"{attribute}\">{}b</em>",
            "a\n".repeat(lines)
        ))
    };
    assert!(import(&html(40)).source.len() > 800_000);
    let refused = api::import_document(&html(10_000), &ImportOptions::default());
    assert!(matches!(refused, Err(Error::ImportInput { .. })));
}

#[test]
fn nested_variants_import_without_a_refusal() {
    let tags = [
        ("<em>", "</em>"),
        ("<strong id=\"i\" class=\"c\">", "</strong>"),
        ("<a href=\"u\">", "</a>"),
        ("<span lang=\"de\">", "</span>"),
        ("<kbd>", "</kbd>"),
        ("<em><del>", "</del></em>"),
    ];
    let heads = ["", "a", "a&nbsp;&nbsp;", "<code>c</code>"];
    let tails = ["", "b", "<u>b</u>\nc"];
    let frames = [("", ""), ("x ", " y"), ("x<br>", "<br>y"), ("x\n", "\ny")];
    let mut count = 0;
    for (open, close) in tags {
        for end in ["\n", "<br>", "<br>\n", "\n<br>", "<br><br>"] {
            for (head, tail) in heads.iter().flat_map(|h| tails.iter().map(move |t| (h, t))) {
                for (before, after) in frames {
                    let html = format!("{before}{open}{head}{end}{tail}{close}{after}");
                    let got = import(&stanza(&html));
                    assert!(!unspellable(&got), "{html}: {}", got.source);
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 1440);
}
