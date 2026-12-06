//! carve#7425: a line end inside an inline element of an imported stanza. Port of carve-js#6123.
use carve::api::{self, ImportOptions};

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
        .any(|e| e.code.as_str().ends_with("unspellable"))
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
    // C2-M-119: the copies past the budget are not made.
    assert!(import(&html(10_000)).source.len() < 1_100_000);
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
