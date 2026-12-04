//! carve-rs#5127: a code fence opened on a list item or note marker line nests
//! in a Djot div, so the div's `:::` still closes it.
use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn source(input: &str) -> String {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_div_closes_after_a_code_block_opened_behind_a_marker() {
    for marker in ["- ", "1. ", "- [ ] "] {
        let pad = " ".repeat(if marker == "1. " { 3 } else { 2 });
        let input = format!(":::\n{marker}```\n{pad}ok\n{pad}```\n:::\nafter\n");
        let out = source(&input);
        assert!(out.starts_with(":::\n"), "{input}\n{out}");
        assert!(out.ends_with(":::\n\nafter\n"), "{input}\n{out}");
    }
    assert_eq!(
        source(":::\n- - ```\n    x\n    ```\n:::\n"),
        ":::\n- - ```\n    x\n    ```\n:::\n"
    );
    assert_eq!(
        source(":::\n: ```\n  ok\n  ```\n:::\n"),
        ":::\n:: %%\n: ```\n  ok\n  ```\n:::\n"
    );
}

#[test]
fn an_unclosed_code_block_behind_a_marker_keeps_the_div_open() {
    assert_eq!(
        source(":::\n- ```\n  x\n:::\n"),
        "::::\n- ```\n  x\n  ```\n\n:::\n\n:::\n::::\n"
    );
}

#[test]
fn a_marker_line_inside_a_code_block_is_code() {
    assert_eq!(
        source(":::\n```\n- ```\n```\n:::\n"),
        ":::\n```\n- ```\n```\n:::\n"
    );
}
