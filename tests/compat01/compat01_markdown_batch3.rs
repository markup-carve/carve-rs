//! Complete 0.1.14 markdown outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole target result.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn output(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    export::to_markdown(&tree, &ExportOptions::default())
        .expect("export")
        .output
}

// tests/s4_conformance.rs :: smart_quotes_track_state_across_emphasis_in_non_html_renderers [line 244]
#[test]
fn compat01_markdown_3e0bcda0c06a() {
    assert_eq!(output("\"a /b\" c/ d"), "“a *b” c* d\n");
}

// tests/s4_conformance.rs :: smart_quotes_track_state_across_emphasis_in_non_html_renderers [line 247]
#[test]
fn compat01_markdown_12258146a7f3() {
    assert_eq!(output("\"a\n\n\"b"), "“a\n\n“b\n");
}

// tests/unused_definition_survives.rs :: an_abbreviation_definition_survives_markdown [line 31]
// C2-T-084 leaves the definition out.
#[test]
fn compat01_markdown_8150946002c9() {
    assert_eq!(output("*[AB]: expansion\n"), "");
}

// tests/unused_definition_survives.rs :: an_abbreviation_definition_survives_beside_its_use [line 49]
// C2-T-084 leaves the definition out.
#[test]
fn compat01_markdown_c4b5124a9a36() {
    assert_eq!(
        output("*[AB]: expansion\n\nAB here.\n"),
        "<abbr title=\"expansion\">AB</abbr> here.\n"
    );
}

