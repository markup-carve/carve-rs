//! Complete 0.1.14 plain outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole target result.

use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};

fn output(source: &str) -> String {
    let tree = api::parse(source, &ParseOptions::default()).expect("parse");
    export::to_plain_text(&tree, &ExportOptions::default())
        .expect("export")
        .output
}

// tests/s4_conformance.rs :: smart_quotes_track_state_across_emphasis_in_non_html_renderers [line 245]
#[test]
fn compat01_plain_711feedb9eac() {
    assert_eq!(output("\"a /b\" c/ d"), "“a b” c d\n");
}

// tests/unused_definition_survives.rs :: an_abbreviation_definition_survives_plain [line 36]
#[test]
fn compat01_plain_37df1a01f87e() {
    assert_eq!(output("*[AB]: expansion\n"), "*[AB]: expansion\n");
}

// tests/unused_definition_survives.rs :: a_footnote_definition_keeps_its_caret_on_plain [line 55]
#[test]
fn compat01_plain_d1b067b88889() {
    assert_eq!(output("[^n]: a note\n"), "[^n]: a note\n");
}

// tests/plain_unresolved_footnote.rs :: an_unresolved_reference_keeps_its_caret [line 18]
#[test]
fn compat01_plain_66be1c70cccd() {
    assert_eq!(output("Use [^a].\n"), "Use [^a].\n");
}

// tests/plain_unresolved_footnote.rs :: it_agrees_with_the_html_target_about_the_same_input [line 26]
#[test]
fn compat01_plain_db0e69bca476() {
    assert_eq!(output("Use [^a].\n"), "Use [^a].\n");
}

// tests/plain_unresolved_footnote.rs :: a_resolved_reference_still_renders_as_a_marker [line 32]
#[test]
fn compat01_plain_9fbc659f6d26() {
    assert_eq!(
        output("Use [^a].\n\n[^a]: A real note.\n"),
        "Use [a].\n\n[^a]: A real note.\n"
    );
}

// tests/plain_unresolved_footnote.rs :: a_definition_for_another_label_does_not_resolve_it [line 40]
#[test]
fn compat01_plain_5ccd5e10e275() {
    assert_eq!(
        output("Use [^a].\n\n[^b]: Other.\n"),
        "Use [^a].\n\n[^b]: Other.\n"
    );
}

// tests/plain_unresolved_footnote.rs :: an_inline_note_is_unaffected [line 47]
#[test]
fn compat01_plain_72482fd3c957() {
    assert_eq!(output("Use ^[a note].\n"), "Use (a note).\n");
}

// tests/plain_unresolved_footnote.rs :: the_label_set_does_not_leak_between_renders [line 55]
#[test]
fn compat01_plain_7dbaa83aad6f() {
    assert_eq!(
        output("Use [^a].\n\n[^a]: A real note.\n"),
        "Use [a].\n\n[^a]: A real note.\n"
    );
}

// tests/plain_unresolved_footnote.rs :: the_label_set_does_not_leak_between_renders [line 58]
#[test]
fn compat01_plain_2357c49f103d() {
    assert_eq!(output("Use [^a].\n"), "Use [^a].\n");
}

// tests/markdown_smart_typography_mode.rs :: every_target_defaults_to_the_glyph [line 75]
#[test]
fn compat01_plain_75399b9ef206() {
    assert_eq!(output("a...b"), "a…b\n");
}

// tests/plain_smart_typography_mode.rs :: code_spans_are_left_alone [line 79]
#[test]
fn compat01_plain_2feccb110a59() {
    assert_eq!(output("`a...b`"), "a...b\n");
}

// tests/plain_smart_typography_mode.rs :: the_mode_does_not_survive_into_the_next_render [line 112]
#[test]
fn compat01_plain_658f5c77f2b6() {
    assert_eq!(output("a...b"), "a…b\n");
}

// tests/non_html_security.rs :: plain_emits_a_control_byte_and_still_strips_del_and_c1 [line 146]
#[test]
fn compat01_plain_dc6661390833() {
    assert_eq!(output("a\u{7f}bc"), "abc\n");
}

// tests/the_markdown_targets_escaping_narrows_on_the_line.rs :: control_the_other_targets_do_not_escape [line 238]
#[test]
fn compat01_plain_9cb238a56b7c() {
    assert_eq!(output("a _ b"), "a _ b\n");
}

// tests/non_html_parity.rs :: plain_text_links_render_visible_text_not_destination [line 105]
#[test]
fn compat01_plain_7b1a949aacc0() {
    assert_eq!(output("[t](u)"), "t\n");
}

// tests/non_html_parity.rs :: plain_text_links_render_visible_text_not_destination [line 106]
#[test]
fn compat01_plain_0c38f84e54f6() {
    assert_eq!(output("[t](u \"ti\")"), "t\n");
}

// tests/non_html_parity.rs :: plain_text_links_render_visible_text_not_destination [line 107]
#[test]
fn compat01_plain_ad946dd4b3f3() {
    assert_eq!(output("[a][r]\n\n[r]: /u \"T\""), "a\n");
}

// tests/non_html_parity.rs :: plain_text_links_render_visible_text_not_destination [line 108]
#[test]
fn compat01_plain_1ea725e74393() {
    assert_eq!(output("<https://x>"), "https://x\n");
}

// tests/non_html_parity.rs :: generated_nbsp_renders_as_ascii_space_not_literal_nbsp [line 128]
#[test]
fn compat01_plain_e60d5bc799fe() {
    assert_eq!(output("10\\ kg"), "10 kg\n");
}

// tests/renderer_autolink_display.rs :: non_html_renderers_show_raw_autolink_content [line 11]
#[test]
fn compat01_plain_09db7b1943b9() {
    assert_eq!(output("<me@example.com>"), "me@example.com\n");
}

// tests/text_targets_keep_critic_comment.rs :: plain_keeps_a_critic_comment [line 10]
#[test]
fn compat01_plain_32087fe7da32() {
    assert_eq!(output("b{# note #}\n"), "b note\n");
}

// tests/presentation_targets_keep_authored_text.rs :: a_quote_without_an_attribution_is_unchanged [line 182]
#[test]
fn compat01_plain_11eb54cf4ace() {
    assert_eq!(output("> q\n"), "\"q\"\n");
}

// tests/plain_keeps_leading_cell.rs :: an_empty_first_cell_keeps_its_column [line 18]
#[test]
fn compat01_plain_3516a76275d2() {
    assert_eq!(output("| | b |\n| c | d |\n"), " | b\nc | d\n");
}

// tests/plain_keeps_leading_cell.rs :: the_row_keeps_its_field_count [line 29]
#[test]
fn compat01_plain_4d03808099be() {
    assert_eq!(output("| | b |\n| c | d |\n"), " | b\nc | d\n");
}

// tests/plain_keeps_leading_cell.rs :: trailing_whitespace_is_still_trimmed [line 56]
#[test]
fn compat01_plain_8d419eeaaaec() {
    assert_eq!(output("|= A |= B |\n| x |  |\n"), "A | B\nx |\n");
}

// tests/plain_keeps_leading_cell.rs :: blank_lines_around_the_document_are_still_dropped [line 63]
#[test]
fn compat01_plain_30dc8d437c1e() {
    assert_eq!(output("\n\n\nhello\n\n\n"), "hello\n");
}
