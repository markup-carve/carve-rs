//! Complete 0.1.14 ansi outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole target result.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn output(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    export::to_ansi(&tree, &ExportOptions::default())
        .expect("export")
        .output
}

// tests/unused_definition_survives.rs :: an_abbreviation_definition_survives_ansi [line 41]
#[test]
fn compat01_ansi_e165b193463c() {
    assert_eq!(
        output("*[AB]: expansion\n"),
        "\u{1b}[2m*[AB]: expansion\u{1b}[0m\n"
    );
}

// tests/unused_definition_survives.rs :: a_footnote_definition_keeps_its_caret_on_ansi [line 61]
#[test]
fn compat01_ansi_8a43d85f049b() {
    assert_eq!(
        output("[^n]: a note\n"),
        "\u{1b}[36m\u{1b}[2m[^n]\u{1b}[0m a note\n"
    );
}

// tests/no_nested_links.rs :: crossref_in_label_does_not_nest_in_ansi [line 180]
#[test]
fn compat01_ansi_75d6292c01ff() {
    assert_eq!(
        output("# H\n\n[see </#H>](/outer)"),
        "\u{1b}[1m\u{1b}[95mH\u{1b}[0m\n\u{1b}[95m═\u{1b}[0m\n\n\u{1b}[4m\u{1b}[34msee H\u{1b}[0m\u{1b}[2m (/outer)\u{1b}[0m\n"
    );
}

// tests/plain_smart_typography_mode.rs :: the_mode_does_not_survive_into_the_next_render [line 117]
#[test]
fn compat01_ansi_7c824649fc4b() {
    assert_eq!(output("a...b"), "a…b\n");
}

// tests/non_html_parity.rs :: generated_nbsp_renders_as_ascii_space_not_literal_nbsp [line 129]
#[test]
fn compat01_ansi_0700a98b4920() {
    assert_eq!(output("10\\ kg"), "10 kg\n");
}

// tests/non_html_parity.rs :: ansi_admonition_title_unwraps_nested_strong_only_in_title [line 166]
#[test]
fn compat01_ansi_c0863497ef2a() {
    assert_eq!(
        output("::: note \"a *b* `c`\"\nx\n:::"),
        "\u{1b}[1ma b \u{1b}[93mc\u{1b}[0m\u{1b}[0m\n\nx\n"
    );
}

// tests/non_html_parity.rs :: ansi_admonition_title_unwraps_nested_strong_only_in_title [line 170]
#[test]
fn compat01_ansi_080418885143() {
    assert_eq!(
        output("::: note \"a /em/ d\"\nx\n:::"),
        "\u{1b}[1ma \u{1b}[3mem\u{1b}[0m d\u{1b}[0m\n\nx\n"
    );
}

// tests/non_html_parity.rs :: ansi_admonition_title_unwraps_nested_strong_only_in_title [line 174]
#[test]
fn compat01_ansi_8b855289e73c() {
    assert_eq!(
        output("::: note \"t\"\n*a*\n:::"),
        "\u{1b}[1mt\u{1b}[0m\n\n\u{1b}[1ma\u{1b}[0m\n"
    );
}

// tests/text_targets_keep_critic_comment.rs :: ansi_keeps_a_critic_comment [line 15]
#[test]
fn compat01_ansi_04e1e3e55999() {
    assert_eq!(output("b{# note #}\n"), "b note\n");
}

// tests/unresolved_footnote_targets.rs :: ansi_leaves_an_unresolved_reference_literal_and_unstyled [line 14]
#[test]
fn compat01_ansi_5957029614aa() {
    assert_eq!(output("Use [^a].\n"), "Use [^a].\n");
}

// tests/unresolved_footnote_targets.rs :: ansi_still_styles_a_resolved_reference [line 21]
#[test]
fn compat01_ansi_a1645765dd78() {
    assert_eq!(
        output("Use [^a].\n\n[^a]: A real note.\n"),
        "Use \u{1b}[36m\u{1b}[1m[a]\u{1b}[0m.\n\n\u{1b}[36m\u{1b}[2m[^a]\u{1b}[0m A real note.\n"
    );
}

