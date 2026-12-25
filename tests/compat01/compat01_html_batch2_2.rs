//! Complete 0.1.14 HTML outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole rendered result.

use carve::{RenderOptions, render};

// tests/outer_item_loose_after_nested_first_block.rs :: a_paragraph_after_nested_text_loosens_the_outer_item [line 14]
#[test]
fn compat01_html_581d9cc95191() {
    assert_eq!(
        render("- - x\n\n  y", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>x</li>\n    </ul>\n    <p>y</p>\n  </li>\n</ul>"
    );
}

// tests/writer_catches_up.rs :: the_expanded_backslash_is_not_doubled [line 26]
#[test]
fn compat01_html_0e0ad1bf8dd2() {
    assert_eq!(
        render("10\\ kg\n", &RenderOptions::default()),
        "<p>10&nbsp;kg</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: an_inline_link_title_takes_exactly_one_space [line 45]
#[test]
fn compat01_html_1874141c4191() {
    assert_eq!(
        render("[t](/u  \"T\")\n", &RenderOptions::default()),
        "<p>[t](/u  “T”)</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_an_inline_link_title_with_one_space [line 53]
#[test]
fn compat01_html_b9aec86766d5() {
    assert_eq!(
        render("[t](/u \"T\")\n", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\">t</a></p>"
    );
}

// tests/padding_slots_take_one_space.rs :: an_image_title_takes_exactly_one_space [line 61]
#[test]
fn compat01_html_78a7d9ba7a1c() {
    assert_eq!(
        render("![a](/p.png  \"T\")\n", &RenderOptions::default()),
        "<p>![a](/p.png  “T”)</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_an_image_title_with_one_space [line 69]
#[test]
fn compat01_html_c108c2bd6154() {
    assert_eq!(
        render("![a](/p.png \"T\")\n", &RenderOptions::default()),
        "<img src=\"/p.png\" alt=\"a\" title=\"T\">"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_frontmatter_opener_with_one_space [line 115]
#[test]
fn compat01_html_321f1e9e0cea() {
    assert_eq!(
        render(
            "--- yaml\ntitle: T\n---\n\nbody\n",
            &RenderOptions::default()
        ),
        "<p>body</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: a_reference_definition_title_takes_exactly_one_space [line 129]
#[test]
fn compat01_html_b714810c4a7b() {
    assert_eq!(
        render("[a]: /u  \"T\"\n\n[a][]\n", &RenderOptions::default()),
        "<p>[a]: /u  “T”</p>\n<p>[a][]</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: a_reference_definition_attribute_block_takes_exactly_one_space [line 135]
#[test]
fn compat01_html_11df8318d6f2() {
    assert_eq!(
        render("[a]: /u  {.c}\n\n[a][]\n", &RenderOptions::default()),
        "<p>[a]: /u  {.c}</p>\n<p>[a][]</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_reference_definition_with_one_space_at_both_slots [line 142]
#[test]
fn compat01_html_031ce21844db() {
    assert_eq!(
        render("[a]: /u \"T\"\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\">a</a></p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_reference_definition_with_one_space_at_both_slots [line 146]
#[test]
fn compat01_html_18527e1095c7() {
    assert_eq!(
        render("[a]: /u {.c}\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" class=\"c\">a</a></p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_run_with_nothing_after_it_is_the_line_ending_not_this_slot [line 160]
#[test]
fn compat01_html_7c5c7655360d() {
    assert_eq!(
        render("[t](/u  )\n", &RenderOptions::default()),
        "<p>[t](/u  )</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_run_with_nothing_after_it_is_the_line_ending_not_this_slot [line 166]
#[test]
fn compat01_html_b57c30b0d893() {
    assert_eq!(
        render("---  \ntitle: T\n---\n\nbody\n", &RenderOptions::default()),
        "<p>body</p>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_marker_separator_is_still_a_run [line 192]
#[test]
fn compat01_html_c6f1eb4afa50() {
    assert_eq!(
        render("x[^f]\n\n[^f]:   note\n", &RenderOptions::default()),
        "<p>x<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_marker_separator_is_still_a_run [line 195]
#[test]
fn compat01_html_c89592acca13() {
    assert_eq!(
        render(":::   note\nbody\n:::\n", &RenderOptions::default()),
        "<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>body</p>\n</aside>"
    );
}

// tests/padding_slots_take_one_space.rs :: control_a_marker_separator_is_still_a_run [line 196]
#[test]
fn compat01_html_358d5ac1ce67() {
    assert_eq!(
        render("::: note\nbody\n:::\n", &RenderOptions::default()),
        "<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>body</p>\n</aside>"
    );
}

// tests/quote_note_first_block.rs :: an_open_inner_quote_keeps_plus_as_text [line 16]
#[test]
fn compat01_html_770b79a537f0() {
    assert_eq!(
        render("> > a\nlazy\n> > +\nz", &RenderOptions::default()),
        "<blockquote>\n  <blockquote><p>a\nlazy\n+\nz</p></blockquote>\n</blockquote>"
    );
}

// tests/line_block_medial_gaps.rs :: preserves_an_inner_run_of_two_or_more_spaces [line 20]
#[test]
fn compat01_html_3c6885b59294() {
    assert_eq!(
        render(
            "::: |\nTwo roads    diverged\n:::\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>Two roads&nbsp;&nbsp;&nbsp;&nbsp;diverged</p>\n</div>"
    );
}

// tests/line_block_medial_gaps.rs :: leaves_a_single_inner_space_collapsible [line 29]
#[test]
fn compat01_html_9553a108be6a() {
    assert_eq!(
        render(
            "::: |\nTwo roads diverged\n:::\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>Two roads diverged</p>\n</div>"
    );
}

// tests/line_block_medial_gaps.rs :: keeps_the_indent_and_the_gap_on_the_same_line [line 42]
#[test]
fn compat01_html_d8d6dd07b20d() {
    assert_eq!(
        render(
            "::: |\n  indented    gapped\n:::\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>&nbsp;&nbsp;indented&nbsp;&nbsp;&nbsp;&nbsp;gapped</p>\n</div>"
    );
}

// tests/line_block_medial_gaps.rs :: expands_a_medial_tab_to_its_column_stop [line 53]
#[test]
fn compat01_html_cbfd8c84affd() {
    assert_eq!(
        render("::: |\nab\tcd\n:::\n", &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>ab&nbsp;&nbsp;cd</p>\n</div>"
    );
}

// tests/line_block_medial_gaps.rs :: parses_inline_content_on_both_sides_of_a_gap [line 59]
#[test]
fn compat01_html_2946f2a61c3f() {
    assert_eq!(
        render("::: |\n*bold*    /em/\n:::\n", &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p><strong>bold</strong>&nbsp;&nbsp;&nbsp;&nbsp;<em>em</em></p>\n</div>"
    );
}

// tests/trailing_backslash_and_heading_cont.rs :: trailing_backslash_at_eof_is_hard_break [line 8]
#[test]
fn compat01_html_f45096bc3a3a() {
    assert_eq!(
        render("para\\\n", &RenderOptions::default()),
        "<p>para<br>\n</p>"
    );
}

// tests/trailing_backslash_and_heading_cont.rs :: normal_hard_break_unchanged [line 13]
#[test]
fn compat01_html_5522d81f0e2d() {
    assert_eq!(
        render("a\\\nb\n", &RenderOptions::default()),
        "<p>a<br>\nb</p>"
    );
}

// tests/trailing_backslash_and_heading_cont.rs :: trailing_escaped_punctuation_unchanged [line 18]
#[test]
fn compat01_html_ce22d61963fc() {
    assert_eq!(render("a\\*\n", &RenderOptions::default()), "<p>a*</p>");
}

// tests/quote_plus_blank_5383.rs :: a_blank_ends_the_list_attached_by_a_quote [line 10]
#[test]
fn compat01_html_daaff5f2b741() {
    assert_eq!(
        render("> - t\n\n  > r\n", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li>t</li>\n  </ul>\n</blockquote>\n<blockquote><p>r</p></blockquote>"
    );
}

// tests/quote_plus_blank_5383.rs :: a_blank_ends_the_description_attached_by_a_quote [line 20]
#[test]
fn compat01_html_58e42c4050ec() {
    assert_eq!(
        render("> :: t\n> : u\n\n  # r\n", &RenderOptions::default()),
        "<blockquote>\n  <dl>\n    <dt>t</dt>\n    <dd>u</dd>\n  </dl>\n</blockquote>\n<section id=\"r\">\n  <h1>r</h1>\n</section>"
    );
}

// tests/invisible_line_between_term_and_description.rs :: comment_between_term_and_description_keeps_the_quote_continuation [line 10]
#[test]
fn compat01_html_1a0eb21f634f() {
    assert_eq!(
        render(":: t\n%%\n:  > a\n   > b\n", &RenderOptions::default()),
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <blockquote><p>a\nb</p></blockquote>\n  </dd>\n</dl>"
    );
}

// tests/invisible_line_between_term_and_description.rs :: comment_between_term_and_description_keeps_the_quote_continuation [line 11]
#[test]
fn compat01_html_db312ccf42f0() {
    assert_eq!(
        render(":: t\n%% c\n:  > a\n   > b\n", &RenderOptions::default()),
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <blockquote><p>a\nb</p></blockquote>\n  </dd>\n</dl>"
    );
}

// tests/invisible_line_between_term_and_description.rs :: quoted_description_keeps_the_continuation_after_a_comment [line 29]
#[test]
fn compat01_html_aba32825fdad() {
    assert_eq!(
        render(
            "> :: t\n> %%\n> :  > a\n>    > b\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n  <dl>\n    <dt>t</dt>\n    <dd>\n      <blockquote><p>a\nb</p></blockquote>\n    </dd>\n  </dl>\n</blockquote>"
    );
}

// tests/s4_conformance.rs :: mention_tag_reject_doubled_dots [line 5]
#[test]
fn compat01_html_106227dc960a() {
    assert_eq!(
        render("@a..b\n", &RenderOptions::default()),
        "<p><span class=\"mention\"><strong>@a</strong></span>..b</p>"
    );
}

// tests/s4_conformance.rs :: mention_tag_reject_doubled_dots [line 6]
#[test]
fn compat01_html_fd1bf1883176() {
    assert_eq!(
        render("#a..b\n", &RenderOptions::default()),
        "<p><span class=\"tag\"><strong>#a</strong></span>..b</p>"
    );
}

// tests/s4_conformance.rs :: mention_tag_reject_doubled_dots [line 8]
#[test]
fn compat01_html_221e98c3ec5c() {
    assert_eq!(
        render("@john.doe\n", &RenderOptions::default()),
        "<p><span class=\"mention\"><strong>@john.doe</strong></span></p>"
    );
}

// tests/s4_conformance.rs :: frontmatter_handles_crlf_and_empty [line 14]
#[test]
fn compat01_html_cc34b096a924() {
    assert_eq!(
        render(
            "---\r\ntitle: x\r\n---\r\n\r\nBody\r\n",
            &RenderOptions::default()
        ),
        "<p>Body</p>"
    );
}

// tests/s4_conformance.rs :: frontmatter_handles_crlf_and_empty [line 19]
#[test]
fn compat01_html_ad5e680ad373() {
    assert_eq!(
        render("---\ntitle: x\n---\n\nBody\n", &RenderOptions::default()),
        "<p>Body</p>"
    );
}

// tests/s4_conformance.rs :: id_key_value_feeds_id_slot_last_wins [line 36]
#[test]
fn compat01_html_d34d272398b9() {
    assert_eq!(
        render("[x]{#i id=j}", &RenderOptions::default()),
        "<p><span id=\"j\">x</span></p>"
    );
}

// tests/s4_conformance.rs :: id_key_value_feeds_id_slot_last_wins [line 41]
#[test]
fn compat01_html_b447c1386a71() {
    assert_eq!(
        render("[x]{#old id=\"\"}", &RenderOptions::default()),
        "<p><span id=\"\">x</span></p>"
    );
}

// tests/s4_conformance.rs :: id_key_value_feeds_id_slot_last_wins [line 47]
#[test]
fn compat01_html_0a3c6abc1a18() {
    assert_eq!(
        render("[x]{id id=j}", &RenderOptions::default()),
        "<p><span id=\"j\">x</span></p>"
    );
}

// tests/s4_conformance.rs :: id_key_value_feeds_id_slot_last_wins [line 51]
#[test]
fn compat01_html_ac3430b4f262() {
    assert_eq!(
        render("[x]{id=j id}", &RenderOptions::default()),
        "<p><span id=\"\">x</span></p>"
    );
}

// tests/s4_conformance.rs :: adjacent_attribute_blocks_merge [line 60]
#[test]
fn compat01_html_d11d598dc1da() {
    assert_eq!(
        render("[x]{.a}{.b}", &RenderOptions::default()),
        "<p><span class=\"a b\">x</span></p>"
    );
}

// tests/s4_conformance.rs :: adjacent_attribute_blocks_merge [line 64]
#[test]
fn compat01_html_3993c718e9af() {
    assert_eq!(
        render("*x*{.a}{.b}", &RenderOptions::default()),
        "<p><strong class=\"a b\">x</strong></p>"
    );
}

// tests/s4_conformance.rs :: adjacent_attribute_blocks_merge [line 68]
#[test]
fn compat01_html_c25bce4a22b9() {
    assert_eq!(
        render("[x](u){.a}{.b}", &RenderOptions::default()),
        "<p><a href=\"u\" class=\"a b\">x</a></p>"
    );
}

// tests/s4_conformance.rs :: adjacent_attribute_blocks_merge [line 72]
#[test]
fn compat01_html_04b485aa5d03() {
    assert_eq!(
        render("`x`{.a}{.b}", &RenderOptions::default()),
        "<p><code class=\"a b\">x</code></p>"
    );
}

// tests/s4_conformance.rs :: adjacent_attribute_blocks_merge [line 86]
#[test]
fn compat01_html_884b8121f5e4() {
    assert_eq!(
        render("[t][r]{.a}{.b}\n\n[r]: /url", &RenderOptions::default()),
        "<p><a href=\"/url\" class=\"a b\">t</a></p>"
    );
}

// tests/s4_conformance.rs :: adjacent_attribute_blocks_merge [line 90]
#[test]
fn compat01_html_b71d4e64a5a2() {
    assert_eq!(
        render("[^a]{.a}{.b}\n\n[^a]: note", &RenderOptions::default()),
        "<p><a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\" class=\"a b\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/s4_conformance.rs :: blessed_empty_blocks_join_span_attribute_runs_in_every_position [line 99]
#[test]
fn compat01_html_9cf1dcdeb8a3() {
    assert_eq!(
        render("*x*{}{.b}", &RenderOptions::default()),
        "<p><strong>x</strong>{}{.b}</p>"
    );
}

// tests/s4_conformance.rs :: link_and_image_destination_attrs_win_over_attribute_block_collisions [line 107]
#[test]
fn compat01_html_e61406349c21() {
    assert_eq!(
        render(
            "[safe](https://example.com){href=\"javascript:steal\"}",
            &RenderOptions::default()
        ),
        "<p><a href=\"https://example.com\">safe</a></p>"
    );
}

// tests/s4_conformance.rs :: link_and_image_destination_attrs_win_over_attribute_block_collisions [line 111]
#[test]
fn compat01_html_6688c9b7acee() {
    assert_eq!(
        render(
            "![safe](https://example.com/i.png){src=\"javascript:steal\"}",
            &RenderOptions::default()
        ),
        "<img src=\"https://example.com/i.png\" alt=\"safe\">"
    );
}

// tests/s4_conformance.rs :: link_and_image_destination_attrs_win_over_attribute_block_collisions [line 115]
#[test]
fn compat01_html_1c5c8f0a4cd7() {
    assert_eq!(
        render(
            "[safe](https://example.com){href=\"javascript:steal\" .ok data-x=1}",
            &RenderOptions::default()
        ),
        "<p><a href=\"https://example.com\" class=\"ok\" data-x=\"1\">safe</a></p>"
    );
}

// tests/s4_conformance.rs :: inline_attribute_block_is_single_line [line 123]
#[test]
fn compat01_html_f1f2d0f9ca9d() {
    assert_eq!(
        render("[x]{.a\n.b}", &RenderOptions::default()),
        "<p>[x]{.a\n.b}</p>"
    );
}

// tests/s4_conformance.rs :: inline_attribute_block_is_single_line [line 126]
#[test]
fn compat01_html_a948d97fffa6() {
    assert_eq!(
        render("[x]{\n}", &RenderOptions::default()),
        "<p>[x]{\n}</p>"
    );
}

// tests/s4_conformance.rs :: inline_attribute_block_is_single_line [line 127]
#[test]
fn compat01_html_6b0df0a6b4b5() {
    assert_eq!(
        render("[x]{ }", &RenderOptions::default()),
        "<p><span>x</span></p>"
    );
}

// tests/s4_conformance.rs :: inline_attribute_block_is_single_line [line 128]
#[test]
fn compat01_html_a3422425257b() {
    assert_eq!(
        render("[x]{}", &RenderOptions::default()),
        "<p><span>x</span></p>"
    );
}

// tests/s4_conformance.rs :: colon_fence_opener_spacing_and_eof_close [line 139]
#[test]
fn compat01_html_4306fc1a559f() {
    assert_eq!(
        render("::: note\nbody no closer", &RenderOptions::default()),
        "<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>body no closer</p>\n</aside>"
    );
}

// tests/s4_conformance.rs :: colon_fence_opener_spacing_and_eof_close [line 141]
#[test]
fn compat01_html_e9623db88ba7() {
    assert_eq!(
        render("::: note\nbody\n:::", &RenderOptions::default()),
        "<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>body</p>\n</aside>"
    );
}

// tests/s4_conformance.rs :: strips_leading_bom [line 154]
#[test]
fn compat01_html_d910eeb6c5a9() {
    assert_eq!(
        render("\u{feff}# T", &RenderOptions::default()),
        "<section id=\"T\">\n  <h1>T</h1>\n</section>"
    );
}

// tests/s4_conformance.rs :: strips_leading_bom [line 155]
#[test]
fn compat01_html_983db7a6fe9f() {
    assert_eq!(
        render("> \u{feff}# T", &RenderOptions::default()),
        "<blockquote><p>\u{feff}# T</p></blockquote>"
    );
}

// tests/s4_conformance.rs :: quote_continuation_marker_attaches_following_block [line 171]
#[test]
fn compat01_html_d579d16f3fec() {
    assert_eq!(
        render("> quoted\n+\n- item", &RenderOptions::default()),
        "<blockquote>\n  <p>quoted</p>\n  <ul>\n    <li>item</li>\n  </ul>\n</blockquote>"
    );
}

// tests/s4_conformance.rs :: consecutive_plus_continuations_attach_separate_blocks [line 197]
#[test]
fn compat01_html_dbfde16c89fa() {
    assert_eq!(
        render("- a\n+\n:::\n+\n:::", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <div>\n      <p>+</p>\n    </div>\n  </li>\n</ul>"
    );
}

// tests/s4_conformance.rs :: smart_quotes_track_state_across_emphasis [line 231]
#[test]
fn compat01_html_3c88b607c47e() {
    assert_eq!(
        render("He said \"it's /great/\" today", &RenderOptions::default()),
        "<p>He said “it’s <em>great</em>” today</p>"
    );
}

// tests/s4_conformance.rs :: glued_table_cell_attributes [line 301]
#[test]
fn compat01_html_84f617a16aa8() {
    assert_eq!(
        render(
            "| a | b |\n| c | d |\n|{rowspan=9} e | f |\n| ^ | h |",
            &RenderOptions::default()
        ),
        "<table>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n    <tr><td>c</td><td>d</td></tr>\n    <tr><td rowspan=\"2\">e</td><td>f</td></tr>\n    <tr><td>h</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/s4_conformance.rs :: footnote_body_reference_links_are_resolved [line 307]
#[test]
fn compat01_html_ccb0ffe59355() {
    assert_eq!(
        render(
            "Body[^n]\n\n[^n]: [x][r]\n\n[r]: /u",
            &RenderOptions::default()
        ),
        "<p>Body<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p><a href=\"/u\">x</a><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/s4_conformance.rs :: footnote_body_crossrefs_are_resolved [line 316]
#[test]
fn compat01_html_c2f7ebd23f88() {
    assert_eq!(
        render(
            "# H\n\nBody[^n]\n\n[^n]: see </#H>",
            &RenderOptions::default()
        ),
        "<section id=\"H\">\n  <h1>H</h1>\n  <p>Body<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n</section>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>see <a href=\"#H\">H</a><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/s4_conformance.rs :: explicit_empty_link_and_image_titles_are_preserved [line 326]
#[test]
fn compat01_html_f54b3b4869cf() {
    assert_eq!(
        render("[x](u \"\")", &RenderOptions::default()),
        "<p><a href=\"u\" title=\"\">x</a></p>"
    );
}

// tests/s4_conformance.rs :: explicit_empty_link_and_image_titles_are_preserved [line 330]
#[test]
fn compat01_html_5cb404ffe311() {
    assert_eq!(
        render("![x](u \"\")", &RenderOptions::default()),
        "<img src=\"u\" alt=\"x\" title=\"\">"
    );
}

// tests/post_blank_content_column.rs :: cc_final_para_above_content_strips_residual_indent [line 78]
#[test]
fn compat01_html_e87d7c59dba6() {
    assert_eq!(
        render("- one\n   text\n", &RenderOptions::default()),
        "<ul>\n  <li>one\ntext</li>\n</ul>"
    );
}

// tests/post_blank_content_column.rs :: cc_colon_fence_nests_at_content_column [line 189]
#[test]
fn compat01_html_3f978a202b2c() {
    assert_eq!(
        render(
            "- one\n  ::: note\n  body\n  :::\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>one\n    <aside class=\"admonition note\" aria-label=\"Note\">\n      <p>body</p>\n    </aside>\n  </li>\n</ul>"
    );
}

// tests/post_blank_content_column.rs :: cc_colon_fence_interrupts_at_column_zero [line 197]
#[test]
fn compat01_html_d712503eb92c() {
    assert_eq!(
        render("- one\n::: note\nbody\n:::\n", &RenderOptions::default()),
        "<ul>\n  <li>one</li>\n</ul>\n<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>body</p>\n</aside>"
    );
}

// tests/note_body_keeps_relative_indent.rs :: a_nested_list_in_a_note_body_stays_nested [line 23]
#[test]
fn compat01_html_43a51f7e5f70() {
    assert_eq!(
        render(
            "[^a]: note\n\n  - one\n    - deep\n\nsee[^a]",
            &RenderOptions::default()
        ),
        "<p>see<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note</p>\n      <ul>\n        <li>one\n          <ul>\n            <li>deep</li>\n          </ul>\n        </li>\n      </ul>\n      <p><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/note_body_keeps_relative_indent.rs :: the_flattened_form_is_gone [line 33]
#[test]
fn compat01_html_40d66052ac6a() {
    assert_eq!(
        render(
            "[^a]: note\n\n  - one\n    - deep\n\nsee[^a]",
            &RenderOptions::default()
        ),
        "<p>see<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note</p>\n      <ul>\n        <li>one\n          <ul>\n            <li>deep</li>\n          </ul>\n        </li>\n      </ul>\n      <p><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/note_body_keeps_relative_indent.rs :: a_continuation_line_still_folds_into_its_item [line 54]
#[test]
fn compat01_html_1e33ff06338d() {
    assert_eq!(
        render(
            "[^a]: note\n\n  - one\n    more\n\nsee[^a]",
            &RenderOptions::default()
        ),
        "<p>see<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note</p>\n      <ul>\n        <li>one\nmore</li>\n      </ul>\n      <p><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/note_body_keeps_relative_indent.rs :: a_flush_left_body_is_unchanged [line 75]
#[test]
fn compat01_html_bd2c11398317() {
    assert_eq!(
        render("[^a]: note\n  more\n\nsee[^a]", &RenderOptions::default()),
        "<p>see<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note\nmore<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: a_reference_definition_inside_a_line_block_is_text [line 22]
#[test]
fn compat01_html_899574d05837() {
    assert_eq!(
        render(
            "::: |\n[d]: http://x.de\n:::\n\nsee [d][]\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>[d]: http://x.de</p>\n</div>\n<p>see [d][]</p>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: a_footnote_definition_inside_a_line_block_is_text [line 38]
#[test]
fn compat01_html_868649daf260() {
    assert_eq!(
        render("::: |\n[^f]: a note\n:::\n", &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>[^f]: a note</p>\n</div>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: the_line_block_still_ends_and_later_definitions_still_work [line 54]
#[test]
fn compat01_html_4ee4bf278654() {
    assert_eq!(
        render(
            "::: |\n[d]: http://in.de\n:::\n\n[e]: http://out.de\n\nsee [e][]\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>[d]: http://in.de</p>\n</div>\n<p>see <a href=\"http://out.de\">e</a></p>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: an_indented_opener_does_not_start_a_line_block_in_the_prepass [line 74]
#[test]
fn compat01_html_61c760f2f6c8() {
    assert_eq!(
        render(
            "  ::: |\n[e]: http://e.de\n\nsee [e][]\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>[e]: http://e.de</p>\n  <p>see [e][]</p>\n</div>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: a_line_block_in_a_list_item_does_not_strand_the_prepass [line 91]
#[test]
fn compat01_html_1a5243118915() {
    assert_eq!(
        render(
            "- ::: |\n  a\n  :::\n\n[e]: http://e.de\n\nsee [e][]\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <div class=\"line-block\">\n      <p>a</p>\n    </div>\n  </li>\n</ul>\n<p>see <a href=\"http://e.de\">e</a></p>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: a_container_shaped_line_inside_the_verse_is_not_the_closer [line 107]
#[test]
fn compat01_html_18446b1457ad() {
    assert_eq!(
        render(
            "::: |\n- :::\n[d]: http://d.de\n:::\n\nsee [d][]\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>- :::<br>\n[d]: http://d.de</p>\n</div>\n<p>see [d][]</p>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: verse_text_does_not_move_the_list_column_tracker [line 123]
#[test]
fn compat01_html_3d771e43a91f() {
    assert_eq!(
        render(
            "::: |\n- verse\n:::\n\n::: |\n[d]: http://d.de\n:::\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>- verse</p>\n</div>\n<div class=\"line-block\">\n  <p>[d]: http://d.de</p>\n</div>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: a_line_block_opener_inside_a_comment_fence_is_not_one [line 141]
#[test]
fn compat01_html_64b5d1440d37() {
    assert_eq!(
        render(
            "%%%\n::: |\n%%%\n\n[^a]: note\n\nsee [^a]\n",
            &RenderOptions::default()
        ),
        "<p>see <a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}
