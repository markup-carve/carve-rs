//! GFM import regressions against carve-rs 0.1.14 found by the carve#7386
//! port sweep. Expected values are carve-js main and carve-php main.

use carve::api::json::call;
use serde_json::{Value, json};

fn import(source: &str) -> String {
    let response: Value = serde_json::from_str(&call(
        &json!({"call": "importDocument", "from": "gfm", "source": source}).to_string(),
    ))
    .unwrap();
    response["ok"]["source"]
        .as_str()
        .unwrap_or_else(|| panic!("{source:?}: {response}"))
        .to_string()
}

fn check(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        assert_eq!(import(source), *expected, "{source:?}");
    }
}

// carve-rs#5318: a note body that is a heading, a break, a fence or nothing opens
// no paragraph, so the next line can be a definition.
#[test]
fn definition_after_a_note_that_opens_no_paragraph() {
    check(&[
        ("[^x]: # H\n[a]: /u\n\nX\n", "X\n\n[^x]: = H\n\n[a]: /u\n"),
        ("[^x]: ***\n[a]: /u\n\nX\n", "X\n\n[^x]: ***\n\n[a]: /u\n"),
        (
            "> [^x]: # H\n> [a]: /u\n\nX[^x] [a]\n",
            ">\n\nX[^x] [a]\n\n[^x]: = H\n\n[a]: /u\n",
        ),
        // A body paragraph takes the line lazily.
        ("[^x]: text\n[a]: /u\n\nX\n", "X\n\n[^x]: text\n  [a]: /u\n"),
        // The fence an unreferenced note opens holds its indented lines.
        (
            "[^x]: ```\n    [a]: /u\n    ```\n[b]: /v\n\nX [a] [b]\n",
            "X [a] [b]\n\n[^x]: ```\n  [a]: /u\n  ```\n\n[b]: /v\n",
        ),
        // A marker run that is no thematic break is paragraph text.
        (
            "[^x]: ===\n[a]: /u\n\nX[^x]\n",
            "X[^x]\n\n[^x]: ===\n  [a]: /u\n",
        ),
        ("[^x]: - - -\n[a]: /u\n\nX\n", "X\n\n[^x]: ***\n\n[a]: /u\n"),
        (
            "[^x]: -\n[a]: /u\n\nX [a]\n",
            "X [a]\n\n[^x]: - %%\n\n[a]: /u\n",
        ),
        // A fence line indented four more spaces stays code.
        (
            "[^x]: ```\n        ```\n    [a]: /u\n    ```\n\nX [a]\n",
            "X [a]\n\n[^x]: ````\n          ```\n      [a]: /u\n      ````\n",
        ),
    ]);
}

// carve-rs#5319: a line that continues a paragraph opens no note, however
// its label is spelled.
#[test]
fn indented_note_line_in_a_quoted_paragraph_is_text() {
    check(&[
        (
            "> Para\n>     [^a\\|b]: fake\n",
            "> Para\n> \\[^a|b]: fake\n",
        ),
        ("> Para\n>     [^b]: fake\n", "> Para\n> \\[^b]: fake\n"),
        (
            ">> Para\n>>     [^a\\|b]: fake\n",
            "> > Para\n> > \\[^a|b]: fake\n",
        ),
        ("Para\n    [^a\\|b]: fake\n", "Para\n\\[^a|b]: fake\n"),
    ]);
}

// carve#7422: a cell decodes `\|` before its inlines, so a reference with an
// escaped pipe in its key resolves; 0.1.14 wrote it inline.
#[test]
fn cell_reference_with_an_escaped_pipe_is_written_inline() {
    check(&[
        (
            "[a|b]: /u\n\n| [t][a\\|b] |\n|---|\n",
            "|= [t](/u) |\n\n[a|b]: /u\n",
        ),
        (
            "[a|b]: /u\n\n| [a\\|b][] | [a\\|b] | ![a\\|b][] |\n|---|---|---|\n",
            "|= [a\\|b](/u) |= [a\\|b](/u) |= ![a\\|b](/u) |\n\n[a|b]: /u\n",
        ),
        (
            "| [t][a\\|b] |\n|---|\n***\n[a|b]: /u\n",
            "|= [t](/u) |\n\n***\n\n[a|b]: /u\n",
        ),
        (
            "[a|b]: /u\n\n| *[A\\|B]* |\n|---|\n",
            "|= /[A\\|B](/u)/ |\n\n[a|b]: /u\n",
        ),
        (
            "[`a|b`]: /u\n\n| [`a\\|b`] |\n|---|\n",
            "|= [`a|b`](/u) |\n\n[`a|b`]: /u\n",
        ),
        (
            "[a|b]: /u\n\n| [t][ab] |\n|---|\n\n[ab]: /w\n",
            "|= [t][ab] |\n\n[a|b]: /u\n\n[ab]: /w\n",
        ),
        // References outside the table keep their form.
        (
            "[a|b]: /u\n\n| [a\\|b] |\n|---|\n\n[y][a|b]\n",
            "|= [a\\|b](/u) |\n\n[y][a|b]\n\n[a|b]: /u\n",
        ),
        // A note definition on a list marker line meets the cell call.
        (
            "- [^a|b]: N\n\n| T[^a\\|b] |\n|---|\n",
            "- %%\n\n|= T[^a%7Cb] |\n\n[^a%7Cb]: N\n",
        ),
    ]);
}

// carve-rs#5342: an indented list continuation line is no code indent for
// the note it opens.
#[test]
fn note_on_an_indented_list_continuation_line_is_kept() {
    check(&[
        ("- Para\n    [^b]: fake\n", "- Para\n\n[^b]: fake\n"),
        (
            "- Para\n    [^b]: fake\n\n        more\n",
            "- Para\n\n[^b]: fake\n\n  more\n",
        ),
        ("   [^b]: fake\n    more\n", "[^b]: fake\n  more\n"),
        // The list item's content column, not the opener's indent, is stripped.
        (
            "- Para\n    [^b]: fake\n\n            code\n",
            "- Para\n\n[^b]: fake\n\n  ```\n    code\n  ```\n",
        ),
        (
            "- a\n  - Para\n      [^b]: fake\n\n              code\n",
            "- a\n  - Para\n\n[^b]: fake\n\n  ```\n    code\n  ```\n",
        ),
        // The opener line keeps its hard break.
        (
            "X[^x]\n\n[^x]: hard  \n    next\n",
            "X[^x]\n\n[^x]: hard\\\n  next\n",
        ),
        (
            "[^x]: hard  \n    next\n\nX\n",
            "X\n\n[^x]: hard\\\n  next\n",
        ),
        // A tab after the marker counts to the next multiple of four.
        (
            "-\tPara\n    [^x]: fake\n\n      more\n",
            "- Para\n\n  more\n\n[^x]: fake\n",
        ),
        (
            "- Para\n\t[^x]: fake\n\n\t  more\n",
            "- Para\n\n[^x]: fake\n\n  more\n",
        ),
    ]);
}

// carve-rs#5341: an empty note holds the paragraph of `[^x]: {%%}` (C2-M-063).
#[test]
fn empty_note_is_spelled() {
    check(&[
        ("X[^x]\n\n[^x]:\n", "X[^x]\n\n[^x]: {%%}\n"),
        (
            "[^x]:\n[a]: /u\n\nX[^x]\n",
            "X[^x]\n\n[^x]: {%%}\n\n[a]: /u\n",
        ),
        ("> [^x]:\n\nX[^x]\n", ">\n\nX[^x]\n\n[^x]: {%%}\n"),
        ("[^x]:\n", "[^x]: {%%}\n"),
    ]);
}