// tests/unresolved_footnote_targets.rs :: a_definition_for_another_label_does_not_resolve_it [line 44]
#[test]
fn compat01_ansi_ced7cbf5edef() {
    assert_eq!(
        output("Use [^a].\n\n[^b]: Other.\n"),
        "Use [^a].\n\n\u{1b}[36m\u{1b}[2m[^b]\u{1b}[0m Other.\n"
    );
}

// tests/unresolved_footnote_targets.rs :: an_inline_note_is_unaffected [line 51]
#[test]
fn compat01_ansi_74000b92cb1b() {
    assert_eq!(output("Use ^[a note].\n"), "Use (a note).\n");
}

// tests/inline_literal.rs :: carries_no_code_styling_in_ansi [line 206]
#[test]
fn compat01_ansi_a75db2b742b7() {
    assert_eq!(output("`x`"), "\u{1b}[93mx\u{1b}[0m\n");
}

// tests/inline_literal.rs :: carries_no_code_styling_in_ansi [line 207]
#[test]
fn compat01_ansi_760e61780f96() {
    assert_eq!(output("!`x`"), "x\n");
}

// tests/the_ansi_quote_bar_reports_containment.rs :: both_spellings_of_a_lone_quoted_image_get_the_same_bar [line 40]
#[test]
fn compat01_ansi_5d585aa56d57() {
    assert_eq!(
        output("> ![Apollo](a.jpg)\n"),
        "\u{1b}[36m\u{1b}[2m│\u{1b}[0m \u{1b}[35m[img:\u{1b}[0m Apollo\u{1b}[35m]\u{1b}[0m\n"
    );
}

// tests/the_ansi_quote_bar_reports_containment.rs :: both_spellings_of_a_lone_quoted_image_get_the_same_bar [line 41]
#[test]
fn compat01_ansi_ea3d520ef7ed() {
    assert_eq!(
        output(">   ![Apollo](a.jpg)\n"),
        "\u{1b}[36m\u{1b}[2m│\u{1b}[0m \u{1b}[35m[img:\u{1b}[0m Apollo\u{1b}[35m]\u{1b}[0m\n"
    );
}

// tests/the_ansi_quote_bar_reports_containment.rs :: a_quoted_heading_gets_the_bar_on_its_underline_too [line 51]
#[test]
fn compat01_ansi_a4ade5b6db6d() {
    assert_eq!(
        output("> # Heading\n"),
        "\u{1b}[36m\u{1b}[2m│\u{1b}[0m \u{1b}[1m\u{1b}[95mHeading\u{1b}[0m\n\u{1b}[36m\u{1b}[2m│\u{1b}[0m \u{1b}[95m═══════\u{1b}[0m\n"
    );
}

// tests/the_ansi_quote_bar_reports_containment.rs :: the_bar_sits_outside_a_quoted_list_marker [line 77]
#[test]
fn compat01_ansi_be3dc311127a() {
    assert_eq!(
        output("> - item\n"),
        "\u{1b}[36m\u{1b}[2m│\u{1b}[0m \u{1b}[36m•\u{1b}[0m item\n"
    );
}

// tests/the_ansi_quote_bar_reports_containment.rs :: nested_quotes_compose_one_bar_per_level [line 85]
#[test]
fn compat01_ansi_c27ec3305795() {
    assert_eq!(
        output("> > nested\n"),
        "\u{1b}[36m\u{1b}[2m│\u{1b}[0m \u{1b}[36m\u{1b}[2m│\u{1b}[0m nested\n"
    );
}

// tests/the_ansi_quote_bar_reports_containment.rs :: the_blank_line_between_two_quoted_blocks_stays_bare [line 93]
#[test]
fn compat01_ansi_7f25cc670923() {
    assert_eq!(
        output("> one\n>\n> two\n"),
        "\u{1b}[36m\u{1b}[2m│\u{1b}[0m one\n\n\u{1b}[36m\u{1b}[2m│\u{1b}[0m two\n"
    );
}

// tests/the_ansi_quote_bar_reports_containment.rs :: an_unquoted_heading_and_code_block_have_no_bar_at_all [line 107]
#[test]
fn compat01_ansi_793380f4d74a() {
    assert_eq!(
        output("# Heading\n"),
        "\u{1b}[1m\u{1b}[95mHeading\u{1b}[0m\n\u{1b}[95m═══════\u{1b}[0m\n"
    );
}
