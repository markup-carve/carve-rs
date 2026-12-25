//! Complete 0.1.14 fmt outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole target result.

use carve::api::{Carve, FormatOptions};

fn output(source: &str) -> String {
    Carve::new()
        .format(source, &FormatOptions::default())
        .expect("format")
}

// tests/track1_guards_writer_and_tightness.rs :: a_region_marker_stays_adjacent_to_the_list_above_it [line 165]
#[test]
fn compat01_fmt_6b99d77b16fe() {
    assert_eq!(
        output("- a\n\n%% #endregion r\n"),
        "- a\n\n%% #endregion r\n"
    );
}

// tests/symbols.rs :: symbol_attrs_round_trip_in_carve_renderer [line 83]
#[test]
fn compat01_fmt_3c178ec76a76() {
    assert_eq!(output(":rocket:{.big}"), ":rocket:{.big}\n");
}

// tests/precut_writer_bugs.rs :: unclosed_code_with_colon_line_formats_once [line 8]
#[test]
fn compat01_fmt_826569ada303() {
    assert_eq!(output("`x`\n"), "`x`\n");
}

// tests/the_carve_writer_refuses_instead_of_aborting.rs :: the_infallible_entry_point_still_formats [line 82]
#[test]
fn compat01_fmt_937d8f5e5968() {
    assert_eq!(output("-   a\n"), "- a\n");
}

// tests/source_unicode_marker_exhaustion.rs :: source_and_ast_preserve_an_occupied_marker_pool [line 72]
#[test]
fn compat01_fmt_5ebbcc2785fa() {
    assert_eq!(output("ordinary\n"), "ordinary\n");
}

// tests/writer_catches_up.rs :: an_escaped_space_survives_as_an_escape [line 12]
#[test]
fn compat01_fmt_4e9c3c390c9a() {
    assert_eq!(output("10\\ kg\n"), "10\\ kg\n");
}

// tests/writer_catches_up.rs :: an_escaped_space_survives_as_an_escape [line 14]
#[test]
fn compat01_fmt_1180bd212055() {
    assert_eq!(
        output("say\\ 'twas a fine\\ \"day\"\n"),
        "say\\ 'twas a fine\\ \"day\"\n"
    );
}

// tests/writer_catches_up.rs :: the_expanded_backslash_is_not_doubled [line 24]
#[test]
fn compat01_fmt_260851d3a359() {
    assert_eq!(output("10\\ kg\n"), "10\\ kg\n");
}

// tests/writer_catches_up.rs :: an_inline_extension_does_not_escalate_the_document [line 72]
#[test]
fn compat01_fmt_c274f26c6805() {
    assert_eq!(output(":foo[a [b] c]\n"), ":foo[a [b] c]\n");
}

// tests/line_block_thematic_padding.rs :: a_line_block_keeps_the_smart_dash_without_padding_or_escaping [line 3]
#[test]
fn compat01_fmt_15b45797f204() {
    assert_eq!(output("::: |\n---\n"), "::: |\n---\n:::\n");
}

// tests/writer_keeps_invisible_characters.rs :: control_a_whitespace_only_line_is_still_written_empty [line 102]
#[test]
fn compat01_fmt_87a660adb4ae() {
    assert_eq!(output("a\n \nb\n"), "a\n\nb\n");
}

// tests/render_carve.rs :: blank_line_collapse [line 415]
#[test]
fn compat01_fmt_11b8632b13c3() {
    assert_eq!(output("a\n\n\n\nb\n"), "a\n\nb\n");
}

// tests/render_carve.rs :: strips_trailing_whitespace_but_preserves_nbsp [line 528]
#[test]
fn compat01_fmt_9db750a462ee() {
    assert_eq!(output("a  \n   \n"), "a\n \n");
}

// tests/render_carve.rs :: a_literal_caret_and_comma_both_stay_unescaped [line 558]
#[test]
fn compat01_fmt_21347a707ea6() {
    assert_eq!(
        output("^sup^ ,sub, stays literal\n"),
        "^sup^ ,sub, stays literal\n"
    );
}

// tests/render_carve.rs :: a_caret_after_an_unresolved_image_needs_no_escape [line 572]
#[test]
fn compat01_fmt_35fe2b90c9b8() {
    assert_eq!(output("![a][nope]\n^ cap\n"), "![a][nope]\n^ cap\n");
}

// tests/render_carve.rs :: a_caption_marker_in_literal_text_keeps_its_escape [line 583]
#[test]
fn compat01_fmt_fb7080162ae5() {
    assert_eq!(
        output("![Apollo](a.jpg)\n\\^ Figure 1: moon\n"),
        "![Apollo](a.jpg)\n\\^ Figure 1: moon\n"
    );
}

