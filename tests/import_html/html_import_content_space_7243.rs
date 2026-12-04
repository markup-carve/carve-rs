//! carve#7243: C2-M-012 and C2-M-016 classify only ASCII whitespace as a blank run.

use carve::api::{self, ImportOptions};

fn import(html: &str) -> api::Imported {
    api::import_document(html, &ImportOptions::default()).unwrap()
}

#[test]
fn a_bare_no_break_space_in_a_div_is_a_paragraph() {
    let result = import("<div>&nbsp;</div>");
    assert_eq!(result.source, ":::\n\u{a0}\n:::\n");
    assert!(result.diagnostics.is_empty());
}

#[test]
fn content_spaces_survive_in_their_family() {
    let hosts = ["div", "blockquote", "section", "article"];
    let values = ["\u{a0}", "\u{202f}", "\u{3000}"];
    let entities = ["&nbsp;", "&#x202f;", "&#x3000;"];
    for index in 0..1000usize {
        let host = hosts[index % hosts.len()];
        let value_index = (index / 4) % values.len();
        let spelling = if (index / 12) % 2 == 0 {
            values[value_index]
        } else {
            entities[value_index]
        };
        let position = (index / 24) % 3;
        let padding = (index / 144) % 3;
        let run = format!(
            "{}{spelling}{}",
            if padding == 1 { " " } else { "" },
            if padding == 2 { "\t" } else { "" }
        );
        let before = if position == 0 {
            String::new()
        } else {
            format!("<p>before {index}</p>")
        };
        let after = if position == 2 {
            String::new()
        } else {
            format!("<p>after {index}</p>")
        };
        let body = if (index / 72) % 2 == 1 {
            format!("<div>{before}{run}{after}</div>")
        } else {
            format!("{before}{run}{after}")
        };
        let result = import(&format!("<{host}>{body}</{host}>"));
        let value = values[value_index];
        assert!(
            result
                .source
                .lines()
                .any(|l| l.trim_start_matches(['>', ' ']) == value),
            "{index}: {:?}",
            result.source
        );
        let normalized = result
            .diagnostics
            .iter()
            .any(|d| d.code == "import-whitespace-normalized");
        assert_eq!(normalized, padding != 0, "{index}");
    }
}

#[test]
fn ascii_space_only_runs_stay_dropped() {
    for whitespace in [" ", "\t", "\n", "\x0c", "\r", " \t\n\x0c\r"] {
        let result = import(&format!("<div>{whitespace}</div>"));
        assert_eq!(result.source, ":::\n\n:::\n", "{whitespace:?}");
    }
}
