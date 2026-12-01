//! Port of carve-js `import/test/djot-whitespace-loss-7228.test.ts`.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(input: &str) -> carve::api::Imported {
    Carve::default()
        .import_from(
            input,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
}

#[test]
fn reports_unspellable_djot_whitespace() {
    let cases = [
        (
            "word\n{}\nnext\n",
            "word\nnext\n",
            "Djot extra soft break removed",
        ),
        (
            "Hello. {}\nnext\n",
            "Hello.\nnext\n",
            "Djot plain space before a soft break removed",
        ),
        ("{}{}\nnext\n", "next\n", "Djot leading soft break removed"),
        ("word\n{}\n", "word\n", "Djot trailing soft break removed"),
        (
            "- word\n  {.x}\n  next\n",
            "- word\n  next\n",
            "Djot extra soft break removed",
        ),
        (
            "word \nnext\n",
            "word\nnext\n",
            "Djot plain space before a soft break removed",
        ),
        (
            "word \rnext\r",
            "word\nnext\n",
            "Djot plain space before a soft break removed",
        ),
        ("*a\n{}\nb*\n", "*a\nb*\n", "Djot extra soft break removed"),
        (
            "[a\n{}\nb](x){.a}\n",
            "[a\nb](x){.a}\n",
            "Djot extra soft break removed",
        ),
        (
            "[a \nb](x){.a}\n",
            "[a\nb](x){.a}\n",
            "Djot plain space before a soft break removed",
        ),
    ];
    for (input, source, message) in cases {
        let result = imported(input);
        assert_eq!(result.source, source, "{input:?}");
        let losses: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .collect();
        assert_eq!(losses.len(), 1, "{input:?}: {losses:?}");
        assert_eq!(losses[0].message, message, "{input:?}");
        assert_eq!(losses[0].channel, "render-loss");
        assert_eq!(losses[0].severity, "hint");
        assert_eq!(losses[0].foreign_type.as_deref(), Some("djot"));
    }
}

#[test]
fn keeps_ordinary_break_and_link_edges() {
    for input in ["word\nnext\n", "[\nnext](x){.a}\n", "[word\n](x){.a}\n"] {
        let result = imported(input);
        assert!(
            result
                .diagnostics
                .iter()
                .all(|entry| entry.code != "import-whitespace-normalized"),
            "{input:?}"
        );
    }
}

#[test]
fn reports_once_in_detached_note_and_caption() {
    let cases = [
        (
            "[^a]: word\n  {}\n  next\n\nref[^a]\n",
            "Djot extra soft break removed",
        ),
        (
            "| a |\n|---|\n^ {}\nnext\n",
            "Djot leading soft break removed",
        ),
        (
            "| a |\n|---|\n^ cap\n{}\n",
            "Djot trailing soft break removed",
        ),
    ];
    for (input, message) in cases {
        let result = imported(input);
        let losses: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .collect();
        assert_eq!(losses.len(), 1, "{input:?}: {losses:?}");
        assert_eq!(losses[0].message, message, "{input:?}");
    }
}

#[test]
fn reports_parent_breaks_before_nested_breaks() {
    let result = imported("*a \nb* x\n{}\ny\n");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Djot extra soft break removed",
            "Djot plain space before a soft break removed",
        ]
    );
}

#[test]
fn raw_image_text_keeps_its_space_without_a_false_loss() {
    let preserved = imported("![`x `{=html}\nnext](url)");
    assert_eq!(preserved.source, "![x \nnext](url)\n");
    assert!(
        preserved
            .diagnostics
            .iter()
            .all(|entry| entry.code != "import-whitespace-normalized")
    );

    let extra = imported("![`x `{=html}\n{}\nnext](url)");
    assert_eq!(extra.source, "![x \n\nnext](url)\n");
    let messages: Vec<_> = extra
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(messages, ["Djot extra soft break removed"]);
}

#[test]
fn original_cr_block_structure_keeps_extra_break_losses() {
    for (input, source) in [
        ("# a\r{}\rb\r", "= a\n  b\n"),
        ("- a\r{}\rb\r", "- a\n  b\n"),
        ("> a\r{}\rb\r", "> a\n> b\n"),
    ] {
        let result = imported(input);
        assert_eq!(result.source, source, "{input:?}");
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(messages, ["Djot extra soft break removed"], "{input:?}");
    }
    let terminal = imported("# a\r");
    assert!(
        terminal
            .diagnostics
            .iter()
            .all(|entry| entry.code != "import-whitespace-normalized")
    );
}

#[test]
fn terminal_cr_attribute_line_keeps_its_loss() {
    for (input, message) in [
        ("word\r{}\r", "Djot trailing soft break removed"),
        (
            "word \r{}\r",
            "Djot plain space before a soft break removed",
        ),
        ("- a\r  {}\r", "Djot trailing soft break removed"),
        ("> a\r> {}\r", "Djot trailing soft break removed"),
    ] {
        let result = imported(input);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(messages, [message], "{input:?}");
    }
    for input in ["# a\r{}\r", "- a\r{}\r"] {
        assert!(
            imported(input)
                .diagnostics
                .iter()
                .all(|entry| entry.code != "import-whitespace-normalized"),
            "{input:?}"
        );
    }
}

#[test]
fn crlf_break_is_counted_once() {
    for (input, message) in [
        (
            "word \r\nnext\r\n",
            "Djot plain space before a soft break removed",
        ),
        ("word\r\n{}\r\nnext\r\n", "Djot extra soft break removed"),
        ("word\r\n{}\r\n", "Djot trailing soft break removed"),
    ] {
        let result = imported(input);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(messages, [message], "{input:?}");
    }
}

