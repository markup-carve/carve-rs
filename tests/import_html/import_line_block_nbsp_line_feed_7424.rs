//! carve#7424: a no-break space run before a line feed in an imported stanza. Port of carve-js#6120.
use carve::api::{self, ImportOptions};

const OPEN: &str = "<div class=\"line-block\" data-carve-line-block=\"\">";

fn import(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).expect("import")
}

#[test]
fn no_break_space_run_before_a_line_feed_keeps_its_hard_break() {
    // CC-2827
    let got = import(&format!("{OPEN}<p>a&nbsp;&nbsp;\nb</p></div>"));
    assert_eq!(got.source, "::: |\na  \\\nb\n:::\n");
    assert!(got.diagnostics.is_empty());
    let br = import(&format!("{OPEN}<p>a&nbsp;&nbsp;<br>b</p></div>"));
    let tree = |t| {
        api::encode_tree_with(t, {
            let mut value = api::EncodeOptions::default();
            value.positions = false;
            value
        })
    };
    assert_eq!(tree(&got.tree), tree(&br.tree));
}

#[test]
fn run_at_the_end_of_a_stanza_stays_dropped() {
    let got = import(&format!("{OPEN}<p>a&nbsp;&nbsp;</p></div>"));
    assert_eq!(got.source, "::: |\na\n:::\n");
}

#[test]
fn line_feed_and_br_after_a_run_read_alike_in_448_variants() {
    let heads = [
        "a",
        "a b",
        "<em>e</em>",
        "<em>e&nbsp;&nbsp;</em>",
        "x<br>a",
        "&nbsp;&nbsp;a",
        "<code>c</code>",
        "a&nbsp;",
    ];
    let runs = [
        "&nbsp;&nbsp;",
        "&nbsp;&nbsp;&nbsp;",
        "&nbsp;",
        "\u{a0}\u{a0}",
    ];
    let tails = [
        "b",
        "<strong>b</strong>",
        "b&nbsp;&nbsp;\nc",
        "b<br>c",
        "&nbsp;&nbsp;b",
        "<!--c-->b",
        "b\n",
    ];
    let wraps = [("", ""), ("<blockquote>", "</blockquote>")];
    let mut count = 0;
    for head in heads {
        for run in runs {
            for tail in tails {
                for (open, close) in wraps {
                    let html =
                        |sep| format!("{open}{OPEN}<p>{head}{run}{sep}{tail}</p></div>{close}");
                    let feed = import(&html("\n"));
                    assert_eq!(feed.source, import(&html("<br>")).source, "{}", html("\n"));
                    assert!(
                        !feed
                            .diagnostics
                            .iter()
                            .any(|e| e.code == "structure-unspellable")
                    );
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 448);
}
