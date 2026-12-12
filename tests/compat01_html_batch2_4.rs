//! Complete 0.1.14 HTML outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole rendered result.

use carve::{RenderOptions, render};

// tests/mention_boundaries.rs :: mention_keeps_interior_dot [line 6]
#[test]
fn compat01_html_97d7d3607556() {
    assert_eq!(
        render("Ping @john.doe today.", &RenderOptions::default()),
        "<p>Ping <span class=\"mention\"><strong>@john.doe</strong></span> today.</p>"
    );
}

// tests/mention_boundaries.rs :: mention_trailing_dot_is_punctuation [line 15]
#[test]
fn compat01_html_174a1910103a() {
    assert_eq!(
        render("Reach @markus. end", &RenderOptions::default()),
        "<p>Reach <span class=\"mention\"><strong>@markus</strong></span>. end</p>"
    );
}

// tests/mention_boundaries.rs :: email_is_not_a_mention [line 24]
#[test]
fn compat01_html_ecc7641706e9() {
    assert_eq!(
        render("Write me@example.com please.", &RenderOptions::default()),
        "<p>Write me@example.com please.</p>"
    );
}

// tests/mention_boundaries.rs :: apostrophe_after_a_mention_is_a_right_quote [line 33]
#[test]
fn compat01_html_dcadcaf9819d() {
    assert_eq!(
        render("That is @john's idea.", &RenderOptions::default()),
        "<p>That is <span class=\"mention\"><strong>@john</strong></span>’s idea.</p>"
    );
}

// tests/list_table.rs :: without_extension_stays_plain_div [line 586]
#[test]
fn compat01_html_8451715311bc() {
    assert_eq!(
        render(
            "::: list-table \"Cap\"\n- - A\n  - B\n:::",
            &RenderOptions::default()
        ),
        "<div class=\"list-table\">\n  <p class=\"admonition-title\">Cap</p>\n  <ul>\n    <li>\n      <ul>\n        <li>A</li>\n        <li>B</li>\n      </ul>\n    </li>\n  </ul>\n</div>"
    );
}

// tests/quoted_attribute_without_quote_prefix.rs :: a_wrapped_attribute_without_the_quote_prefix_stays_text [line 6]
#[test]
fn compat01_html_ec5afd63154d() {
    assert_eq!(
        render("> {.a\n.b}", &RenderOptions::default()),
        "<blockquote><p>{.a\n.b}</p></blockquote>"
    );
}

// tests/render_carve.rs :: all_space_verbatim_content_is_preserved_not_collapsed [line 712]
#[test]
fn compat01_html_3350c5984c5a() {
    assert_eq!(
        render("`  `", &RenderOptions::default()),
        "<p><code>  </code></p>"
    );
}

