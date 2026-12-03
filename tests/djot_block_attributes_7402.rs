//! carve#7402: a Djot block attribute group applies only to a block in its own
//! container; a close, a blank line or the end drops it with one loss. Port of
//! carve-js `import/test/djot-block-attributes-7402.test.ts`.
use carve::api::{Carve, ImportFormat, ImportOptions, Imported, LossOptions};

fn run(input: &str) -> Imported {
    Carve::new()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
}

fn losses(input: &str) -> Vec<(String, usize, usize, usize)> {
    run(input)
        .diagnostics
        .iter()
        .filter(|e| e.code == "import-attribute-dropped")
        .map(|e| {
            let range = e.range.as_ref().unwrap();
            (
                e.foreign_type.clone().unwrap_or_default(),
                e.assessment.as_ref().unwrap().source_line,
                range.start_offset,
                range.end_offset,
            )
        })
        .collect()
}

/// Input, written Carve, and each loss as (line, start offset, end offset).
type Case = (&'static str, &'static str, &'static [(usize, usize, usize)]);

fn block(line: usize, start: usize, end: usize) -> (String, usize, usize, usize) {
    ("block_attributes".into(), line, start, end)
}

#[test]
fn a_group_stays_in_its_container() {
    let cases: &[Case] = &[
        (
            "::: box\n{.a}\n:::\n\nnext\n",
            "::: box\n\n:::\n\nnext\n",
            &[(2, 8, 12)],
        ),
        (
            "::: box\n{.a}\n:::\n\n> q\n",
            "::: box\n\n:::\n\n> q\n",
            &[(2, 8, 12)],
        ),
        (
            "::: box\npara\n\n{.a}\n:::\n\nnext\n",
            "::: box\npara\n:::\n\nnext\n",
            &[(4, 14, 18)],
        ),
        (
            "::: box\n{.a}\n:::\n\n{% c %}\n\nnext\n",
            "::: box\n\n:::\n\nnext\n",
            &[(2, 8, 12)],
        ),
        (
            "::: box\n{.a}\n\n:::\nnext\n",
            "::: box\n\n:::\n\nnext\n",
            &[(2, 8, 12)],
        ),
        ("> {.a}\n\nnext\n", ">\n\nnext\n", &[(1, 2, 6)]),
        ("- {.a}\n\nnext\n", "- %%\n\nnext\n", &[(1, 2, 6)]),
        (
            "- ::: w\n  {.a}\n  :::\n- next\n",
            "- ::: w\n\n  :::\n\n- next\n",
            &[(2, 10, 14)],
        ),
        ("- a\n\n  {.a}\n- b\n", "- a\n\n- b\n", &[(3, 7, 11)]),
        (
            ": term\n\n  {.a}\n\nnext\n",
            ":: term\n: %%\n\nnext\n",
            &[(3, 10, 14)],
        ),
        (
            "ref[^n]\n\n[^n]: {.a}\n\nnext\n",
            "ref[^n]\n\n[^n]: %%\n\nnext\n",
            &[(3, 15, 19)],
        ),
        (
            "::: box\n> {.a}\n:::\n\nnext\n",
            "::: box\n>\n:::\n\nnext\n",
            &[(2, 10, 14)],
        ),
        (
            "::: box\n{.a}\n{.b}\n:::\n\nnext\n",
            "::: box\n\n:::\n\nnext\n",
            &[(2, 8, 12), (3, 13, 17)],
        ),
        ("para\n\n{.a}\n", "para\n", &[(3, 6, 10)]),
        ("> > {.a}\n> next\n", "> >\n>\n> next\n", &[(1, 4, 8)]),
    ];
    for (input, carve, expected) in cases {
        assert_eq!(run(input).source, *carve, "{input:?}");
        let want: Vec<_> = expected.iter().map(|&(l, s, e)| block(l, s, e)).collect();
        assert_eq!(losses(input), want, "{input:?}");
    }
}

#[test]
fn one_loss_in_the_documented_shape() {
    let result = run("::: box\n{#x key=\"v w\"}\n:::\n");
    assert_eq!(
        serde_json::to_value(&result.diagnostics).unwrap(),
        serde_json::json!([{
            "code": "import-attribute-dropped", "severity": "warning", "channel": "render-loss",
            "message": "Block attributes have no following block in their container; dropped.",
            "foreignType": "block_attributes", "sourceLine": 2, "fidelity": "dropped",
            "confidence": "exact", "range": { "startOffset": 8, "endOffset": 22 },
        }])
    );
}

#[test]
fn a_group_after_the_close_attaches_and_only_that_one() {
    assert_eq!(
        run("::: box\n{.a}\n:::\n{.b}\nnext\n").source,
        "::: box\n\n:::\n\n{.b}\nnext\n"
    );
    assert_eq!(
        run("::: o\n::: i\n{.a}\n:::\n{.b}\n:::\nnext\n").source,
        ":::: o\n::: i\n\n:::\n::::\n\n::: b\nnext\n:::\n"
    );
    assert_eq!(
        losses("::: box\n{.a}\n:::\n{.b}\nnext\n"),
        [block(2, 8, 12)]
    );
}

#[test]
fn a_group_still_reaches_the_next_block_in_its_container() {
    for input in [
        "{.a}\npara\n",
        "::: box\n{.a}\n```\ncode\n```\n:::\n",
        "::: box\n{.a}\n* * *\n:::\n",
        "{.a}\n{% c %}\npara\n",
    ] {
        assert!(run(input).source.contains("{.a}"), "{input:?}");
        assert_eq!(losses(input), [], "{input:?}");
    }
}

#[test]
fn a_group_that_sets_nothing_is_not_reported() {
    for group in ["{% c %}", "{   }", "{.}", "{#}"] {
        assert_eq!(
            losses(&format!("::: box\n{group}\n:::\n\nnext\n")),
            [],
            "{group}"
        );
    }
    assert_eq!(losses("::: box\n{k=\"\"}\n:::\n"), [block(2, 8, 14)]);
    assert_eq!(
        losses("::: box\n{.a}\n{% c %}\n:::\n\nnext\n"),
        [block(2, 8, 12)]
    );
}

#[test]
fn a_group_before_a_footnote_definition_is_reported_once() {
    let result = run("{.a}\n\n[^n]: x\n\nref[^n]\n");
    let codes: Vec<_> = result
        .diagnostics
        .iter()
        .map(|e| (e.code.as_str(), e.foreign_type.as_deref()))
        .collect();
    assert_eq!(codes, [("import-attribute-dropped", Some("footnote"))]);
}

#[test]
fn utf8_bytes_and_no_carriage_return_in_the_range() {
    assert_eq!(losses("é ü\n\n::: box\n{.a}\n:::\n"), [block(4, 15, 19)]);
    assert_eq!(
        losses("::: box\r\n{.a}\r\n:::\r\n\r\nnext\r\n"),
        [block(2, 9, 13)]
    );
}

#[test]
fn one_loss_per_group_on_a_long_input() {
    let input = format!("{}next\n", "::: box\n{.a}\n:::\n\n".repeat(500));
    let result = run(&input);
    assert_eq!(
        result.diagnostics.len() + result.suppressed_diagnostics,
        500
    );
}