// tests/render_carve.rs :: a_caption_marker_in_literal_text_keeps_its_escape [line 589]
#[test]
fn compat01_fmt_d5c4d4528007() {
    assert_eq!(output("| Value |\n| ^2^ |\n"), "| Value |\n| ^2^ |\n");
}

// tests/render_carve.rs :: part11_minimal_escaping_spot_checks [line 597]
#[test]
fn compat01_fmt_2fd09fa9aa73() {
    assert_eq!(
        output("Carve is a \"post-Markdown\" language - it fixes it. 50% faster: yes (ok).\n"),
        "Carve is a \"post-Markdown\" language - it fixes it. 50% faster: yes (ok).\n"
    );
}

// tests/render_carve.rs :: part11_minimal_escaping_spot_checks [line 612]
#[test]
fn compat01_fmt_102fa68e94aa() {
    assert_eq!(
        output("^sup^ ,sub, stays literal. 50% ok (yes).\n"),
        "^sup^ ,sub, stays literal. 50% ok (yes).\n"
    );
}

// tests/render_carve.rs :: bare_path_is_preserved [line 1017]
#[test]
fn compat01_fmt_395656db571c() {
    assert_eq!(output("{{ chapter.crv }}\n"), "{{ chapter.crv }}\n");
}

// tests/render_carve.rs :: quoted_path_with_spaces_is_preserved [line 1028]
#[test]
fn compat01_fmt_37fec0b4a1ae() {
    assert_eq!(
        output("{{ \"my chapter.crv\" }}\n"),
        "{{ \"my chapter.crv\" }}\n"
    );
}

// tests/render_carve.rs :: section_selection_is_preserved [line 1039]
#[test]
fn compat01_fmt_58cea10f1430() {
    assert_eq!(output("{{ book.crv #intro }}\n"), "{{ book.crv #intro }}\n");
}

// tests/render_carve.rs :: line_range_option_is_preserved [line 1048]
#[test]
fn compat01_fmt_39baeffbd8e9() {
    assert_eq!(
        output("{{ lines.crv @lines:2-3 }}\n"),
        "{{ lines.crv @lines:2-3 }}\n"
    );
}

// tests/render_carve.rs :: shift_options_are_preserved [line 1058]
#[test]
fn compat01_fmt_431cd9b44444() {
    assert_eq!(
        output("{{ shift.crv @shift:2 }}\n"),
        "{{ shift.crv @shift:2 }}\n"
    );
}

// tests/render_carve.rs :: shift_options_are_preserved [line 1063]
#[test]
fn compat01_fmt_d8b285c8da6f() {
    assert_eq!(
        output("{{ shift.crv @shift:auto }}\n"),
        "{{ shift.crv @shift:auto }}\n"
    );
}

// tests/render_carve.rs :: inline_directive_within_a_sentence_is_preserved [line 1072]
#[test]
fn compat01_fmt_cf67c5237b14() {
    assert_eq!(
        output("See {{ inline.crv }} now.\n"),
        "See {{ inline.crv }} now.\n"
    );
}

// tests/render_carve.rs :: directives_in_code_are_left_exactly_as_the_core_produces_them [line 1084]
#[test]
fn compat01_fmt_c93f0ba2aa81() {
    assert_eq!(output("`{{ chapter.crv }}`\n"), "`{{ chapter.crv }}`\n");
}

// tests/render_carve.rs :: runs_that_are_not_shape_well_formed_are_left_to_the_ordinary_writer [line 1108]
#[test]
fn compat01_fmt_c59c76f6dcd6() {
    assert_eq!(output("{{ oops\n"), "{{ oops\n");
}

// tests/render_carve.rs :: runs_that_are_not_shape_well_formed_are_left_to_the_ordinary_writer [line 1109]
#[test]
fn compat01_fmt_4e03e87ec3e5() {
    assert_eq!(output("{{ }}\n"), "{{ }}\n");
}

// tests/render_carve.rs :: runs_that_are_not_shape_well_formed_are_left_to_the_ordinary_writer [line 1110]
#[test]
fn compat01_fmt_3aad18d69dd9() {
    assert_eq!(output("{{ #intro }}\n"), "{{ #intro }}\n");
}

// tests/render_carve.rs :: runs_that_are_not_shape_well_formed_are_left_to_the_ordinary_writer [line 1111]
#[test]
fn compat01_fmt_d836677249e8() {
    assert_eq!(output("{{ @lines:2-4 }}\n"), "{{ @lines:2-4 }}\n");
}