// tests/unused_definition_survives.rs :: a_footnote_definition_keeps_its_caret_on_markdown [line 67]
#[test]
fn compat01_markdown_dc2cf04d4cc5() {
    assert_eq!(output("[^n]: a note\n"), "[^n]: a note\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: moves_leading_padding_outside_a_strong_run [line 14]
#[test]
fn compat01_markdown_b670832ece7e() {
    assert_eq!(output("a{* b*}c\n"), "a **b**c\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: moves_trailing_padding_outside_a_strong_run [line 20]
#[test]
fn compat01_markdown_a27d90aebdda() {
    assert_eq!(output("a{*b *}c\n"), "a**b** c\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: moves_padding_outside_an_italic_run [line 26]
#[test]
fn compat01_markdown_d12abd74d91d() {
    assert_eq!(output("a{/ i /}b\n"), "a *i* b\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: moves_padding_outside_a_strike_run [line 32]
#[test]
fn compat01_markdown_03f7f2df6bff() {
    assert_eq!(output("a{~ s ~}b\n"), "a ~~s~~ b\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: never_emits_a_run_that_cannot_open_emphasis [line 38]
#[test]
fn compat01_markdown_a1d8011b4cfd() {
    assert_eq!(output("a{* b*}c\n"), "a **b**c\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: falls_back_to_inline_html_when_the_content_is_only_padding [line 44]
#[test]
fn compat01_markdown_3f36a077bab3() {
    assert_eq!(output("a{* *}b\n"), "a<strong> </strong>b\n");
}

// tests/markdown_emphasis_pads_outside_the_delimiters.rs :: leaves_an_unpadded_run_exactly_as_it_was [line 50]
#[test]
fn compat01_markdown_df91b8e611c0() {
    assert_eq!(output("x {*y*} z\n"), "x **y** z\n");
}

// tests/markdown_unicode_marker_exhaustion.rs :: full_pool_goldens_preserve_source_and_ast_rendering [line 42]
#[test]
fn compat01_markdown_b14421787bae() {
    assert_eq!(output("ordinary\n"), "ordinary\n");
}

// tests/markdown_unicode_marker_exhaustion.rs :: partial_marker_families_touching_escapes_preserve_authored_text [line 144]
#[test]
fn compat01_markdown_6329c66b7956() {
    assert_eq!(output("ordinary\n"), "ordinary\n");
}

// tests/no_nested_links.rs :: crossref_in_label_does_not_nest_in_markdown [line 171]
#[test]
fn compat01_markdown_33946955364d() {
    assert_eq!(
        output("# H\n\n[see </#H>](/outer)"),
        "# H\n\n[see H](/outer)\n"
    );
}

// tests/no_nested_links.rs :: unreferenced_heading_keeps_plain_markdown [line 198]
#[test]
fn compat01_markdown_e7fac5cb0919() {
    assert_eq!(
        output("# H\n\n[see </#H>](/outer)"),
        "# H\n\n[see H](/outer)\n"
    );
}

// tests/markdown_hard_break_backslash.rs :: an_explicit_hard_break_is_a_backslash [line 15]
#[test]
fn compat01_markdown_a3a11f59db4a() {
    assert_eq!(output("a\\\nb\n"), "a\\\nb\n");
}

// tests/markdown_hard_break_backslash.rs :: no_line_ends_in_whitespace [line 22]
#[test]
fn compat01_markdown_2feae8f96cc1() {
    assert_eq!(output("a\\\nb\n"), "a\\\nb\n");
}

// tests/markdown_hard_break_backslash.rs :: a_soft_break_stays_a_plain_newline [line 39]
#[test]
fn compat01_markdown_0355c4757d71() {
    assert_eq!(output("a\nb\n"), "a\nb\n");
}

// tests/markdown_task_item_continuation_pad.rs :: a_task_item_holding_only_a_paragraph_is_unchanged [line 85]
#[test]
fn compat01_markdown_dabc0d929be8() {
    assert_eq!(
        output("- [ ] todo\n- [x] done\n"),
        "- [ ] todo\n- [x] done\n"
    );
}

// tests/the_markdown_target_carries_attributes_on_an_unspellable_inline.rs :: every_attribute_kind_reaches_the_element [line 33]
#[test]
fn compat01_markdown_ceef8315477d() {
    assert_eq!(output("id {^2^}{#sid} y"), "id <sup id=\"sid\">2</sup> y\n");
}

// tests/the_markdown_target_carries_attributes_on_an_unspellable_inline.rs :: every_attribute_kind_reaches_the_element [line 45]
#[test]
fn compat01_markdown_ee2dcc97338c() {
    assert_eq!(
        output("sub {,s,}{#k .c} y"),
        "sub <sub id=\"k\" class=\"c\">s</sub> y\n"
    );
}

// tests/plain_smart_typography_mode.rs :: the_mode_does_not_survive_into_the_next_render [line 111]
#[test]
fn compat01_markdown_7aa5107e1e0c() {
    assert_eq!(output("a...b"), "a…b\n");
}

// tests/markdown_list_tightness_reads_back.rs :: a_nested_list_does_not_loosen_the_item_above_it [line 97]
#[test]
fn compat01_markdown_02e3311ffd4c() {
    assert_eq!(output("- parent\n  - child\n"), "- parent\n  - child\n");
}

// tests/markdown_list_tightness_reads_back.rs :: an_ordered_marker_starting_at_one_drops_the_separator [line 136]
#[test]
fn compat01_markdown_ee1e96da26f6() {
    assert_eq!(output("- a\n  1. b\n"), "- a\n  1. b\n");
}

// tests/markdown_list_tightness_reads_back.rs :: a_tight_list_of_plain_items_is_unchanged [line 169]
#[test]
fn compat01_markdown_da314c913785() {
    assert_eq!(output("- a\n- b\n"), "- a\n- b\n");
}

// tests/non_html_parity.rs :: markdown_critic_delete_renders_as_del_element [line 100]
#[test]
fn compat01_markdown_a55c939d37f3() {
    assert_eq!(output("{+ins+}"), "<ins>ins</ins>\n");
}

// tests/non_html_parity.rs :: generated_nbsp_renders_as_ascii_space_not_literal_nbsp [line 131]
#[test]
fn compat01_markdown_0210d79c6345() {
    assert_eq!(output("10\\ kg"), "10 kg\n");
}

// tests/non_html_parity.rs :: markdown_admonition_title_unwraps_nested_strong_only_in_title [line 150]
#[test]
fn compat01_markdown_54fe098a08f6() {
    assert_eq!(
        output("::: note \"a *b* `c`\"\nx\n:::"),
        "**a b `c`**\n\nx\n"
    );
}

// tests/non_html_parity.rs :: markdown_admonition_title_unwraps_nested_strong_only_in_title [line 154]
#[test]
fn compat01_markdown_d8f43a93a461() {
    assert_eq!(
        output("::: note \"a /em/ d\"\nx\n:::"),
        "**a *em* d**\n\nx\n"
    );
}

// tests/non_html_parity.rs :: markdown_admonition_title_unwraps_nested_strong_only_in_title [line 158]
#[test]
fn compat01_markdown_350c215dec2d() {
    assert_eq!(output("::: note \"t\"\n*a*\n:::"), "**t**\n\n**a**\n");
}

// tests/renderer_autolink_display.rs :: non_html_renderers_show_raw_autolink_content [line 5]
#[test]
fn compat01_markdown_615ac2c5929f() {
    assert_eq!(output("<me@example.com>"), "<me@example.com>\n");
}

// tests/renderer_autolink_display.rs :: non_html_renderers_show_raw_autolink_content [line 9]
#[test]
fn compat01_markdown_bdae14559112() {
    assert_eq!(output("<mailto:a@b>"), "<mailto:a@b>\n");
}

// tests/markdown_underscore_escapes.rs :: an_asterisk_between_word_characters_stays_escaped [line 43]
#[test]
fn compat01_markdown_55fa17027ec4() {
    assert_eq!(output("a*b*c"), "a\\*b\\*c\n");
}

// tests/markdown_underscore_escapes.rs :: code_spans_are_untouched [line 48]
#[test]
fn compat01_markdown_fbb61368b53c() {
    assert_eq!(output("`code_span`"), "`code_span`\n");
}

// tests/markdown_underscore_escapes.rs :: an_identifier_beside_real_emphasis [line 91]
#[test]
fn compat01_markdown_dc7bd892bf5b() {
    assert_eq!(
        output("company_id and *strong*"),
        "company_id and **strong**\n"
    );
}

// tests/text_targets_keep_critic_comment.rs :: markdown_keeps_a_critic_comment [line 39]
#[test]
fn compat01_markdown_d9f83b9e7d88() {
    assert_eq!(
        output("b{# note #}\n"),
        "b<span class=\"critic-comment\"> note </span>\n"
    );
}

// tests/text_targets_keep_critic_comment.rs :: markdown_escapes_the_comment_text [line 48]
#[test]
fn compat01_markdown_16ff1ef4c96a() {
    assert_eq!(
        output("b{# *not emphasis* #}\n"),
        "b<span class=\"critic-comment\"> \\*not emphasis\\* </span>\n"
    );
}

// tests/markdown_wrapper_hard_breaks.rs :: an_escaped_literal_backslash_is_not_a_hard_break [line 28]
#[test]
fn compat01_markdown_a81b932d7d9b() {
    assert_eq!(
        output(":: word\\\\\n: definition\n"),
        "**word\\\\**\n\ndefinition\n"
    );
}

// tests/markdown_bullet.rs :: keeps_two_adjacent_lists_apart [line 7]
#[test]
fn compat01_markdown_a70c0c517ca2() {
    assert_eq!(output("- a\n- b\n\n* c\n* d\n"), "- a\n- b\n\n* c\n* d\n");
}

// tests/markdown_bullet.rs :: keeps_the_bullet_on_a_task_list [line 14]
#[test]
fn compat01_markdown_3b3439bc7019() {
    assert_eq!(output("* [x] done\n"), "* [x] done\n");
}

// tests/markdown_bullet.rs :: leaves_a_hyphen_list_alone [line 19]
#[test]
fn compat01_markdown_155c4dd8fca4() {
    assert_eq!(output("- a\n"), "- a\n");
}

// tests/presentation_targets_keep_authored_text.rs :: the_table_caption_is_body_text_after_a_blank_line [line 73]
#[test]
fn compat01_markdown_0c9e510459e6() {
    assert_eq!(
        output("|= H |\n| a |\n^ Table caption\n"),
        "| H |\n| --- |\n| a |\n\nTable caption\n"
    );
}

// tests/presentation_targets_keep_authored_text.rs :: an_uncaptioned_table_is_unchanged [line 83]
#[test]
fn compat01_markdown_085b436dd262() {
    assert_eq!(output("|= H |\n| a |\n"), "| H |\n| --- |\n| a |\n");
}

// tests/presentation_targets_keep_authored_text.rs :: a_block_after_a_captioned_table_stays_separate [line 93]
#[test]
fn compat01_markdown_39efbf5caf25() {
    assert_eq!(
        output("|= H |\n| a |\n^ Cap\n\nafter\n"),
        "| H |\n| --- |\n| a |\n\nCap\n\nafter\n"
    );
}

// tests/presentation_targets_keep_authored_text.rs :: a_quote_without_an_attribution_is_unchanged [line 181]
#[test]
fn compat01_markdown_ad9db67a418b() {
    assert_eq!(output("> q\n"), "> q\n");
}

// tests/the_markdown_targets_escape_carriers_are_picked.rs :: control_an_ordinary_document_is_unchanged [line 243]
#[test]
fn compat01_markdown_05f96d7c0dce() {
    assert_eq!(
        output("# Title\n\nA *bold* word, `code_span`, and a [link](/u).\n"),
        "# Title\n\nA **bold** word, `code_span`, and a [link](/u).\n"
    );
}

// tests/unresolved_footnote_targets.rs :: markdown_escapes_an_unresolved_reference [line 31]
#[test]
fn compat01_markdown_3651d60edb3c() {
    assert_eq!(output("Use [^a].\n"), "Use \\[^a\\].\n");
}

// tests/unresolved_footnote_targets.rs :: markdown_keeps_a_resolved_reference_as_a_real_footnote [line 37]
#[test]
fn compat01_markdown_04812cb05680() {
    assert_eq!(
        output("Use [^a].\n\n[^a]: A real note.\n"),
        "Use [^a].\n\n[^a]: A real note.\n"
    );
}

// tests/unresolved_footnote_targets.rs :: a_definition_for_another_label_does_not_resolve_it [line 45]
#[test]
fn compat01_markdown_4e4d0dbea4b8() {
    assert_eq!(
        output("Use [^a].\n\n[^b]: Other.\n"),
        "Use \\[^a\\].\n\n[^b]: Other.\n"
    );
}

// tests/the_markdown_target_keeps_frontmatter.rs :: frontmatter_is_emitted_first_with_a_bare_opener_for_yaml [line 14]
#[test]
fn compat01_markdown_eb19ca51b85a() {
    assert_eq!(
        output("---\ntitle: Hi\n---\n\n# H\n\ntext\n"),
        "---\ntitle: Hi\n---\n\n# H\n\ntext\n"
    );
}

// tests/the_markdown_target_keeps_frontmatter.rs :: a_format_that_is_not_yaml_keeps_its_token [line 22]
#[test]
fn compat01_markdown_e4c2c378d2f3() {
    assert_eq!(
        output("---toml\nt = 1\n---\n\nx\n"),
        "---toml\nt = 1\n---\n\nx\n"
    );
}

// tests/the_markdown_target_keeps_frontmatter.rs :: a_spaced_yaml_opener_is_spelled_bare [line 30]
#[test]
fn compat01_markdown_ddf09b08b992() {
    assert_eq!(
        output("--- yaml\na: 1\n---\n\nx\n"),
        "---\na: 1\n---\n\nx\n"
    );
}

// tests/the_markdown_target_keeps_frontmatter.rs :: a_document_that_is_only_frontmatter_needs_no_blank_line_after_it [line 37]
#[test]
fn compat01_markdown_983c5c6a41e6() {
    assert_eq!(output("---\na: 1\n---\n"), "---\na: 1\n---\n");
}

// tests/the_markdown_target_keeps_frontmatter.rs :: the_emitted_block_is_a_fixed_point_which_is_what_the_round_trip_buys [line 48]
#[test]
fn compat01_markdown_a7559edc97e8() {
    assert_eq!(
        output("---toml\nt = 1\n---\n\nx\n"),
        "---toml\nt = 1\n---\n\nx\n"
    );
}

// tests/the_markdown_target_keeps_frontmatter.rs :: a_trojan_source_control_goes_like_every_other_byte [line 55]
#[test]
fn compat01_markdown_72f7be72285a() {
    assert_eq!(
        output("---\na: \u{202e}b\n---\n\nx\n"),
        "---\na: b\n---\n\nx\n"
    );
}

// tests/markdown_ordered_delimiter.rs :: a_paren_delimiter_survives [line 13]
#[test]
fn compat01_markdown_9b76c7e68f49() {
    assert_eq!(output("1) one\n2) two\n"), "1) one\n2) two\n");
}

// tests/markdown_ordered_delimiter.rs :: a_dot_delimiter_survives [line 18]
#[test]
fn compat01_markdown_629bc893d31e() {
    assert_eq!(output("1. one\n2. two\n"), "1. one\n2. two\n");
}

// tests/markdown_ordered_delimiter.rs :: two_adjacent_lists_stay_apart [line 23]
#[test]
fn compat01_markdown_cc18efdeec54() {
    assert_eq!(
        output("1. a\n2. b\n\n1) c\n2) d\n"),
        "1. a\n2. b\n\n1) c\n2) d\n"
    );
}

// tests/markdown_ordered_delimiter.rs :: an_explicit_start_works_with_either_delimiter [line 31]
#[test]
fn compat01_markdown_a7aae34fa097() {
    assert_eq!(output("3) three\n4) four\n"), "3) three\n4) four\n");
}

// tests/markdown_ordered_delimiter.rs :: an_explicit_start_works_with_either_delimiter [line 35]
#[test]
fn compat01_markdown_5680228bb968() {
    assert_eq!(output("3. three\n4. four\n"), "3. three\n4. four\n");
}
