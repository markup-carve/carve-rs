//! carve-rs#5346, carve-rs#5348: a GFM table cell drops one backslash before
//! each pipe before its inlines, so a cell reference matches a definition
//! that spells the decoded label, at every backslash run length; a cell key
//! that decodes to a pipe is written inline. Expected values are carve-js
//! 761ec800 output except where the comment names a form difference.

use carve::api::json::call;
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"].as_str().unwrap().to_string()
}

const CASES: &[(&str, &str)] = &[
    // carve-rs#5346
    (
        "[c\\|d]: /e\n\n| [c\\\\|d] |\n|---|\n",
        "|= [c\\|d](/e) |\n\n[c|d]: /e\n",
    ),
    // carve-rs#5348
    (
        "[a&#124;b]: /v\n\n[a|b]: /u\n\n| [t][a\\|b] | [t][a&#124;b] |\n|---|---|\n",
        "|= [t](/u) |= [t](/v) |\n\n[a|b]: /v\n",
    ),
    (
        "[c\\|d]: /e\n\n| [x][c\\\\|d] | [c\\\\|d][] | ![c\\\\|d] |\n|---|---|---|\n",
        "|= [x](/e) |= [c\\|d](/e) |= ![c\\|d](/e) |\n\n[c|d]: /e\n",
    ),
    (
        "[c\\\\\\|d]: /e\n\n| [c\\\\\\\\|d] |\n|---|\n",
        "|= [c\\\\\\|d](/e) |\n\n[c\\\\|d]: /e\n",
    ),
    // An odd run in the cell matches a definition that spells the pipe after an even run.
    (
        "[c\\\\|d]: /e\n\n| [c\\\\\\|d] |\n|---|\n",
        "|= [c\\\\\\|d](/e) |\n\n[c\\\\|d]: /e\n",
    ),
    // The cell label is `c\|d`, so a definition spelled `c\\|d` misses it.
    (
        "[c\\\\|d]: /e\n\n| [c\\\\|d] |\n|---|\n",
        "|= [c\\|d] |\n\n[c\\\\|d]: /e\n",
    ),
    // References outside the table keep resolving; carve-js writes the cell as
    // `[c\|d][C\|D]` and the first outside link inline.
    (
        "[C\\|D]: /e\n\n> | a | [c\\\\|d] |\n> |---|---|\n\nsee [c\\|d] and [y][C\\|d]\n",
        "> |= a |= [c\\|d](/e) |\n\nsee [c|d][C|D] and [y][C|D]\n\n[C|D]: /e\n",
    ),
    // Two GFM labels with one Carve key; carve-js writes the first cell `[c\|d]`.
    (
        "[c\\|d]: /e\n[c&#124;d]: /f\n\n| [c\\\\|d] | [c&#124;d] |\n|---|---|\n",
        "|= [c\\|d](/e) |= [c\\|d](/f) |\n\n[c|d]: /e\n",
    ),
    // Code spans and inline links keep the cell decode only.
    (
        "[c\\|d]: /e\n\n| `[c\\\\|d]` | [c\\\\|d](/z) |\n|---|---|\n",
        "|= `[c\\|d]` |= [c\\|d](/z) |\n\n[c|d]: /e\n",
    ),
    // A bracket in raw HTML is no label.
    (
        "[c\\|d]: /e\n\n| <span title=\"[c\\\\|d]\">x</span> [c\\\\|d] |\n|---|\n",
        "|= `<span title=\"[c\\|d]\">`{=html}x`</span>`{=html} [c\\|d](/e) |\n\n[c|d]: /e\n",
    ),
];

#[test]
fn cell_references_match_the_decoded_label() {
    for (source, expected) in CASES {
        assert_eq!(import(source), *expected, "{source:?}");
    }
}