#[test]
fn multiple_cr_losses_keep_their_order() {
    for (input, expected) in [
        (
            "word \rnext\r{}\r",
            [
                "Djot plain space before a soft break removed",
                "Djot trailing soft break removed",
            ],
        ),
        (
            "word\r{}\rnext\r{}\r",
            [
                "Djot extra soft break removed",
                "Djot trailing soft break removed",
            ],
        ),
        (
            "word \r{}\rmore \r{}\r",
            [
                "Djot plain space before a soft break removed",
                "Djot plain space before a soft break removed",
            ],
        ),
        (
            "{}\ra\r{}\r",
            [
                "Djot leading soft break removed",
                "Djot trailing soft break removed",
            ],
        ),
    ] {
        let result = imported(input);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(messages, expected, "{input:?}");
    }
}

#[test]
fn terminal_cr_outside_its_block_has_no_trailing_loss() {
    for input in ["# a\r{}\rb\r{}\r", "- a\r{}\rb\r{}\r", "> a\r{}\rb\r{}\r"] {
        let result = imported(input);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(messages, ["Djot extra soft break removed"], "{input:?}");
    }
}

#[test]
fn cr_blank_lines_and_mixed_endings_match_djot_loss_reports() {
    for (input, expected) in [
        ("{}\r\rnext\r", None),
        ("word \r\rnext\r", None),
        ("a\r\t\rb\r", None),
        ("a\r  \rb\r", None),
        ("# a\r{}\r\r", Some("Djot trailing soft break removed")),
        ("# a\r\n{}\r\r", Some("Djot trailing soft break removed")),
        (
            "> a \r\n{}\r\r",
            Some("Djot plain space before a soft break removed"),
        ),
        ("{}\r{}\r\r", Some("Djot leading soft break removed")),
        ("{}\r{}\r", Some("Djot leading soft break removed")),
        ("{}\n{.x}\r{%x%}\r", Some("Djot leading soft break removed")),
        ("{}\r\r{}\r", None),
        ("{}\n{}\r\r", None),
        ("word\r{}\n{}\r\r", Some("Djot extra soft break removed")),
        ("word\r{}\n{}\r", Some("Djot extra soft break removed")),
        (
            "> a\r\n{}\r{.x}\r",
            Some("Djot trailing soft break removed"),
        ),
        (
            "# h\r\n\r\nword\r{}\r{}\r",
            Some("Djot extra soft break removed"),
        ),
        (
            "# h\r\n\r\n{}\r{.x}\r",
            Some("Djot leading soft break removed"),
        ),
        ("# a\r{}\n{}\r\r", None),
        ("- a\r{}\n{}\r\r", None),
        ("> a\r{}\n{}\r\r", None),
    ] {
        let result = imported(input);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(
            messages,
            expected.into_iter().collect::<Vec<_>>(),
            "{input:?}"
        );
    }
}

#[test]
fn separate_eventless_attribute_blocks_keep_both_losses() {
    let result = imported("{}\r{}\n\n{.x}\r{.y}\r");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Djot leading soft break removed",
            "Djot leading soft break removed"
        ]
    );
}

#[test]
fn eventless_attribute_loss_combines_with_rendered_text_loss() {
    for (input, expected) in [
        (
            "word \nnext\n\n{}\r{}\r",
            [
                "Djot plain space before a soft break removed",
                "Djot leading soft break removed",
            ],
        ),
        (
            "{}\r{}\n\nword \nnext\n",
            [
                "Djot leading soft break removed",
                "Djot plain space before a soft break removed",
            ],
        ),
    ] {
        let result = imported(input);
        let messages: Vec<_> = result
            .diagnostics
            .iter()
            .filter(|entry| entry.code == "import-whitespace-normalized")
            .map(|entry| entry.message.as_str())
            .collect();
        assert_eq!(messages, expected, "{input:?}");
    }
}

#[test]
fn code_fence_braces_do_not_report_attribute_loss() {
    let result = imported("```\n\n{}\r{}\n\n```\n");
    assert!(
        result
            .diagnostics
            .iter()
            .all(|entry| entry.code != "import-whitespace-normalized")
    );
}

#[test]
fn eventless_attribute_loss_survives_another_leading_loss() {
    let result = imported("{}\r{}\n\n{}{}\nnext\n");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Djot leading soft break removed",
            "Djot leading soft break removed"
        ]
    );
}

#[test]
fn mixed_heading_breaks_do_not_become_trailing_losses() {
    let result = imported("# h\n{.x}\r{}\ra\r\n{%x%}\r\n");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(messages, ["Djot extra soft break removed"]);
}

#[test]
fn original_leading_loss_survives_normalized_mixed_breaks() {
    let result = imported("{}\ra\r{}\nnext\r{%x%}\r");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Djot leading soft break removed",
            "Djot extra soft break removed",
            "Djot trailing soft break removed"
        ]
    );
}

#[test]
fn eventless_loss_stays_between_rendered_losses() {
    let result = imported("word \nnext\n\n{}\r{}\r\n\nword\n{}\nnext\n");
    let messages: Vec<_> = result
        .diagnostics
        .iter()
        .filter(|entry| entry.code == "import-whitespace-normalized")
        .map(|entry| entry.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Djot plain space before a soft break removed",
            "Djot leading soft break removed",
            "Djot extra soft break removed"
        ]
    );
}
