use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn djot(input: &str) -> String {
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
fn comments_between_a_table_and_caption_do_not_detach_it() {
    for (input, expected) in [
        ("| a |\n{% x %}\n^ cap\n", "| a |\n^ cap\n"),
        ("| a |\n{% x %}\n{% y %}\n^ cap\n", "| a |\n^ cap\n"),
        (
            "| a |\n|---|\n{% x %}\n^ cap\n  more\n",
            "|= a |\n^ cap\n  more\n",
        ),
        (
            "| a |\n|---|\n{% x %}\n\n^ cap\n  more\n",
            "|= a |\n^ cap\n  more\n",
        ),
        (
            "| a |\n|---|\n^ cap\n  {% x %}  more\n",
            "|= a |\n^ cap\n  {%%}  more\n",
        ),
        (
            "| a |\n|---|\n{% x %}\n^ cap\n| b |\n|---|\n",
            "|= a |\n^ cap\n  \\| b |\n  \\|—|\n",
        ),
    ] {
        assert_eq!(djot(input), expected, "{input:?}");
    }
}

#[test]
fn a_thousand_table_caption_variants_ignore_intervening_comments() {
    for index in 0..1000 {
        let row = format!("| cell{index} |\n");
        let header = if index % 2 == 0 { "|---|\n" } else { "" };
        let caption = format!("^ caption{index}\n");
        let sibling = if index % 5 == 0 { "\nnext\n" } else { "" };
        let table = format!("{row}{header}");
        let expected = djot(&format!("{table}{caption}{sibling}"));
        let comments = "{% x %}\n".repeat(index % 3 + 1);
        let input = format!("{table}{comments}{caption}{sibling}");
        assert_eq!(djot(&input), expected, "{input:?}");
    }
}

#[test]
fn a_comment_between_table_rows_still_ends_the_first_table() {
    for (input, expected) in [
        ("| a |\n{% x %}\n| b |\n", "| a |\n\n| b |\n"),
        ("| a |\n{% x %}\n| b |\n^ cap\n", "| a |\n\n| b |\n^ cap\n"),
    ] {
        assert_eq!(djot(input), expected, "{input:?}");
    }
}
