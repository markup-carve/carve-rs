//! Complete 0.1.14 HTML outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole rendered result.

use carve::{RenderOptions, render};

// tests/parser_invisible_transitions.rs :: postblank_unclosed_comment_clears_outer_list_claim [line 6]
#[test]
fn compat01_html_0eab62e0b0a5() {
    assert_eq!(
        render("- - a\n\n  %%%\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>a</li>\n    </ul>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// tests/parser_invisible_transitions.rs :: reached_wrapped_attribute_closes_nested_claim_across_its_extent [line 23]
#[test]
fn compat01_html_ec1912d4a549() {
    assert_eq!(
        render("- - a\n   {c\n}\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>a\n{c\n}\nx</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/parser_invisible_transitions.rs :: below_column_wrapped_attribute_remains_nested_paragraph_text [line 32]
#[test]
fn compat01_html_c69ebaf07eb5() {
    assert_eq!(
        render("- - a\n {c\n}\nx\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>a\n{c\n}\nx</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/nesting_cap_flattening.rs :: a_blank_before_a_sibling_loosens_across_an_invisible_construct [line 110]
#[test]
fn compat01_html_9955efea3e2f() {
    assert_eq!(
        render("- a\n\n  %% just a note\n- b", &RenderOptions::default()),
        "<ul>\n  <li><p>a</p></li>\n  <li><p>b</p></li>\n</ul>"
    );
}

// tests/smart_quote_rules.rs :: invisible_comments_preserve_previous_character [line 216]
#[test]
fn compat01_html_2cfbea9fc1ed() {
    assert_eq!(
        render("[x]{.c}\"q\"", &RenderOptions::default()),
        "<p><span class=\"c\">x</span>”q”</p>"
    );
}

// tests/precut_parser_bugs.rs :: unattached_caret_continues_list_paragraph [line 3]
#[test]
fn compat01_html_7543d90e0a57() {
    assert_eq!(
        render("- a\n^ caption\n", &RenderOptions::default()),
        "<ul>\n  <li>a\n^ caption</li>\n</ul>"
    );
}

// tests/precut_parser_bugs.rs :: caret_at_definition_term_column_ends_term [line 11]
#[test]
fn compat01_html_1bc196560d2e() {
    assert_eq!(
        render(":: term\n^ caption\n", &RenderOptions::default()),
        "<dl>\n  <dt>term</dt>\n</dl>\n<p>^ caption</p>"
    );
}

// tests/precut_parser_bugs.rs :: caret_at_definition_term_column_ends_term [line 16]
#[test]
fn compat01_html_afe24be2749c() {
    assert_eq!(
        render(":: term\nplain\n", &RenderOptions::default()),
        "<dl>\n  <dt>term</dt>\n</dl>\n<p>plain</p>"
    );
}

// tests/precut_parser_bugs.rs :: indented_row_ends_table [line 25]
#[test]
fn compat01_html_e11d58988970() {
    assert_eq!(
        render("| a |\n   | b |\n", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n    <tr><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/precut_parser_bugs.rs :: indented_row_ends_table [line 29]
#[test]
fn compat01_html_2e338937377c() {
    assert_eq!(
        render("| a |\n| b |\n", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n    <tr><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/precut_parser_bugs.rs :: flush_left_line_leaves_nested_quoted_colon [line 35]
#[test]
fn compat01_html_dc0185763ef0() {
    assert_eq!(
        render("> - ::: box\ntail\n", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"box\">\n\n      </div>\n    </li>\n  </ul>\n</blockquote>\n<p>tail</p>"
    );
}

// tests/precut_parser_bugs.rs :: flush_left_line_leaves_nested_quoted_colon [line 38]
#[test]
fn compat01_html_22d927069a5c() {
    assert_eq!(
        render("> - ::: box\n>   tail\n", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li>\n      <div class=\"box\">\n        <p>tail</p>\n      </div>\n    </li>\n  </ul>\n</blockquote>"
    );
}

// tests/precut_parser_bugs.rs :: heading_after_marker_line_comment_opens_as_child [line 55]
#[test]
fn compat01_html_c3cd469433a9() {
    assert_eq!(
        render("- %%\n   # H\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n</ul>"
    );
}

// tests/precut_parser_bugs.rs :: heading_after_marker_line_comment_opens_as_child [line 60]
#[test]
fn compat01_html_d71bcf43e963() {
    assert_eq!(
        render("- %%\n  # H\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n</ul>"
    );
}

// tests/precut_parser_bugs.rs :: indented_plus_after_table_continues_it [line 66]
#[test]
fn compat01_html_2765ff25aa54() {
    assert_eq!(
        render("| a |\n  + |\n", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/precut_parser_bugs.rs :: indented_plus_after_table_continues_it [line 69]
#[test]
fn compat01_html_ff0d35959e15() {
    assert_eq!(
        render("| a |\n+ |\n", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/precut_parser_bugs.rs :: three_percent_comment_does_not_hide_nested_colon [line 89]
#[test]
fn compat01_html_2241c2f2eb8c() {
    assert_eq!(
        render("- tail\n  %%%\n   ::::\n", &RenderOptions::default()),
        "<ul>\n  <li>tail</li>\n</ul>"
    );
}

// tests/precut_parser_bugs.rs :: three_percent_comment_does_not_hide_nested_colon [line 92]
#[test]
fn compat01_html_b6602d9436b8() {
    assert_eq!(
        render("- tail\n  %%\n   ::::\n", &RenderOptions::default()),
        "<ul>\n  <li>tail\n    <div>\n\n    </div>\n  </li>\n</ul>"
    );
}

// tests/precut_parser_bugs.rs :: marker_line_comment_does_not_hide_indented_quote [line 109]
#[test]
fn compat01_html_5fbe2c8ef416() {
    assert_eq!(
        render("- %%%\n   > x\nl\n", &RenderOptions::default()),
        "<ul>\n  <li></li>\n</ul>\n<p>l</p>"
    );
}

// tests/precut_parser_bugs.rs :: marker_line_comment_does_not_hide_indented_quote [line 112]
#[test]
fn compat01_html_f57792688868() {
    assert_eq!(
        render("- %%%\n  > x\nl\n", &RenderOptions::default()),
        "<ul>\n  <li></li>\n</ul>\n<p>l</p>"
    );
}

// tests/precut_parser_bugs.rs :: flush_left_list_leaves_quoted_definition_term [line 118]
#[test]
fn compat01_html_86f8aeebd787() {
    assert_eq!(
        render("> :: c\n- t\n", &RenderOptions::default()),
        "<blockquote>\n  <dl>\n    <dt>c</dt>\n  </dl>\n</blockquote>\n<ul>\n  <li>t</li>\n</ul>"
    );
}

// tests/precut_parser_bugs.rs :: flush_left_list_leaves_quoted_definition_term [line 122]
#[test]
fn compat01_html_63dc3c558412() {
    assert_eq!(
        render("> :: c\n> - t\n", &RenderOptions::default()),
        "<blockquote>\n  <dl>\n    <dt>c</dt>\n  </dl>\n  <ul>\n    <li>t</li>\n  </ul>\n</blockquote>"
    );
}

// tests/ordered_list_dialect.rs :: delimiter_change_starts_a_new_list [line 22]
#[test]
fn compat01_html_f2371b2e878a() {
    assert_eq!(
        render("1. a\n2) b\n", &RenderOptions::default()),
        "<ol>\n  <li>a</li>\n</ol>\n<ol start=\"2\" data-delim=\")\">\n  <li>b</li>\n</ol>"
    );
}

// tests/ordered_list_dialect.rs :: dialect_change_starts_a_new_list [line 31]
#[test]
fn compat01_html_2df179152157() {
    assert_eq!(
        render("1. a\nb.  b\n", &RenderOptions::default()),
        "<ol>\n  <li>a</li>\n</ol>\n<ol type=\"a\" start=\"2\">\n  <li>b</li>\n</ol>"
    );
}

// tests/perf_regressions.rs :: flat_unclosed_link_destinations_preserve_output [line 990]
#[test]
fn compat01_html_a0c8cb14d5f7() {
    assert_eq!(
        render("[text](https://example.com)", &RenderOptions::default()),
        "<p><a href=\"https://example.com\">text</a></p>"
    );
}

// tests/perf_regressions.rs :: deeply_nested_balanced_links_preserve_output [line 1023]
#[test]
fn compat01_html_7d6303f626a9() {
    assert_eq!(
        render("[text](https://example.com)", &RenderOptions::default()),
        "<p><a href=\"https://example.com\">text</a></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1289]
#[test]
fn compat01_html_eb90c9b3793e() {
    assert_eq!(
        render("[word]{.hl}", &RenderOptions::default()),
        "<p><span class=\"hl\">word</span></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1292]
#[test]
fn compat01_html_604e231eb145() {
    assert_eq!(
        render("{+ins+}", &RenderOptions::default()),
        "<p><ins>ins</ins></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1293]
#[test]
fn compat01_html_35e9e86e54ef() {
    assert_eq!(
        render("{-del-}", &RenderOptions::default()),
        "<p><del>del</del></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1299]
#[test]
fn compat01_html_2aa937ad37e0() {
    assert_eq!(
        render("{#note#}", &RenderOptions::default()),
        "<p><span class=\"critic-comment\">note</span></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1302]
#[test]
fn compat01_html_49106d5e490f() {
    assert_eq!(
        render("{/it/}", &RenderOptions::default()),
        "<p><em>it</em></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1338]
#[test]
fn compat01_html_9df92cabf209() {
    assert_eq!(
        render("[x]{a=b{c}", &RenderOptions::default()),
        "<p><span a=\"b{c\">x</span></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1344]
#[test]
fn compat01_html_9b049463e92e() {
    assert_eq!(
        render("[x]{#i .c key=v}", &RenderOptions::default()),
        "<p><span id=\"i\" class=\"c\" key=\"v\">x</span></p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1353]
#[test]
fn compat01_html_d34c2d39da62() {
    assert_eq!(
        render("[x]{a b}", &RenderOptions::default()),
        "<p>[x]{a&nbsp;b}</p>"
    );
}

// tests/perf_regressions.rs :: bounded_attribute_and_critic_scans_preserve_output [line 1354]
#[test]
fn compat01_html_5753e9768ae9() {
    assert_eq!(
        render("[x]{a　b}", &RenderOptions::default()),
        "<p>[x]{a　b}</p>"
    );
}

// tests/perf_regressions.rs :: bounded_bracket_and_angle_scans_preserve_output [line 1385]
#[test]
fn compat01_html_5c5572fb5520() {
    assert_eq!(
        render(":name[body]", &RenderOptions::default()),
        "<p><span class=\"ext-name\">body</span></p>"
    );
}

// tests/perf_regressions.rs :: bounded_bracket_and_angle_scans_preserve_output [line 1389]
#[test]
fn compat01_html_2a52bcf4fcfb() {
    assert_eq!(
        render("<https://example.com>", &RenderOptions::default()),
        "<p><a href=\"https://example.com\">https://example.com</a></p>"
    );
}

// tests/perf_regressions.rs :: bounded_bracket_and_angle_scans_preserve_output [line 1393]
#[test]
fn compat01_html_5273b73815cc() {
    assert_eq!(
        render("x[^a]\n\n[^a]: the note", &RenderOptions::default()),
        "<p>x<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>the note<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/perf_regressions.rs :: bounded_bracket_and_angle_scans_preserve_output [line 1397]
#[test]
fn compat01_html_fefbb0e534dc() {
    assert_eq!(
        render("y^[note]", &RenderOptions::default()),
        "<p>y<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/label_scan_editorial_comment.rs :: a_label_closes_after_a_comment_containing_a_bracket [line 12]
#[test]
fn compat01_html_460f31f25854() {
    assert_eq!(
        render("[{#a]b#}](u)\n", &RenderOptions::default()),
        "<p><a href=\"u\"><span class=\"critic-comment\">a]b</span></a></p>"
    );
}

// tests/label_scan_editorial_comment.rs :: a_code_span_is_still_skipped [line 22]
#[test]
fn compat01_html_d65ea4dccd03() {
    assert_eq!(
        render("[`a]b`](u)\n", &RenderOptions::default()),
        "<p><a href=\"u\"><code>a]b</code></a></p>"
    );
}

// tests/label_scan_editorial_comment.rs :: an_unclosed_brace_hash_is_not_a_comment [line 28]
#[test]
fn compat01_html_d018416e29fc() {
    assert_eq!(
        render("[{#unclosed](u)\n", &RenderOptions::default()),
        "<p><a href=\"u\">{<span class=\"tag\"><strong>#unclosed</strong></span></a></p>"
    );
}

// tests/label_scan_editorial_comment.rs :: an_ordinary_bare_bracket_still_closes_the_label [line 33]
#[test]
fn compat01_html_53f5a710701a() {
    assert_eq!(
        render("[a]b](u)\n", &RenderOptions::default()),
        "<p>[a]b](u)</p>"
    );
}

// tests/label_scan_editorial_comment.rs :: a_comment_can_be_the_whole_label [line 38]
#[test]
fn compat01_html_b3dec1b77f9f() {
    assert_eq!(
        render("[{#note#}](u)\n", &RenderOptions::default()),
        "<p><a href=\"u\"><span class=\"critic-comment\">note</span></a></p>"
    );
}

// tests/label_scan_editorial_comment.rs :: nested_labels_with_comments_stay_balanced [line 45]
#[test]
fn compat01_html_bf5a3143bef7() {
    assert_eq!(
        render("[[{#a]b#}](u)](v)\n", &RenderOptions::default()),
        "<p><a href=\"v\"><span class=\"critic-comment\">a]b</span></a></p>"
    );
}

// tests/list_lazy_after_sublist.rs :: lazy_after_sublist_folds_into_deepest [line 8]
#[test]
fn compat01_html_c80d72e6ae04() {
    assert_eq!(
        render("- a\n  - b\nlazy", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>b\nlazy</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/list_lazy_after_sublist.rs :: indented_plus_below_the_inner_content_column_is_literal_text [line 25]
#[test]
fn compat01_html_4ac4c9125de1() {
    assert_eq!(
        render("- x\n  - L\n +\n", &RenderOptions::default()),
        "<ul>\n  <li>x\n    <ul>\n      <li>L\n+</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/list_lazy_after_sublist.rs :: sibling_marker_after_lazy_starts_new_item [line 33]
#[test]
fn compat01_html_d3d424775a86() {
    assert_eq!(
        render("- a\n  - b\nlazy\n- c", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>b\nlazy</li>\n    </ul>\n  </li>\n  <li>c</li>\n</ul>"
    );
}

// tests/list_lazy_after_sublist.rs :: indented_marker_after_lazy_resumes_same_sublist [line 45]
#[test]
fn compat01_html_0bd13e641d08() {
    assert_eq!(
        render(
            "1. outer\n   1. inner\nlazy\n   2. sibling",
            &RenderOptions::default()
        ),
        "<ol>\n  <li>outer\n    <ol>\n      <li>inner\nlazy</li>\n      <li>sibling</li>\n    </ol>\n  </li>\n</ol>"
    );
}

// tests/list_lazy_after_sublist.rs :: blank_line_after_sublist_ends_the_list [line 53]
#[test]
fn compat01_html_7f506783d355() {
    assert_eq!(
        render("- a\n  - b\n\ntext", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>\n<p>text</p>"
    );
}

// tests/list_lazy_after_sublist.rs :: a_marker_at_the_sublists_own_column_is_still_a_sibling [line 195]
#[test]
fn compat01_html_64e581d5308b() {
    assert_eq!(
        render("- - a\n  - b", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>a</li>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/indented_comment_fence_hides_its_body.rs :: an_indented_fence_under_a_paragraph_renders_nothing [line 17]
#[test]
fn compat01_html_2840a83d4b84() {
    assert_eq!(
        render("a\n  %%% x\n  b\n  %%%\n", &RenderOptions::default()),
        "<p>a</p>"
    );
}

// tests/indented_comment_fence_hides_its_body.rs :: an_indented_fence_at_the_start_of_a_document_renders_nothing [line 22]
#[test]
fn compat01_html_0e3f8df704a3() {
    assert_eq!(
        render("  %%% x\n  b\n  %%%\n", &RenderOptions::default()),
        ""
    );
}

// tests/indented_comment_fence_hides_its_body.rs :: an_indented_closer_closes_an_indented_opener [line 39]
#[test]
fn compat01_html_54b29398612e() {
    assert_eq!(
        render("a\n %%%% x\n b\n   %%%%\nc\n", &RenderOptions::default()),
        "<p>a</p>\n<p>c</p>"
    );
}

// tests/indented_comment_fence_hides_its_body.rs :: an_unclosed_indented_fence_opens_no_block [line 48]
#[test]
fn compat01_html_f09aace78394() {
    assert_eq!(
        render("a\n  %%% x\nb\n", &RenderOptions::default()),
        "<p>a</p>"
    );
}

// tests/symbols.rs :: symbol_attrs_wrap_html_output [line 64]
#[test]
fn compat01_html_13c890647c0b() {
    assert_eq!(
        render(":rocket:{.big}", &RenderOptions::default()),
        "<p><span class=\"big\">:rocket:</span></p>"
    );
}

// tests/symbols.rs :: colon_inline_extension_uses_generic_core_fallback [line 91]
#[test]
fn compat01_html_2e531e4ab261() {
    assert_eq!(
        render(":kbd[Ctrl]", &RenderOptions::default()),
        "<p><span class=\"ext-kbd\">Ctrl</span></p>"
    );
}

// tests/list_item_attributes.rs :: class_on_star_bullet [line 9]
#[test]
fn compat01_html_315ec9b4a77c() {
    assert_eq!(
        render("*{.c} star bullet", &RenderOptions::default()),
        "<ul>\n  <li class=\"c\">star bullet</li>\n</ul>"
    );
}

// tests/list_item_attributes.rs :: paren_delimited_ordered_marker [line 17]
#[test]
fn compat01_html_25d3b480ddf6() {
    assert_eq!(
        render("1){#x} paren delim", &RenderOptions::default()),
        "<ol data-delim=\")\">\n  <li id=\"x\">paren delim</li>\n</ol>"
    );
}

// tests/list_item_attributes.rs :: id_and_classes_keep_source_order [line 25]
#[test]
fn compat01_html_cf3fd78eb16b() {
    assert_eq!(
        render("-{#i .a .b} multi", &RenderOptions::default()),
        "<ul>\n  <li id=\"i\" class=\"a b\">multi</li>\n</ul>"
    );
}

// tests/list_item_attributes.rs :: space_before_brace_is_literal_content [line 39]
#[test]
fn compat01_html_0db1e32ce719() {
    assert_eq!(
        render("- {.c} text", &RenderOptions::default()),
        "<ul>\n  <li>{.c} text</li>\n</ul>"
    );
}

// tests/list_item_attributes.rs :: attributed_bullet_folds_into_a_paragraph [line 85]
#[test]
fn compat01_html_4fcc944ba757() {
    assert_eq!(
        render("para\n-{.c} item", &RenderOptions::default()),
        "<p>para\n-{.c} item</p>"
    );
}

// tests/link_title_attribute_order.rs :: an_inline_link_writes_the_title_before_its_attributes [line 13]
#[test]
fn compat01_html_d829bb775e3f() {
    assert_eq!(
        render("[E](/u \"T\"){.x}", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\" class=\"x\">E</a></p>"
    );
}

// tests/link_title_attribute_order.rs :: a_reference_link_writes_them_in_the_same_order [line 21]
#[test]
fn compat01_html_15fa8a25f6bb() {
    assert_eq!(
        render("[E][ex]{.x}\n\n[ex]: /u \"T\"", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\" class=\"x\">E</a></p>"
    );
}

// tests/link_title_attribute_order.rs :: a_destination_title_occupies_the_html_slot [line 29]
#[test]
fn compat01_html_de5cc588b9ff() {
    assert_eq!(
        render("[E](/u \"T\"){TITLE=Z}", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\">E</a></p>"
    );
}

// tests/link_title_attribute_order.rs :: an_attribute_title_survives_without_a_destination_title [line 37]
#[test]
fn compat01_html_67da2058f652() {
    assert_eq!(
        render("[E](/u){title=Z}", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"Z\">E</a></p>"
    );
}

// tests/link_title_attribute_order.rs :: an_image_was_already_in_that_order [line 45]
#[test]
fn compat01_html_dc6ecf8d46f2() {
    assert_eq!(
        render("![A](/i \"T\"){.x}", &RenderOptions::default()),
        "<img src=\"/i\" alt=\"A\" title=\"T\" class=\"x\">"
    );
}

// tests/link_title_attribute_order.rs :: an_image_destination_title_occupies_the_html_slot [line 53]
#[test]
fn compat01_html_53eca1876830() {
    assert_eq!(
        render("![A](/i \"T\"){title=Z}", &RenderOptions::default()),
        "<img src=\"/i\" alt=\"A\" title=\"T\">"
    );
}

// tests/markdown_smart_typography_mode.rs :: every_target_defaults_to_the_glyph [line 74]
#[test]
fn compat01_html_c92b9fca8a40() {
    assert_eq!(render("a...b", &RenderOptions::default()), "<p>a…b</p>");
}

// tests/list_indent_model_a.rs :: ordered_child_at_content_column_nests [line 28]
#[test]
fn compat01_html_1e47e91b473d() {
    assert_eq!(
        render("1. a\n   1. b", &RenderOptions::default()),
        "<ol>\n  <li>a\n    <ol>\n      <li>b</li>\n    </ol>\n  </li>\n</ol>"
    );
}

// tests/list_indent_model_a.rs :: tab_indented_ordered_child_reaches_content_column [line 36]
#[test]
fn compat01_html_49768e07cb3a() {
    assert_eq!(
        render("1. a\n\t1. b", &RenderOptions::default()),
        "<ol>\n  <li>a\n    <ol>\n      <li>b</li>\n    </ol>\n  </li>\n</ol>"
    );
}

// tests/list_indent_model_a.rs :: unordered_child_at_content_column_nests [line 44]
#[test]
fn compat01_html_37fe05362b2a() {
    assert_eq!(
        render("- a\n  - b", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/list_indent_model_a.rs :: tab_indented_unordered_child_nests [line 52]
#[test]
fn compat01_html_e7a9fd436f21() {
    assert_eq!(
        render("- a\n\t- b", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/list_indent_model_a.rs :: tab_space_aligned_ordered_subitems_are_siblings [line 84]
#[test]
fn compat01_html_e45b35320a06() {
    assert_eq!(
        render("1. a\n\t  1. b\n      2. c", &RenderOptions::default()),
        "<ol>\n  <li>a\n    <ol>\n      <li>b</li>\n      <li>c</li>\n    </ol>\n  </li>\n</ol>"
    );
}

// tests/list_indent_model_a.rs :: tab_space_aligned_unordered_subitems_are_siblings [line 92]
#[test]
fn compat01_html_8b871ad14156() {
    assert_eq!(
        render("- a\n\t  - b\n      - c", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>b</li>\n      <li>c</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/verse_registers_nothing.rs :: indented_comment_closer_in_div [line 96]
#[test]
fn compat01_html_749431ffea54() {
    assert_eq!(
        render(
            "::: container\n%%%\n:::\n  %%%\nkept\n:::\n\n[r]: /url\n\n[t][r]\n",
            &RenderOptions::default()
        ),
        "<div class=\"container\">\n  <p>kept</p>\n</div>\n<p><a href=\"/url\">t</a></p>"
    );
}

// tests/table_row_attributes.rs :: class_on_a_body_row [line 9]
#[test]
fn compat01_html_48afeb8e9ee0() {
    assert_eq!(
        render("| a | b |{.x}", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr class=\"x\"><td>a</td><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/table_row_attributes.rs :: id_and_key_value [line 17]
#[test]
fn compat01_html_8f13e1567221() {
    assert_eq!(
        render("| a |{#r1 data-k=v}", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr id=\"r1\" data-k=\"v\"><td>a</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/table_row_attributes.rs :: composes_with_a_cell_attribute_block [line 33]
#[test]
fn compat01_html_35ac2c837590() {
    assert_eq!(
        render("|{.c} a |{.r}", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr class=\"r\"><td class=\"c\">a</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/quoted_link_definition_in_footnote.rs :: a_quoted_paragraph_keeps_a_definition_shaped_line_as_text [line 19]
#[test]
fn compat01_html_8985fcb4a81a() {
    assert_eq!(
        render(
            "[^n]: a\n  > prose\n  > [r]: /x\n[x][r] [^n]\n",
            &RenderOptions::default()
        ),
        ""
    );
}
