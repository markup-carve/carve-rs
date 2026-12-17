//! carve#7089 and carve#7090: the overindented opener warning names its owner as 0.1 did, and
//! a thematic break past a footnote body's content column warns. Ports the 0.1.17 assertions of
//! carve-js `test/lint-overindented-spaced-thematic-break.test.ts`, as carve-js `test/lint-owner-0pt28.test.ts`.

use carve::lint::{LintOptions, lint};

const RULE: &str = "block-opener-overindented";
const SUFFIX: &str = "and it still opens a thematic break, measured from its own line. Remove the indentation to make the structure explicit, or escape the opener to keep the line as text.";

fn warnings(source: &str) -> Vec<(u32, String)> {
    lint(source, &{
        let mut value = LintOptions::default();
        value.rules.insert(RULE.into(), carve::api::RuleSetting::On);
        value
    })
    .into_iter()
    .filter(|finding| finding.code == RULE)
    .map(|finding| {
        (
            finding.pos.map_or(u32::MAX, |pos| pos.start_offset),
            finding.message.clone(),
        )
    })
    .collect()
}

#[test]
fn overindented_opener_names_its_owner() {
    // One test process for this file, so the internal switch is isolated.
    unsafe { std::env::set_var("CARVE_LINT_RULES", "data") };

    assert_eq!(
        warnings("  ***\n"),
        [(
            2,
            format!(
                "This thematic break is indented 2 columns past the content column of the document, {SUFFIX}"
            )
        )]
    );
    assert_eq!(
        warnings("x[^1]\n\n[^1]: n\n\n      ***\n"),
        [(
            22,
            format!(
                "This thematic break is indented 4 columns past the content column of its footnote body, {SUFFIX}"
            )
        )]
    );

    // carve#7137: the marker line, not an attribute line above it, is the footnote's start line.
    assert_eq!(warnings("x[^1]\n\n[^1]: > q\n"), []);
    assert_eq!(warnings("x[^1]\n\n[^1]:   > q\n"), []);
    assert_eq!(warnings("x[^f]\n\n{.c}\n[^f]: > x\n"), []);
    assert_eq!(
        warnings("x[^f]\n\n{.c}\n[^f]: n\n\n      ***\n")
            .into_iter()
            .map(|(at, _)| at)
            .collect::<Vec<_>>(),
        [27]
    );

    other_owners();
    footnote_variants();
}

fn other_owners() {
    let description = warnings(":: term\n: desc\n\n    ***\n");
    assert_eq!(description.len(), 1);
    assert!(description[0].1.contains("of its description,"));
    let quote = warnings("> a\n>\n>  ***\n");
    assert_eq!(quote.len(), 1, "{quote:?}");
    assert!(quote[0].1.contains("of its block quote,"));
}

fn footnote_variants() {
    let openers = [
        ("***", "thematic break"),
        ("# H", "heading"),
        ("> q", "quote"),
        ("| a |", "table"),
    ];
    for index in 0..1000 {
        let key = format!("n{}", index % 17);
        let spaces = 3 + index % 8;
        let (opener, kind) = openers[index % openers.len()];
        let source = format!(
            "x[^{key}]\n\n[^{key}]: n\n\n{}{opener}\n",
            " ".repeat(spaces)
        );
        let found = warnings(&source);
        assert_eq!(found.len(), 1, "{source:?}");
        assert_eq!(
            found[0].0 as usize,
            source.rfind(opener).unwrap_or(0),
            "{source:?}"
        );
        let past = spaces - 2;
        let unit = if past == 1 { "column" } else { "columns" };
        assert!(
            found[0].1.contains(&format!(
                "This {kind} is indented {past} {unit} past the content column of its footnote body"
            )),
            "{source:?}: {}",
            found[0].1
        );
    }
}
