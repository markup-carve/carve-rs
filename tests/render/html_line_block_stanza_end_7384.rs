use carve::api::ImportOptions;

const OPEN: &str = r#"<div class="line-block" data-carve-line-block="">"#;

fn normalized(input: &str) -> Vec<(Option<String>, usize, usize)> {
    carve::api::import_document(input, &ImportOptions::default())
        .unwrap()
        .diagnostics
        .iter()
        .filter(|e| e.code == "import-whitespace-normalized")
        .map(|e| {
            let range = e.range.as_ref().unwrap();
            (e.foreign_type.clone(), range.start_offset, range.end_offset)
        })
        .collect()
}

fn source(input: &str) -> String {
    carve::api::import_document(input, &ImportOptions::default())
        .unwrap()
        .source
}

#[test]
fn carve_7384_reports_whitespace_removed_at_the_end_of_a_stanza() {
    let input = format!("{OPEN}<p>z </p></div>");
    assert_eq!(source(&input), "::: |\nz\n:::\n");
    assert_eq!(normalized(&input), vec![(Some("#text".into()), 52, 54)]);
}

#[test]
fn keeps_no_break_spaces_form_feeds_span_edges_and_lines_before_a_break_unreported() {
    for body in [
        "z&nbsp;&nbsp;",
        "z&#12;",
        "z<em>x </em>",
        "z <br>b",
        "z <br> ",
        "z&nbsp;",
        "&nbsp;",
        "&nbsp;&nbsp;",
        "x<br>&nbsp;&nbsp;",
    ] {
        let input = format!("{OPEN}<p>{body}</p></div>");
        assert_eq!(normalized(&input), vec![], "{body}");
    }
}

#[test]
fn reports_the_stanza_end_text_node_across_1000_variants() {
    let leads = [
        "z",
        "a b",
        "x<br>z",
        "ä",
        "&nbsp;z",
        "",
        "&nbsp;&nbsp;",
        "&nbsp;",
    ];
    let tails = [" ", "  ", "\t", " \t ", "&nbsp; "];
    let joins = ["", "<!--c-->", "<picture>q</picture>", "<em>e</em>"];
    let stanzas = [("", ""), ("<p>s</p>", ""), ("", "<p>s</p>")];
    for index in 0..1000 {
        let lead = leads[index % 8];
        let tail = tails[(index / 8) % 5];
        let join = joins[(index / 40) % 4];
        let (before, after) = stanzas[(index / 160) % 3];
        let shift = "y".repeat((index / 480) % 3);
        let head = format!("{OPEN}{before}<p>{shift}{lead}{join}");
        let input = format!("{head}{tail}</p>{after}</div>");
        let out = source(&input);
        assert!(!out.contains(" \n") && !out.contains("\t\n"), "{input:?}");
        // The range is the whole text node that holds the tail: everything after the last tag.
        let start = head.rfind('>').unwrap() + 1;
        let end = head.len() + tail.len();
        assert_eq!(
            normalized(&input),
            vec![(Some("#text".into()), start, end)],
            "{input:?}"
        );
    }
}

#[test]
fn form_feed_after_the_last_break_is_a_line() {
    let input = format!("{OPEN}<p>x<br>&#12;</p></div>");
    assert_eq!(source(&input), "::: |\nx\n\u{c}\n:::\n");
    let input = format!("{OPEN}<p>x<br>&#12; </p></div>");
    assert_eq!(source(&input), "::: |\nx\n\u{c}\n:::\n");
    assert_eq!(normalized(&input), vec![(Some("#text".into()), 57, 63)]);
}

#[test]
fn no_break_runs_are_restored_after_the_line_endings() {
    // C2-M-017 removes only the line feed's whitespace; the U+00A0 run is line content (C2-H-043).
    // carve#7411: the line feed ending the stanza adds its C2-M-018 entry.
    let input = format!("{OPEN}<p>y&nbsp;&nbsp;<!--c-->\n </p></div>");
    assert_eq!(
        normalized(&input),
        vec![
            (Some("#text".into()), 73, 75),
            (Some("#text".into()), 73, 75)
        ]
    );
    let input = format!("{OPEN}<p>y&nbsp;&nbsp;<!--c-->\n</p></div>");
    assert_eq!(normalized(&input), vec![(Some("#text".into()), 73, 74)]);
}