// tests/tab_indented_footnote_continuation_positions.rs :: a_tab_indented_quote_uses_its_authored_body_base [line 140]
#[test]
fn compat01_html_e396763038e1() {
    assert_eq!(
        render(
            "[^a]: note\n\n\t> q\n\nsee[^a]\n",
            &RenderOptions::default()
        ),
        "<p>see<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note</p>\n      <blockquote><p>q</p></blockquote>\n      <p><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/resolved_reference_keeps_ref.rs :: a_resolved_reference_still_renders_as_a_link [line 77]
#[test]
fn compat01_html_4c21ea4fa8a3() {
    assert_eq!(
        render("see [t][r].\n\n[r]: /u\n", &RenderOptions::default()),
        "<p>see <a href=\"/u\">t</a>.</p>"
    );
}

// tests/line_block_stanza_continuity.rs :: description_payload_markers_are_verse_lines [line 5]
#[test]
fn compat01_html_7268e4f06eca() {
    assert_eq!(
        render(
            ":: u\n: ::: |\n  ~~~\n  ~~~\nb\n",
            &RenderOptions::default()
        ),
        "<dl>\n  <dt>u</dt>\n  <dd>\n    <div class=\"line-block\">\n      <p>~~~<br>\n~~~<br>\nb</p>\n    </div>\n  </dd>\n</dl>"
    );
}

// tests/line_block_stanza_continuity.rs :: a_quoted_description_span_preserves_the_prior_stanza [line 14]
#[test]
fn compat01_html_09d198101f12() {
    assert_eq!(
        render(
            "> :: t\n> : ::: |\n>   x\n>   %%%\n>\n>   %%%\nb\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n  <dl>\n    <dt>t</dt>\n    <dd>\n      <div class=\"line-block\">\n        <p>x<br>\nb</p>\n      </div>\n    </dd>\n  </dl>\n</blockquote>"
    );
}

// tests/line_block_stanza_continuity.rs :: a_quoted_description_span_preserves_the_prior_stanza [line 17]
#[test]
fn compat01_html_2790d5e01835() {
    assert_eq!(
        render(
            "> :: t\n> : ::: |\n>   %%%\n>\n>   %%%\nb\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n  <dl>\n    <dt>t</dt>\n    <dd>\n      <div class=\"line-block\">\n\n      </div>\n    </dd>\n  </dl>\n</blockquote>\n<p>b</p>"
    );
}

// tests/line_block_stanza_continuity.rs :: a_quoted_description_span_preserves_the_prior_stanza [line 23]
#[test]
fn compat01_html_5e792c073120() {
    assert_eq!(
        render(
            "> :: t\n> : ::: |\n>   x\n>\n>   %%%\n>   y\n>   %%%\nb\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n  <dl>\n    <dt>t</dt>\n    <dd>\n      <div class=\"line-block\">\n        <p>x</p>\n      </div>\n    </dd>\n  </dl>\n</blockquote>\n<p>b</p>"
    );
}

// tests/line_block_stanza_continuity.rs :: a_code_spelling_inside_a_matched_comment_hides_no_later_stanza [line 38]
#[test]
fn compat01_html_1d26a2b4b230() {
    assert_eq!(
        render(
            "> %%%\n> ~~~\n> %%%\n> ::: |\n> x\n> # h\nb\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n  <div class=\"line-block\">\n    <p>x<br>\n# h<br>\nb</p>\n  </div>\n</blockquote>"
    );
}

// tests/trojan_source_hardening.rs :: heading_id_is_nfc_normalized [line 11]
#[test]
fn compat01_html_3856cb084e3c() {
    assert_eq!(
        render("# Cafe\u{301}", &RenderOptions::default()),
        "<section id=\"Café\">\n  <h1>Cafe\u{301}</h1>\n</section>"
    );
}

// tests/trojan_source_hardening.rs :: heading_id_is_nfc_normalized [line 12]
#[test]
fn compat01_html_c465c13a5429() {
    assert_eq!(
        render("# Café", &RenderOptions::default()),
        "<section id=\"Café\">\n  <h1>Café</h1>\n</section>"
    );
}

// tests/trojan_source_hardening.rs :: heading_id_strips_bidi_and_zero_width_controls [line 28]
#[test]
fn compat01_html_556c7d99056d() {
    assert_eq!(
        render("# A\u{202e}B\u{200b}C", &RenderOptions::default()),
        "<section id=\"ABC\">\n  <h1>AB\u{200b}C</h1>\n</section>"
    );
}

// tests/trojan_source_hardening.rs :: text_strips_bidi_override_controls [line 57]
#[test]
fn compat01_html_0bb8ef814655() {
    assert_eq!(render("a\u{202e}b", &RenderOptions::default()), "<p>ab</p>");
}

// tests/trojan_source_hardening.rs :: code_span_strips_bidi_override_controls [line 73]
#[test]
fn compat01_html_f91e58351fde() {
    assert_eq!(
        render("`a\u{202e}b`", &RenderOptions::default()),
        "<p><code>ab</code></p>"
    );
}

// tests/trojan_source_hardening.rs :: text_keeps_directional_marks_and_zero_width [line 93]
#[test]
fn compat01_html_2909605e11bb() {
    assert_eq!(
        render("a\u{200e}b", &RenderOptions::default()),
        "<p>a\u{200e}b</p>"
    );
}

// tests/trojan_source_hardening.rs :: text_keeps_directional_marks_and_zero_width [line 94]
#[test]
fn compat01_html_713787362318() {
    assert_eq!(
        render("a\u{200b}b", &RenderOptions::default()),
        "<p>a\u{200b}b</p>"
    );
}

// tests/marker_line_sublist.rs :: following_same_indent_markers_merge_into_marker_line_sublist [line 14]
#[test]
fn compat01_html_a4c93f115692() {
    assert_eq!(
        render("- - A\n  - B\n  - C\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>A</li>\n      <li>B</li>\n      <li>C</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/marker_line_sublist.rs :: star_bullet_marker_line_sublist_merges [line 32]
#[test]
fn compat01_html_0db1353e4102() {
    assert_eq!(
        render("* - A\n  - B\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>A</li>\n      <li>B</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/marker_line_sublist.rs :: ordered_outer_marker_line_sublist_merges [line 40]
#[test]
fn compat01_html_0a5c98b94b18() {
    assert_eq!(
        render("1. - A\n   - B\n", &RenderOptions::default()),
        "<ol>\n  <li>\n    <ul>\n      <li>A</li>\n      <li>B</li>\n    </ul>\n  </li>\n</ol>"
    );
}

// tests/marker_line_sublist.rs :: flush_left_lazy_after_marker_line_sublist_folds_into_inner_item [line 51]
#[test]
fn compat01_html_2c3e429586e9() {
    assert_eq!(
        render("- - b\nlazy\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>b\nlazy</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/ruled_5671_region_list_boundary.rs :: a_region_marker_at_list_column_splits_matching_items [line 6]
#[test]
fn compat01_html_f0aa1eb88e6b() {
    assert_eq!(
        render("- a\n%% #region x\n- b\n", &RenderOptions::default()),
        "<ul>\n  <li>a</li>\n</ul>\n<ul>\n  <li>b</li>\n</ul>"
    );
}

// tests/raw_block.rs :: an_item_still_drops_a_child_that_renders_nothing [line 185]
#[test]
fn compat01_html_4dc621dd49ad() {
    assert_eq!(
        render("- a\n\n  %% c\n", &RenderOptions::default()),
        "<ul>\n  <li>a</li>\n</ul>"
    );
}

// tests/thematic_break.rs :: a_break_interrupts_a_paragraph_and_heading [line 92]
#[test]
fn compat01_html_11b135d1cc55() {
    assert_eq!(
        render("# H\n***", &RenderOptions::default()),
        "<section id=\"H\">\n  <h1>H</h1>\n  <hr>\n</section>"
    );
}

// tests/non_html_parity.rs :: generated_nbsp_renders_as_ascii_space_not_literal_nbsp [line 130]
#[test]
fn compat01_html_8b06ab7ac777() {
    assert_eq!(
        render("10\\ kg", &RenderOptions::default()),
        "<p>10&nbsp;kg</p>"
    );
}

// tests/label_whitespace_key.rs :: links_and_images_normalize_space_runs_in_labels [line 5]
#[test]
fn compat01_html_406589af7861() {
    assert_eq!(
        render("[t][ a  b ]\n\n[a b]: /u\n", &RenderOptions::default()),
        "<p><a href=\"/u\">t</a></p>"
    );
}

// tests/label_whitespace_key.rs :: links_and_images_normalize_space_runs_in_labels [line 6]
#[test]
fn compat01_html_5e3a75d1b783() {
    assert_eq!(
        render("![x][ a  b ]\n\n[a b]: /i\n", &RenderOptions::default()),
        "<img src=\"/i\" alt=\"x\">"
    );
}

// tests/label_whitespace_key.rs :: labels_remain_case_sensitive_and_preserve_non_ascii_whitespace [line 11]
#[test]
fn compat01_html_bef7a097ba22() {
    assert_eq!(
        render("[t][A B]\n\n[a b]: /u\n", &RenderOptions::default()),
        "<p>[t][A B]</p>"
    );
}

// tests/label_whitespace_key.rs :: labels_remain_case_sensitive_and_preserve_non_ascii_whitespace [line 12]
#[test]
fn compat01_html_074bd79bc3c2() {
    assert_eq!(
        render("[t][a b]\n\n[a b]: /u\n", &RenderOptions::default()),
        "<p>[t][a&nbsp;b]</p>"
    );
}

// tests/label_whitespace_key.rs :: footnotes_use_the_same_key_and_first_definition_wins [line 23]
#[test]
fn compat01_html_aee7d7781d01() {
    assert_eq!(
        render(
            "[^ a  b ]\n\n[^a b]: first\n\n[^ a  b ]: second\n",
            &RenderOptions::default()
        ),
        "<p><a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>first<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/ruled_5670_abbreviation_edges.rs :: abbreviation_boundary_crosses_eligible_inline_nodes [line 6]
#[test]
fn compat01_html_33f932830f41() {
    assert_eq!(
        render("[w[HTML](u)]()\n\n*[HTML]: t\n", &RenderOptions::default()),
        "<p><a href=\"\">wHTML</a></p>"
    );
}

// tests/ruled_5670_abbreviation_edges.rs :: abbreviation_boundary_crosses_eligible_inline_nodes [line 10]
#[test]
fn compat01_html_571decd19b99() {
    assert_eq!(
        render("w{*HTML*}\n\n*[HTML]: t\n", &RenderOptions::default()),
        "<p>w<strong>HTML</strong></p>"
    );
}

// tests/ruled_5670_abbreviation_edges.rs :: abbreviation_boundary_crosses_eligible_inline_nodes [line 14]
#[test]
fn compat01_html_8921b89a2a15() {
    assert_eq!(
        render("`w`{*HTML*}\n\n*[HTML]: t\n", &RenderOptions::default()),
        "<p><code>w</code><strong><abbr title=\"t\">HTML</abbr></strong></p>"
    );
}

// tests/ruled_5670_abbreviation_edges.rs :: abbreviation_boundary_crosses_eligible_inline_nodes [line 18]
#[test]
fn compat01_html_512a2bfe9bc6() {
    assert_eq!(
        render("[w`x`](u)HTML\n\n*[HTML]: t\n", &RenderOptions::default()),
        "<p><a href=\"u\">w<code>x</code></a><abbr title=\"t\">HTML</abbr></p>"
    );
}

// tests/ruled_5670_abbreviation_edges.rs :: abbreviation_boundary_crosses_eligible_inline_nodes [line 22]
#[test]
fn compat01_html_c321ea62a066() {
    assert_eq!(
        render("w{#c#}{*HTML*}\n\n*[HTML]: t\n", &RenderOptions::default()),
        "<p>w<span class=\"critic-comment\">c</span><strong><abbr title=\"t\">HTML</abbr></strong></p>"
    );
}

// tests/lint_cross_engine_parity.rs :: a_heading_in_an_unused_footnote_is_no_cross_reference_target [line 81]
#[test]
fn compat01_html_adfd1c8ca9c0() {
    assert_eq!(
        render("[^n]: # H\n\n</#H>\n", &RenderOptions::default()),
        "<p>&lt;/#H&gt;</p>"
    );
}

// tests/unused_definition_survives.rs :: html_still_drops_an_unused_definition [line 73]
#[test]
fn compat01_html_cbad7c2950bd() {
    assert_eq!(render("*[AB]: expansion\n", &RenderOptions::default()), "");
}

// tests/unterminated_comment_fence_opens_no_span.rs :: a_line_comment_leaves_the_item_open_where_a_degraded_fence_ends_it [line 48]
#[test]
fn compat01_html_7c2280ffde9f() {
    assert_eq!(
        render("- a\n  %% x\n b", &RenderOptions::default()),
        "<ul>\n  <li>a\nb</li>\n</ul>"
    );
}

// tests/unterminated_comment_fence_opens_no_span.rs :: a_fence_below_the_item_s_column_ends_nothing [line 58]
#[test]
fn compat01_html_0e67971a0ac7() {
    assert_eq!(
        render("- a\n %%% x\n b", &RenderOptions::default()),
        "<ul>\n  <li>a</li>\n</ul>"
    );
}

// tests/no_nested_links.rs :: core_angle_autolink_in_label_becomes_text [line 18]
#[test]
fn compat01_html_692cb6810db6() {
    assert_eq!(
        render("[pre <http://h> post](/u)", &RenderOptions::default()),
        "<p><a href=\"/u\">pre http://h post</a></p>"
    );
}

// tests/no_nested_links.rs :: mailto_autolink_in_label_strips_scheme [line 27]
#[test]
fn compat01_html_9183e7279e21() {
    assert_eq!(
        render("[mail <a@b.com> here](/u)", &RenderOptions::default()),
        "<p><a href=\"/u\">mail a@b.com here</a></p>"
    );
}

// tests/no_nested_links.rs :: literal_brackets_in_label_unchanged [line 36]
#[test]
fn compat01_html_60826c3944cc() {
    assert_eq!(
        render("[a [b] c](/u)", &RenderOptions::default()),
        "<p><a href=\"/u\">a [b] c</a></p>"
    );
}

// tests/no_nested_links.rs :: unresolved_reference_link_in_label_keeps_literal_source [line 69]
#[test]
fn compat01_html_374cc699dd7e() {
    assert_eq!(
        render("[[x][missing]](/z)", &RenderOptions::default()),
        "<p><a href=\"/z\">[x][missing]</a></p>"
    );
}

// tests/no_nested_links.rs :: resolved_reference_link_in_label_unwraps_to_display_text [line 92]
#[test]
fn compat01_html_842b4404416f() {
    assert_eq!(
        render("[good]: /g\n\n[[x][good]](/z)", &RenderOptions::default()),
        "<p><a href=\"/z\">x</a></p>"
    );
}

// tests/no_nested_links.rs :: crossref_in_label_becomes_text_no_nested_anchor [line 106]
#[test]
fn compat01_html_c23a8a76417e() {
    assert_eq!(
        render("# H\n\n[see </#H>](/outer)", &RenderOptions::default()),
        "<section id=\"H\">\n  <h1>H</h1>\n  <p><a href=\"/outer\">see H</a></p>\n</section>"
    );
}

// tests/no_nested_links.rs :: nested_link_in_admonition_title_flattens [line 123]
#[test]
fn compat01_html_52aba7bc21a7() {
    assert_eq!(
        render(
            "::: note \"[[x](y)](z)\"\nbody\n:::",
            &RenderOptions::default()
        ),
        "<aside class=\"admonition note\" aria-labelledby=\"adm-1\">\n  <p class=\"admonition-title\" id=\"adm-1\"><a href=\"z\">x</a></p>\n  <p>body</p>\n</aside>"
    );
}

// tests/multiline_image_caption.rs :: malformed_image_opener_keeps_a_caption_line_as_text [line 22]
#[test]
fn compat01_html_ef4172ac9a49() {
    assert_eq!(
        render(" ![a\nb\n^ #\n", &RenderOptions::default()),
        "<p>![a\nb\n^ #</p>"
    );
}

// tests/security_attributes.rs :: Security 1. strips_event_handler_attributes
#[test]
fn compat01_html_187f9b146f83() {
    assert_eq!(
        render("[x]{onclick=\"alert(1)\"}", &RenderOptions::default()),
        "<p><span>x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 2. strips_event_handler_attributes
#[test]
fn compat01_html_9e1b8c15ca11() {
    assert_eq!(
        render(
            "[x]{onmouseover=\"x\" class=\"c\"}",
            &RenderOptions::default()
        ),
        "<p><span class=\"c\">x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 3. strips_srcdoc_and_formaction
#[test]
fn compat01_html_05129b2da7d1() {
    assert_eq!(
        render(
            "[x]{srcdoc=\"<script>\" formaction=\"y\" title=\"ok\"}",
            &RenderOptions::default()
        ),
        "<p><span title=\"ok\">x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 4. blanks_dangerous_scheme_values
#[test]
fn compat01_html_8a7217439360() {
    assert_eq!(
        render(
            "[x]{background=\"javascript:alert(1)\"}",
            &RenderOptions::default()
        ),
        "<p><span background=\"\">x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 5. defeats_scheme_obfuscation
#[test]
fn compat01_html_f2bc984f6760() {
    assert_eq!(
        render(
            "[x]{background=\"java\tscript:alert(1)\"}",
            &RenderOptions::default()
        ),
        "<p><span background=\"\">x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 12. blanks_css_expression_but_keeps_plain_style
#[test]
fn compat01_html_7dc38d4522be() {
    assert_eq!(
        render(
            "[x]{style=\"x:expression(alert(1))\"}",
            &RenderOptions::default()
        ),
        "<p><span style=\"\">x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 13. blanks_css_expression_but_keeps_plain_style
#[test]
fn compat01_html_aaf0593187cd() {
    assert_eq!(
        render("[x]{style=\"color:red\"}", &RenderOptions::default()),
        "<p><span style=\"color:red\">x</span></p>"
    );
}

// tests/security_attributes.rs :: Security 27. css_style_hardening_decodes_css_escapes
#[test]
fn compat01_html_ded39bb481e3() {
    assert_eq!(
        render(
            "[x]{style=\"background:u\\72l(http://e/p)\"}",
            &RenderOptions::default()
        ),
        "<p><span style=\"\">x</span></p>"
    );
}

// tests/marker_line_lead_looseness.rs :: a_blank_ends_the_sub_lists_lazy_continuation [line 67]
#[test]
fn compat01_html_5c26f4ac41c7() {
    assert_eq!(
        render("- - a\n\nBody.\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>a</li>\n    </ul>\n  </li>\n</ul>\n<p>Body.</p>"
    );
}

// tests/marker_line_lead_looseness.rs :: flush_left_text_still_folds_without_a_blank [line 78]
#[test]
fn compat01_html_d06b16044d27() {
    assert_eq!(
        render("- - a\nlazy\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>a\nlazy</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/published_ast_node_kinds.rs :: keeping_the_definition_does_not_change_the_html [line 56]
#[test]
fn compat01_html_a93b8bcdef05() {
    assert_eq!(
        render(
            "*[HTML]: Hyper Text\n\nThe HTML spec.\n",
            &RenderOptions::default()
        ),
        "<p>The <abbr title=\"Hyper Text\">HTML</abbr> spec.</p>"
    );
}

// tests/marker_line_definition_term.rs :: a_definition_term_on_the_marker_line_opens_a_list [line 23]
#[test]
fn compat01_html_e32b9b462d49() {
    assert_eq!(
        render("* :: t\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <dl>\n      <dt>t</dt>\n    </dl>\n  </li>\n</ul>"
    );
}

// tests/marker_line_definition_term.rs :: its_definition_attaches_at_the_content_column [line 30]
#[test]
fn compat01_html_0ded99cb81a0() {
    assert_eq!(
        render("* :: t\n  :  d\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <dl>\n      <dt>t</dt>\n      <dd>d</dd>\n    </dl>\n  </li>\n</ul>"
    );
}

// tests/marker_line_definition_term.rs :: an_ordered_marker_behaves_the_same [line 39]
#[test]
fn compat01_html_27b632894478() {
    assert_eq!(
        render("1. :: t\n", &RenderOptions::default()),
        "<ol>\n  <li>\n    <dl>\n      <dt>t</dt>\n    </dl>\n  </li>\n</ol>"
    );
}

// tests/marker_line_definition_term.rs :: a_colon_fence_on_the_marker_line_is_unchanged [line 48]
#[test]
fn compat01_html_daec004f593b() {
    assert_eq!(
        render("* ::: note\n  body\n  :::\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <aside class=\"admonition note\" aria-label=\"Note\">\n      <p>body</p>\n    </aside>\n  </li>\n</ul>"
    );
}

// tests/marker_line_definition_term.rs :: a_content_less_term_marker_stays_literal [line 58]
#[test]
fn compat01_html_9b54acf21c30() {
    assert_eq!(
        render("* :: \n", &RenderOptions::default()),
        "<ul>\n  <li>::</li>\n</ul>"
    );
}

// tests/marker_ladder_continuation_owner.rs :: a_heading_at_an_intermediate_content_column_stays_with_that_item [line 38]
#[test]
fn compat01_html_5d4b17fc5f32() {
    assert_eq!(
        render("- - - - :: t\n      # h\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <ul>\n          <li>\n            <ul>\n              <li>\n                <dl>\n                  <dt>t</dt>\n                </dl>\n              </li>\n            </ul>\n            <h1 id=\"h\">h</h1>\n          </li>\n        </ul>\n      </li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/strict_column0_attr_caption.rs :: indented_attr_line_before_heading_stays_literal [line 15]
#[test]
fn compat01_html_8d8e28f043d4() {
    assert_eq!(
        render(" {.large #intro}\n # Title\n", &RenderOptions::default()),
        "<section id=\"intro\">\n  <h1 class=\"large\">Title</h1>\n</section>"
    );
}

// tests/strict_column0_attr_caption.rs :: indented_attr_line_before_paragraph_stays_literal [line 23]
#[test]
fn compat01_html_1f7c155c7f8f() {
    assert_eq!(
        render(" {.note}\n This paragraph.\n", &RenderOptions::default()),
        "<p class=\"note\">This paragraph.</p>"
    );
}

// tests/strict_column0_attr_caption.rs :: indented_attr_line_before_list_stays_literal [line 31]
#[test]
fn compat01_html_e718a09f4252() {
    assert_eq!(
        render(" {.todo}\n - one\n - two\n", &RenderOptions::default()),
        "<ul class=\"todo\">\n  <li>one</li>\n  <li>two</li>\n</ul>"
    );
}

// tests/strict_column0_attr_caption.rs :: indented_image_with_caption_stays_literal [line 47]
#[test]
fn compat01_html_9de6e8d50d57() {
    assert_eq!(
        render(
            " ![Apollo](a.jpg)\n ^ Figure 1: moon\n",
            &RenderOptions::default()
        ),
        "<figure>\n  <img src=\"a.jpg\" alt=\"Apollo\">\n  <figcaption>Figure 1: moon</figcaption>\n</figure>"
    );
}

// tests/strict_column0_attr_caption.rs :: indented_attr_then_image_with_caption_stays_literal [line 55]
#[test]
fn compat01_html_a532c6a5cf4d() {
    assert_eq!(
        render(
            " {.gallery}\n ![Apollo](a.jpg)\n ^ Figure 1: moon\n",
            &RenderOptions::default()
        ),
        "<figure class=\"gallery\">\n  <img src=\"a.jpg\" alt=\"Apollo\">\n  <figcaption>Figure 1: moon</figcaption>\n</figure>"
    );
}

// tests/strict_column0_attr_caption.rs :: flush_attr_line_before_heading_still_applies [line 65]
#[test]
fn compat01_html_1392781d32fd() {
    assert_eq!(
        render("{.large #intro}\n# Title\n", &RenderOptions::default()),
        "<section id=\"intro\">\n  <h1 class=\"large\">Title</h1>\n</section>"
    );
}

// tests/strict_column0_attr_caption.rs :: flush_image_with_caption_still_forms_figure [line 73]
#[test]
fn compat01_html_6036f360dfaf() {
    assert_eq!(
        render(
            "![Apollo](a.jpg)\n^ Figure 1: moon\n",
            &RenderOptions::default()
        ),
        "<figure>\n  <img src=\"a.jpg\" alt=\"Apollo\">\n  <figcaption>Figure 1: moon</figcaption>\n</figure>"
    );
}

// tests/strict_column0_attr_caption.rs :: flush_reference_image_with_caption_still_forms_figure [line 83]
#[test]
fn compat01_html_83d148b5cfaf() {
    assert_eq!(
        render(
            "![Apollo][a]\n^ Figure 1: moon\n\n[a]: a.jpg\n",
            &RenderOptions::default()
        ),
        "<figure>\n  <img src=\"a.jpg\" alt=\"Apollo\">\n  <figcaption>Figure 1: moon</figcaption>\n</figure>"
    );
}

// tests/marker_line_heading.rs :: heading_with_content_opens_on_marker_line [line 11]
#[test]
fn compat01_html_13b58e5b2f61() {
    assert_eq!(
        render("- # H\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n</ul>"
    );
}

// tests/marker_line_heading.rs :: deeper_heading_level_opens_on_marker_line [line 19]
#[test]
fn compat01_html_bf2e39d78764() {
    assert_eq!(
        render("- ###### x\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h6 id=\"x\">x</h6>\n  </li>\n</ul>"
    );
}

// tests/marker_line_heading.rs :: ordered_marker_line_heading_opens [line 27]
#[test]
fn compat01_html_65ed66b7ab30() {
    assert_eq!(
        render("1. # H\n", &RenderOptions::default()),
        "<ol>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n</ol>"
    );
}

// tests/marker_line_heading.rs :: nested_item_marker_line_heading_opens [line 35]
#[test]
fn compat01_html_2484a314ed38() {
    assert_eq!(
        render("- a\n  - # Nested\n", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>\n        <h1 id=\"Nested\">Nested</h1>\n      </li>\n    </ul>\n  </li>\n</ul>"
    );
}