// tests/render_carve.rs :: runs_that_are_not_shape_well_formed_are_left_to_the_ordinary_writer [line 1120]
#[test]
fn compat01_fmt_8ae6d95a877a() {
    assert_eq!(output("{{ \"\" }}\n"), "{{ \"\" }}\n");
}

// tests/render_carve.rs :: runs_that_are_not_shape_well_formed_are_left_to_the_ordinary_writer [line 1121]
#[test]
fn compat01_fmt_05f85c1aaf05() {
    assert_eq!(output("{{ \"   \" }}\n"), "{{ \"   \" }}\n");
}

// tests/render_carve.rs :: a_shaped_directive_with_an_invalid_option_is_preserved_with_its_warning [line 1144]
#[test]
fn compat01_fmt_75e2f548aa9c() {
    assert_eq!(
        output("{{ chapter.crv @bogus:1 }}\n"),
        "{{ chapter.crv @bogus:1 }}\n"
    );
}

// tests/render_carve.rs :: a_shaped_directive_with_a_missing_section_is_preserved_with_its_warning [line 1160]
#[test]
fn compat01_fmt_a71883ac1f76() {
    assert_eq!(output("{{ book.crv #nope }}\n"), "{{ book.crv #nope }}\n");
}

// tests/render_carve.rs :: an_unpreservable_directive_does_not_take_the_rest_of_the_run_with_it [line 1227]
#[test]
fn compat01_fmt_b7574b2ee5ac() {
    assert_eq!(
        output("a {{ x.crv }} b {{ }} c {{ y.crv }} d\n"),
        "a {{ x.crv }} b {{ }} c {{ y.crv }} d\n"
    );
}

// tests/render_carve.rs :: an_unpreservable_directive_does_not_take_the_rest_of_the_run_with_it [line 1234]
#[test]
fn compat01_fmt_a363898b5c04() {
    assert_eq!(
        output("a {{ x.crv }} b {{ oops\n"),
        "a {{ x.crv }} b {{ oops\n"
    );
}

// tests/three_html_import_shapes_the_writer_and_importer_now_rule.rs :: only_the_opening_colon_is_frozen [line 132]
#[test]
fn compat01_fmt_abee6ef72ba9() {
    assert_eq!(output("<p>a :rocket: b</p>"), "\\<p>a :rocket: b\\</p>\n");
}

// tests/three_html_import_shapes_the_writer_and_importer_now_rule.rs :: absent_and_whitespace_only_destinations_follow_presence [line 172]
#[test]
fn compat01_fmt_d33919d11c3d() {
    assert_eq!(output("<p><a>t</a></p>"), "\\<p>\\<a>t\\</a>\\</p>\n");
}

// tests/three_html_import_shapes_the_writer_and_importer_now_rule.rs :: an_images_content_is_its_alternative_text [line 187]
#[test]
fn compat01_fmt_cdd2ea9dba9d() {
    assert_eq!(
        output("<p><img src=\"\" alt=\"logo\"></p>"),
        "\\<p>\\<img src=\"\" alt=\"logo\">\\</p>\n"
    );
}

// tests/three_html_import_shapes_the_writer_and_importer_now_rule.rs :: an_images_content_is_its_alternative_text [line 190]
#[test]
fn compat01_fmt_a680e6ff1c6f() {
    assert_eq!(
        output("<p>a<img src=\"\">b</p>"),
        "\\<p>a\\<img src=\"\">b\\</p>\n"
    );
}

// tests/three_html_import_shapes_the_writer_and_importer_now_rule.rs :: a_blanked_destination_is_never_rebuilt [line 210]
#[test]
fn compat01_fmt_200b880f7c77() {
    assert_eq!(
        output("<p><a href=\"\" title=\"javascript:alert(1)\">click</a></p>"),
        "\\<p>\\<a href=\"\" title=\"javascript:alert(1)\">click\\</a>\\</p>\n"
    );
}

// tests/inline_literal.rs :: handles_multibyte_ipa_content_without_panicking [line 107]
#[test]
fn compat01_fmt_191a4af3b1d9() {
    assert_eq!(output("!`/ˈkʰæːt/`{.ipa}"), "!`/ˈkʰæːt/`{.ipa}\n");
}

// tests/inline_literal.rs :: fmt_widens_the_backtick_fence_when_content_contains_backticks [line 257]
#[test]
fn compat01_fmt_60639cc01afd() {
    assert_eq!(output("!``a`b``"), "!``a`b``\n");
}

// tests/inline_literal.rs :: fmt_widens_the_backtick_fence_when_content_contains_backticks [line 260]
#[test]
fn compat01_fmt_5ba333470693() {
    assert_eq!(output("!`` `x` ``"), "!`` `x` ``\n");
}
