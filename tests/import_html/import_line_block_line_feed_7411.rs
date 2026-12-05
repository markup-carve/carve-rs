//! carve#7411 and carve-rs#5320: the line feeds of an imported line-block stanza and the range of a text node that
//! ends in CRLF. Port of carve-js#6114; the expected sources and entries are the Expected sections of the tickets and
//! CC-2821 and CC-2822 of markup-carve/carve#7419.
use carve::api::{self, ImportOptions};

const OPEN: &str = "<div class=\"line-block\" data-carve-line-block=\"\">";

/// The code and the range of a diagnostic.
type Found = (String, Option<(usize, usize)>);

fn import(html: &str, raw_html: bool) -> (String, Vec<Found>) {
    let options = {
        let mut value = ImportOptions::default();
        value.raw_html = raw_html;
        value
    };
    let got = api::import_document(html, &options).expect("import");
    let entries = got
        .diagnostics
        .iter()
        .map(|e| {
            (
                e.code.to_string(),
                e.range.map(|r| (r.start_offset, r.end_offset)),
            )
        })
        .collect();
    (got.source, entries)
}

fn stanza(body: &str) -> String {
    format!("{OPEN}<p>{body}</p></div>")
}

fn ws(start: usize, end: usize) -> Found {
    (
        "import-whitespace-normalized".to_string(),
        Some((start, end)),
    )
}

#[test]
fn line_feed_at_the_end_of_a_stanza_is_removed_and_reported() {
    // CC-2821
    let (source, entries) = import(&stanza("z\n"), false);
    assert_eq!(source, "::: |\nz\n:::\n");
    assert_eq!(entries, vec![ws(52, 54)]);
}

#[test]
fn spaces_before_the_stanza_end_line_feed_keep_their_entry() {
    let (source, entries) = import(&stanza("z \n"), false);
    assert_eq!(source, "::: |\nz\n:::\n");
    assert_eq!(entries, vec![ws(52, 55), ws(52, 55)]);
}

#[test]
fn spaces_read_from_no_break_spaces_stay_before_a_stanza_end_line_feed() {
    // carve#7423: the spaces after the line feed belong to it (C2-M-017), not to the stanza-end count.
    let html = stanza("y&nbsp;&nbsp;\n ");
    let (_, entries) = import(&html, false);
    assert_eq!(entries, vec![ws(52, 67), ws(52, 67)]);
    let got = api::import_document(&html, &ImportOptions::default()).expect("import");
    let tree = api::encode_tree_with(&got.tree, {
        let mut value = api::EncodeOptions::default();
        value.positions = false;
        value
    });
    assert!(tree.contains("\"value\":\"y  \""), "{tree}");
}

#[test]
fn line_feed_inside_a_stanza_ends_the_line() {
    // CC-2822, the source CC-2797 pins after a span.
    let (source, entries) = import(&stanza("z\ny"), false);
    assert_eq!(source, "::: |\nz\ny\n:::\n");
    assert_eq!(entries, vec![]);
}

#[test]
fn line_feed_before_a_br_and_indentation_after_one() {
    assert_eq!(import(&stanza("a\n<br>b"), false).0, "::: |\na\nb\n:::\n");
    let (source, entries) = import(&stanza("\n  z<br>\n  b\n"), false);
    assert_eq!(source, "::: |\nz\nb\n:::\n");
    assert_eq!(
        entries,
        vec![ws(52, 56), ws(52, 56), ws(60, 65), ws(60, 65)]
    );
    // A render writes `<br>` and a line feed, which stays unreported (CC-2168, CC-2171).
    assert_eq!(import(&stanza("a<br>\n<br>\nb"), false).1, vec![]);
}

#[test]
fn whitespace_around_the_line_feed_after_a_br_adds_no_line() {
    for body in ["a<br> \nb", "a<br> \n b", "a<br>\n\n b", "a<br>\t\n \nb"] {
        let (source, entries) = import(&stanza(body), false);
        assert_eq!(source, "::: |\na\nb\n:::\n", "{body:?}");
        assert_eq!(entries.len(), 1, "{body:?}");
    }
    assert_eq!(import(&stanza("a<br> b"), false).0, "::: |\na\n b\n:::\n");
}

#[test]
fn text_ending_in_crlf_spans_the_whole_pair() {
    assert_eq!(import("<p>z\r\n</p>", false).1, vec![ws(3, 6)]);
    let (source, entries) = import(&stanza("z\r\n"), false);
    assert_eq!(source, "::: |\nz\n:::\n");
    assert_eq!(entries, vec![ws(52, 55)]);
}

#[test]
fn no_stanza_variant_is_refused() {
    let leads = ["", "\n", "  ", "\n  ", " \n", "\r\n"];
    let middles = ["z", "a b", "<em>z</em>", "&nbsp;&nbsp;z", "x\ny"];
    let seps = [
        "<br>", "<br>\n", "\n<br>", "<br>\n  ", " <br>", "\n", " \n ", "\n\n",
    ];
    let trails = ["", "\n", " \n", "<br>", "<br>\n", "<br> \n"];
    let mut count = 0;
    for lead in leads {
        for a in middles {
            for sep in seps {
                for b in middles {
                    for trail in trails {
                        let html = stanza(&format!("{lead}{a}{sep}{b}{trail}"));
                        let got =
                            api::import_document(&html, &ImportOptions::default()).expect("import");
                        assert!(
                            got.diagnostics
                                .iter()
                                .all(|e| e.code != "structure-unspellable"),
                            "{html:?}"
                        );
                        count += 1;
                    }
                }
            }
        }
    }
    assert_eq!(count, 7200);
}
