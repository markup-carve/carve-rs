//! carve#7137: attribute and comment lines above a footnote leave its overindented-opener
//! findings as without them. Ports carve-js `test/lint-owner-7137.test.ts`.

use carve::lint::{LintOptions, lint};

const RULE: &str = "block-opener-overindented";

fn warnings(source: &str) -> Vec<(u32, String)> {
    lint(source, &LintOptions::default())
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
fn attribute_and_comment_lines_above_a_footnote_leave_its_findings() {
    let prefixes = [
        "{.c}\n",
        "{#i}\n",
        "%% c\n{.c}\n",
        "{#i}\n%% c\n{.c}\n",
        "{title=\"[^f]:\"}\n",
        "{.c}\r\n",
    ];
    let openers = ["> x", "# h", "***", "| a |"];
    for prefix in prefixes {
        for opener in openers {
            for spaces in 6..=9 {
                let pad = " ".repeat(spaces);
                let short = " ".repeat(spaces - 5);
                for body in [
                    format!("[^f]: {opener}\n"),
                    format!("[^f]: n\n\n{pad}{opener}\n"),
                    format!("[^f]:{short}{opener}\n"),
                ] {
                    let plain = format!("x[^f]\n\n{body}");
                    let source = format!("x[^f]\n\n{prefix}{body}");
                    let width = u32::try_from(prefix.len()).unwrap();
                    let shifted: Vec<_> = warnings(&source)
                        .into_iter()
                        .map(|(at, message)| (at - width, message))
                        .collect();
                    assert_eq!(shifted, warnings(&plain), "{source:?}");
                }
            }
        }
    }
}
