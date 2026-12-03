//! carve#7479: `%%` after whitespace starts a comment inside a label too (C2-I-077), so its references stay inline.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn import(source: &str, from: ImportFormat) -> String {
    Carve::new()
        .import_from(
            source,
            from,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn references_to_a_label_that_holds_a_comment_are_inline() {
    for (input, expected) in [
        (
            "[a %% b] and [t][a %% b]\n\n[a %% b]: /o\n",
            "[a \\%% b](/o) and [t](/o)\n",
        ),
        (
            "[a %% b][]\n\n[a %% b]: /o \"T\"\n",
            "[a \\%% b](/o \"T\")\n",
        ),
        (
            "![a %% b] and ![t][a %% b]\n\n[a %% b]: /o\n",
            "![a %% b](/o) and ![t](/o)\n",
        ),
        ("[t][a %%]\n\n[a %%]: /o\n", "[t](/o)\n"),
        ("[t][a\n%% b]\n\n[a %% b]: /o\n", "[t](/o)\n"),
        ("[t][a \\%% b]\n\n[a \\%% b]: /o\n", "[t](/o)\n"),
        ("[t][a&nbsp;%% b]\n\n[a&nbsp;%% b]: /o\n", "[t](/o)\n"),
        ("[t][a ` %% ` b]\n\n[a ` %% ` b]: /o\n", "[t](/o)\n"),
        ("x\n\n[a %% b]: /o\n", "x\n"),
    ] {
        for from in [ImportFormat::Gfm, ImportFormat::Markdown] {
            assert_eq!(import(input, from), expected, "{input:?}");
        }
    }
}

#[test]
fn a_marker_without_a_space_before_it_keeps_the_reference() {
    for input in [
        "[a%% b] and [t][a%% b]\n\n[a%% b]: /o\n",
        "[%% b] and [t][%% b]\n\n[%% b]: /o\n",
    ] {
        for from in [ImportFormat::Gfm, ImportFormat::Markdown] {
            assert_eq!(import(input, from), input);
        }
    }
}

#[test]
fn references_in_notes_and_tables_are_inline() {
    for (input, expected) in [
        (
            "a[^n]\n\n[^n]: see [t][a %% b]\n\n[a %% b]: /o\n",
            "a[^n]\n\n[^n]: see [t](/o)\n",
        ),
        (
            "| [a %% b] | [t][a %% b] |\n|---|---|\n\n[a %% b]: /o\n",
            "|= [a \\%% b](/o) |= [t](/o) |\n",
        ),
    ] {
        assert_eq!(import(input, ImportFormat::Gfm), expected, "{input:?}");
    }
}

#[test]
fn a_reference_that_wraps_inside_a_quote_keeps_its_definition() {
    for (input, expected) in [
        ("> [t][a\n> b]\n\n[a b]: /o\n", "> [t][a b]\n\n[a b]: /o\n"),
        (
            "> > [t][a\n> > b]\n\n[a b]: /o\n",
            "> > [t][a b]\n\n[a b]: /o\n",
        ),
        ("> [t][a\nb]\n\n[a b]: /o\n", "> [t][a b]\n\n[a b]: /o\n"),
        (
            "> - [t][a\n>   b]\n\n[a b]: /o\n",
            "> - [t][a b]\n\n[a b]: /o\n",
        ),
        (
            "> [a\n> b]\n\n[a b]: /o\n",
            "> [a\n> b][a b]\n\n[a b]: /o\n",
        ),
        ("> [t][a\n> %% b]\n\n[a %% b]: /o\n", "> [t](/o)\n"),
    ] {
        for from in [ImportFormat::Gfm, ImportFormat::Markdown] {
            assert_eq!(import(input, from), expected, "{input:?}");
        }
    }
}
