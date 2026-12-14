//! Complete 0.1.14 HTML outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole rendered result.

use carve::{RenderOptions, render};

// tests/line_block_keeps_definition_shaped_lines.rs :: a_reference_definition_after_a_commented_opener_still_registers [line 156]
#[test]
fn compat01_html_d06ff353edf8() {
    assert_eq!(
        render(
            "%%%\n::: |\n%%%\n\n[e]: http://e.de\n\nsee [e][]\n",
            &RenderOptions::default()
        ),
        "<p>see <a href=\"http://e.de\">e</a></p>"
    );
}

// tests/line_block_keeps_definition_shaped_lines.rs :: an_unterminated_comment_fence_does_not_suppress_later_line_blocks [line 169]
#[test]
fn compat01_html_c3dd501a025c() {
    assert_eq!(
        render(
            "%%%\n\n::: |\n[^a]: note\n:::\n\nsee [^a]\n",
            &RenderOptions::default()
        ),
        ""
    );
}

// tests/indented_list_comment_retains_owner.rs :: a_matched_comment_fence_keeps_its_block_boundary [line 24]
#[test]
fn compat01_html_3d05605943bb() {
    assert_eq!(
        render(
            "  - x\n  %%%\n  hidden\n  %%%\n  y\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>x</li>\n</ul>\n<p>y</p>"
    );
}

// tests/section_wrapping.rs :: wraps_by_default [line 25]
#[test]
fn compat01_html_84171815daa9() {
    assert_eq!(
        render("# A\n\np\n", &RenderOptions::default()),
        "<section id=\"A\">\n  <h1>A</h1>\n  <p>p</p>\n</section>"
    );
}

// tests/section_wrapping.rs :: keeps_an_authored_id_in_its_source_position [line 132]
#[test]
fn compat01_html_bcaab61a28cb() {
    assert_eq!(
        render("> {#x a=b}\n> # Written\n", &RenderOptions::default()),
        "<blockquote>\n  <h1 id=\"x\" a=\"b\">Written</h1>\n</blockquote>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_run_before_a_soft_break_is_dropped [line 47]
#[test]
fn compat01_html_fb5de2eb0c48() {
    assert_eq!(
        render("abc \ndef\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_run_before_a_soft_break_is_dropped [line 48]
#[test]
fn compat01_html_fc2256d88859() {
    assert_eq!(
        render("abc  \ndef\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_tab_before_a_soft_break_is_dropped [line 53]
#[test]
fn compat01_html_5512b7e66910() {
    assert_eq!(
        render("abc\t\ndef\t\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: the_two_documents_are_the_same_document [line 58]
#[test]
fn compat01_html_efcf522143fe() {
    assert_eq!(
        render("abc \ndef\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: the_two_documents_are_the_same_document [line 58]
#[test]
fn compat01_html_87ecd172c034() {
    assert_eq!(
        render("abc\ndef\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: the_two_documents_are_the_same_document [line 59]
#[test]
fn compat01_html_c9efedf28347() {
    assert_eq!(
        render("abc\t\ndef\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: the_two_documents_are_the_same_document [line 59]
#[test]
fn compat01_html_c8444df00691() {
    assert_eq!(
        render("abc\ndef\n", &RenderOptions::default()),
        "<p>abc\ndef</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_heading_a_list_item_and_a_quote_line_drop_it [line 69]
#[test]
fn compat01_html_ccc28a8fa898() {
    assert_eq!(
        render(
            "# Title \n\n- item \n\n> quoted \n",
            &RenderOptions::default()
        ),
        "<section id=\"Title\">\n  <h1>Title</h1>\n  <ul>\n    <li>item</li>\n  </ul>\n  <blockquote><p>quoted</p></blockquote>\n</section>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_definition_entry_drops_it [line 80]
#[test]
fn compat01_html_dc4c02427e16() {
    assert_eq!(
        render(":: term \n:  def \n", &RenderOptions::default()),
        "<dl>\n  <dt>term</dt>\n  <dd>def</dd>\n</dl>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_table_caption_drops_it [line 87]
#[test]
fn compat01_html_fa4364485eb0() {
    assert_eq!(
        render("| a |\n^ Cap \n", &RenderOptions::default()),
        "<table>\n  <caption>Cap</caption>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_block_quote_and_a_footnote_body_drop_it_before_a_soft_break [line 109]
#[test]
fn compat01_html_5955919604a3() {
    assert_eq!(
        render("> q \n> r\n", &RenderOptions::default()),
        "<blockquote><p>q\nr</p></blockquote>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_block_quote_and_a_footnote_body_drop_it_before_a_soft_break [line 112]
#[test]
fn compat01_html_c2b7d503fccf() {
    assert_eq!(
        render("x[^f]\n\n[^f]: body \n  cont \n", &RenderOptions::default()),
        "<p>x<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>body\ncont<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: a_byte_order_mark_between_two_spaces_keeps_the_mark [line 162]
#[test]
fn compat01_html_37dc6107e7a1() {
    assert_eq!(
        render(" \u{feff} \n", &RenderOptions::default()),
        "<p>\u{feff}</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: control_whitespace_inside_a_construct_is_not_at_a_line_end [line 186]
#[test]
fn compat01_html_b7895ed39057() {
    assert_eq!(
        render("`x ` and !`y `\n", &RenderOptions::default()),
        "<p><code>x </code> and y </p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: control_a_hard_break_backslash_keeps_the_run_in_front_of_it [line 195]
#[test]
fn compat01_html_e08dcb63a222() {
    assert_eq!(
        render("a \\\nb\n", &RenderOptions::default()),
        "<p>a <br>\nb</p>"
    );
}

// tests/trailing_whitespace_is_dropped.rs :: control_a_table_cell_pads_with_spaces_that_are_not_at_a_line_end [line 207]
#[test]
fn compat01_html_b35b481da584() {
    assert_eq!(
        render("| a  |  b |\n", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/lint_source_rules.rs :: a_comment_closer_at_the_host_boundary_hides_definitions [line 299]
#[test]
fn compat01_html_549c43bd8442() {
    assert_eq!(
        render(
            "- item\n  %%%\n  [r]: /url\n\n[use][r]\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>item</li>\n</ul>\n<p>[use][r]</p>"
    );
}

// tests/note_body_definition.rs :: a_footnote_definition_in_a_note_body_still_works_the_old_way [line 53]
#[test]
fn compat01_html_d9d90d847945() {
    assert_eq!(
        render(
            "[^a]: note\n\n[^b]: other\n\nsee[^a] and[^b]",
            &RenderOptions::default()
        ),
        "<p>see<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a> and<a id=\"fnref2\" href=\"#fn2\" role=\"doc-noteref\"><sup>2</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n    <li id=\"fn2\">\n      <p>other<a href=\"#fnref2\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/link_title_escaped_quote.rs :: escaped_quote_in_link_title [line 7]
#[test]
fn compat01_html_974979cda1fb() {
    assert_eq!(
        render("[t](u \"a \\\"b\\\" c\")", &RenderOptions::default()),
        "<p><a href=\"u\" title=\"a &quot;b&quot; c\">t</a></p>"
    );
}

// tests/link_title_escaped_quote.rs :: escaped_quote_in_image_title [line 15]
#[test]
fn compat01_html_066823f81e79() {
    assert_eq!(
        render("![a](i \"t\\\"i\")", &RenderOptions::default()),
        "<img src=\"i\" alt=\"a\" title=\"t&quot;i\">"
    );
}

// tests/link_title_escaped_quote.rs :: plain_title_unaffected [line 23]
#[test]
fn compat01_html_65b90d864912() {
    assert_eq!(
        render("[t](u \"plain\")", &RenderOptions::default()),
        "<p><a href=\"u\" title=\"plain\">t</a></p>"
    );
}

// tests/three_blank_lines_are_a_hard_list_boundary.rs :: one_blank_line_still_loosens [line 44]
#[test]
fn compat01_html_86d2ef83e828() {
    assert_eq!(
        render("- apples\n\n- oranges\n", &RenderOptions::default()),
        "<ul>\n  <li><p>apples</p></li>\n  <li><p>oranges</p></li>\n</ul>"
    );
}

// tests/three_blank_lines_are_a_hard_list_boundary.rs :: two_blank_lines_still_loosen_rather_than_separate [line 55]
#[test]
fn compat01_html_1dafa04a0327() {
    assert_eq!(
        render("- apples\n\n\n- oranges\n", &RenderOptions::default()),
        "<ul>\n  <li><p>apples</p></li>\n  <li><p>oranges</p></li>\n</ul>"
    );
}

// tests/streaming_render.rs :: empty_document_calls_once_and_callback_panics_leave_no_context [line 98]
#[test]
fn compat01_html_b1ef491a1f80() {
    assert_eq!(
        render("[label][ref]", &RenderOptions::default()),
        "<p>[label][ref]</p>"
    );
}

// tests/static_render_mode.rs :: caption_floor_labeled_div_renders_div_label [line 470]
#[test]
fn compat01_html_04c3fc0f7761() {
    assert_eq!(
        render("::: [Notes]\nBody.\n:::", &RenderOptions::default()),
        "<div>\n  <p class=\"div-label\">Notes</p>\n  <p>Body.</p>\n</div>"
    );
}

// tests/static_render_mode.rs :: caption_floor_escapes_label_text [line 477]
#[test]
fn compat01_html_27dd18d8c8f1() {
    assert_eq!(
        render("::: [<b>x</b>]\nBody.\n:::", &RenderOptions::default()),
        "<div>\n  <p class=\"div-label\">&lt;b&gt;x&lt;/b&gt;</p>\n  <p>Body.</p>\n</div>"
    );
}

// tests/static_render_mode.rs :: caption_floor_labeled_admonition_title_first [line 483]
#[test]
fn compat01_html_456fdce22be3() {
    assert_eq!(
        render(
            "::: tip \"Pro Tip\" [Build]\nSave often.\n:::",
            &RenderOptions::default()
        ),
        "<aside class=\"admonition tip\" aria-labelledby=\"adm-1\">\n  <p class=\"admonition-title\" id=\"adm-1\">Pro Tip</p>\n  <p class=\"div-label\">Build</p>\n  <p>Save often.</p>\n</aside>"
    );
}

// tests/the_footnotes_placement_marker_is_picked.rs :: a_placement_inside_a_blockquote_does_not_place_inside_the_blockquote [line 266]
#[test]
fn compat01_html_e44c84db4c28() {
    assert_eq!(
        render(
            "X[^a].\n\n> ::: footnotes\n> :::\n\n[^a]: a\n",
            &RenderOptions::default()
        ),
        "<p>X<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a>.</p>\n<blockquote>\n  <div class=\"footnotes\">\n\n  </div>\n</blockquote>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>a<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/the_footnotes_placement_marker_is_picked.rs :: an_exhausted_character_pool_keeps_text_beside_real_placements [line 409]
#[test]
fn compat01_html_74c9f684a823() {
    assert_eq!(render("clean", &RenderOptions::default()), "<p>clean</p>");
}

// tests/the_footnotes_placement_marker_is_picked.rs :: an_extension_placement_with_an_exhausted_pool_preserves_authored_text [line 453]
#[test]
fn compat01_html_033f41bedbe9() {
    assert_eq!(render("clean", &RenderOptions::default()), "<p>clean</p>");
}

// tests/one_consumed_boolean_spells_the_looseness.rs :: a_valued_loose_is_not_this_key [line 52]
#[test]
fn compat01_html_39fe5b9bc640() {
    assert_eq!(
        render("{loose=x}\n- x\n", &RenderOptions::default()),
        "<ul loose=\"x\">\n  <li>x</li>\n</ul>"
    );
}

// tests/one_consumed_boolean_spells_the_looseness.rs :: on_a_container_with_no_such_axis_the_name_is_not_reserved [line 117]
#[test]
fn compat01_html_cbc4c7ff2368() {
    assert_eq!(
        render("{loose}\n> q\n", &RenderOptions::default()),
        "<blockquote loose=\"\"><p>q</p></blockquote>"
    );
}

// tests/one_consumed_boolean_spells_the_looseness.rs :: on_a_container_with_no_such_axis_the_name_is_not_reserved [line 118]
#[test]
fn compat01_html_665415130f86() {
    assert_eq!(
        render("{loose}\nx\n", &RenderOptions::default()),
        "<p loose=\"\">x</p>"
    );
}

// tests/one_consumed_boolean_spells_the_looseness.rs :: redundant_use_is_a_legal_no_op [line 126]
#[test]
fn compat01_html_46630e56b6d7() {
    assert_eq!(
        render("- a\n\n- b\n", &RenderOptions::default()),
        "<ul>\n  <li><p>a</p></li>\n  <li><p>b</p></li>\n</ul>"
    );
}

// tests/one_consumed_boolean_spells_the_looseness.rs :: a_valued_loose_is_not_the_definition_list_key_either [line 309]
#[test]
fn compat01_html_590b34313468() {
    assert_eq!(
        render("{loose=x}\n:: T\n: d\n", &RenderOptions::default()),
        "<dl loose=\"x\">\n  <dt>T</dt>\n  <dd>d</dd>\n</dl>"
    );
}

// tests/one_consumed_boolean_spells_the_looseness.rs :: a_redundant_definition_list_key_is_a_legal_no_op_in_the_render [line 325]
#[test]
fn compat01_html_9960c7ff5b26() {
    assert_eq!(
        render(":: T\n: a\n\n  b\n", &RenderOptions::default()),
        "<dl>\n  <dt>T</dt>\n  <dd>\n    <p>a</p>\n    <p>b</p>\n  </dd>\n</dl>"
    );
}

// tests/roll_up_511.rs :: a_bare_colon_fence_on_a_marker_line_opens_a_div [line 14]
#[test]
fn compat01_html_c8beb02c8357() {
    assert_eq!(
        render("- :::", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div>\n\n    </div>\n  </li>\n</ul>"
    );
}

// tests/roll_up_511.rs :: a_sibling_marker_after_it_does_not_close_the_item_first [line 22]
#[test]
fn compat01_html_4115bc4d6ed0() {
    assert_eq!(
        render("- :::\n- b", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div>\n\n    </div>\n  </li>\n  <li>b</li>\n</ul>"
    );
}

// tests/roll_up_511.rs :: a_blank_or_a_flush_left_opener_leaves_the_fence_standing [line 30]
#[test]
fn compat01_html_fb666eb6c085() {
    assert_eq!(
        render("- :::\n\nx", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div>\n\n    </div>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// tests/roll_up_511.rs :: a_blank_or_a_flush_left_opener_leaves_the_fence_standing [line 34]
#[test]
fn compat01_html_325840e45e86() {
    assert_eq!(
        render("- :::\n# H", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div>\n\n    </div>\n  </li>\n</ul>\n<section id=\"H\">\n  <h1>H</h1>\n</section>"
    );
}

// tests/roll_up_511.rs :: a_below_column_line_still_folds_the_fence_in_as_text [line 44]
#[test]
fn compat01_html_5f9692519616() {
    assert_eq!(
        render("- :::\nx", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div>\n\n    </div>\n  </li>\n</ul>\n<p>x</p>"
    );
}

// tests/roll_up_511.rs :: item_owned_content_still_becomes_the_body [line 56]
#[test]
fn compat01_html_4486c4c99bf9() {
    assert_eq!(
        render("- :::\n  x", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div>\n      <p>x</p>\n    </div>\n  </li>\n</ul>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: an_inline_block_ends_at_a_newline_inside_a_quoted_value [line 34]
#[test]
fn compat01_html_0a1125db859a() {
    assert_eq!(
        render("*x*{k=\"a\nb\"}\n", &RenderOptions::default()),
        "<p><strong>x</strong>{k=“a\nb”}</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: a_block_attribute_line_ends_at_a_newline_inside_a_quoted_value [line 44]
#[test]
fn compat01_html_dc55824851e6() {
    assert_eq!(
        render("{k=\"a\nb\"}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{k=“a\nb”}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: the_single_quoted_form_answers_the_same_way [line 52]
#[test]
fn compat01_html_0fb9cfd1198c() {
    assert_eq!(
        render("{k='a\nb'}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{k=‘a\nb’}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: the_single_quoted_form_answers_the_same_way [line 56]
#[test]
fn compat01_html_e7dd4d961bf1() {
    assert_eq!(
        render("*x*{k='a\nb'}\n", &RenderOptions::default()),
        "<p><strong>x</strong>{k=‘a\nb’}</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: control_the_same_value_on_one_line_is_an_ordinary_attribute [line 69]
#[test]
fn compat01_html_0b2f80fef76b() {
    assert_eq!(
        render("*x*{k=\"a b\"}\n", &RenderOptions::default()),
        "<p><strong k=\"a b\">x</strong></p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: control_a_continuation_between_two_attributes_is_still_one_block [line 82]
#[test]
fn compat01_html_da9a8228e899() {
    assert_eq!(
        render("{.a\n.b}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{.a\n.b}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: control_a_continuation_after_a_closed_quoted_value_is_still_one_block [line 93]
#[test]
fn compat01_html_54e35379bc52() {
    assert_eq!(
        render(
            "{k=\"a\\\"x\"\n.b}\n\nparagraph\n",
            &RenderOptions::default()
        ),
        "<p>{k=“a\"x”\n.b}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: an_escape_in_an_unquoted_value_rejects_the_wrapped_block [line 102]
#[test]
fn compat01_html_5b1850ae033c() {
    assert_eq!(
        render("{k=a\\\"x\n.b}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{k=a\"x\n.b}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: control_a_value_that_closes_before_the_break_keeps_the_block [line 112]
#[test]
fn compat01_html_8e2abbb872b5() {
    assert_eq!(
        render("{k=\"a\"\n.b}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{k=“a”\n.b}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: control_a_value_that_closes_before_the_break_keeps_the_block [line 116]
#[test]
fn compat01_html_b0fc0747fac7() {
    assert_eq!(
        render(
            "{k=\"a\"\nk2=\"b\nc\"}\n\nparagraph\n",
            &RenderOptions::default()
        ),
        "<p>{k=“a”\nk2=“b\nc”}</p>\n<p>paragraph</p>"
    );
}

// tests/quoted_value_stops_at_the_newline.rs :: control_a_blank_line_still_ends_the_block [line 124]
#[test]
fn compat01_html_cf86ef4ff31c() {
    assert_eq!(
        render("{.a\n\n.b}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{.a</p>\n<p>.b}</p>\n<p>paragraph</p>"
    );
}

// tests/numbered_listing_equation.rs :: inline_math_or_trailing_prose_is_not_wrapped [line 84]
#[test]
fn compat01_html_d88036a68443() {
    assert_eq!(
        render(
            "Energy is $`E=mc^2` here.\n^ Equation #: x",
            &RenderOptions::default()
        ),
        "<p>Energy is <span class=\"math inline\" role=\"math\">\\(E=mc^2\\)</span> here.\n^ Equation #: x</p>"
    );
}

// tests/item_comment_below_a_fenced_body.rs :: a_comment_with_no_open_fence_still_keeps_the_item [line 52]
#[test]
fn compat01_html_b5498eb02e6c() {
    assert_eq!(
        render("- a\n%% c\n  b\n", &RenderOptions::default()),
        "<ul>\n  <li>a\nb</li>\n</ul>"
    );
}

// tests/inline_code_attr.rs :: class_on_inline_code [line 7]
#[test]
fn compat01_html_6ec5a82ce404() {
    assert_eq!(
        render("`code`{.cls}", &RenderOptions::default()),
        "<p><code class=\"cls\">code</code></p>"
    );
}

// tests/inline_code_attr.rs :: id_and_classes_on_inline_code [line 15]
#[test]
fn compat01_html_2d54811ca740() {
    assert_eq!(
        render("`x`{#i .a .b}", &RenderOptions::default()),
        "<p><code id=\"i\" class=\"a b\">x</code></p>"
    );
}

// tests/term_invisible_comment_break.rs :: below_column_comment_keeps_the_term_break [line 4]
#[test]
fn compat01_html_724992fab6cc() {
    assert_eq!(
        render("- :: a\n %%", &RenderOptions::default()),
        "<ul>\n  <li>\n    <dl>\n      <dt>a</dt>\n    </dl>\n  </li>\n</ul>"
    );
}

// tests/table_row_closing_pipe.rs :: complete_row_is_a_table [line 14]
#[test]
fn compat01_html_01c4b44bb885() {
    assert_eq!(
        render("| a |", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/table_row_closing_pipe.rs :: incomplete_row_does_not_interrupt_paragraph_or_heading [line 25]
#[test]
fn compat01_html_8876c2fbcd84() {
    assert_eq!(
        render("# H\n| a", &RenderOptions::default()),
        "<section id=\"H\">\n  <h1>H</h1>\n  <p>| a</p>\n</section>"
    );
}

// tests/table_row_closing_pipe.rs :: continuation_row_without_a_closing_pipe_is_paragraph [line 41]
#[test]
fn compat01_html_537f9bea8b72() {
    assert_eq!(
        render("| a | b |\n+ c | d", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>\n<p>+ c | d</p>"
    );
}

// tests/table_row_closing_pipe.rs :: continuation_row_with_a_closing_pipe_still_joins [line 49]
#[test]
fn compat01_html_a41a9eea549a() {
    assert_eq!(
        render("| a | b |\n+ c | d |", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a c</td><td>b d</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/table_row_closing_pipe.rs :: lone_plus_after_a_row_ends_the_table [line 57]
#[test]
fn compat01_html_c2ce4a816d21() {
    assert_eq!(
        render("| a | b |\n+", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>\n<p>+</p>"
    );
}

// tests/table_row_closing_pipe.rs :: continuation_row_takes_no_row_attribute_block [line 67]
#[test]
fn compat01_html_24e3e24ad8af() {
    assert_eq!(
        render("| a | b |\n+ c |{.x}", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>\n<p>+ c |{.x}</p>"
    );
}

// tests/table_row_closing_pipe.rs :: an_unclosed_continuation_row_ends_the_table_for_good [line 75]
#[test]
fn compat01_html_17f10de4af02() {
    assert_eq!(
        render("| a | b |\n+ c | d\n+ e | f |", &RenderOptions::default()),
        "<table>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>\n<p>+ c | d\n+ e | f |</p>"
    );
}

// tests/reference_definition_attributes.rs :: definition_attributes_transfer_to_the_link [line 14]
#[test]
fn compat01_html_43b727db7d88() {
    assert_eq!(
        render(
            "[Example][ex]\n\n[ex]: https://example.com {.external}\n",
            &RenderOptions::default()
        ),
        "<p><a href=\"https://example.com\" class=\"external\">Example</a></p>"
    );
}

// tests/reference_definition_attributes.rs :: every_link_resolving_the_label_gets_them [line 25]
#[test]
fn compat01_html_a41074f99614() {
    assert_eq!(
        render(
            "[A][ex] [B][ex]\n\n[ex]: /u {.e}\n",
            &RenderOptions::default()
        ),
        "<p><a href=\"/u\" class=\"e\">A</a> <a href=\"/u\" class=\"e\">B</a></p>"
    );
}

// tests/reference_definition_attributes.rs :: a_repeated_class_within_one_block_still_deduplicates [line 48]
#[test]
fn compat01_html_6f1b9ff45cf1() {
    assert_eq!(
        render("[x][r]{.a .a}\n\n[r]: /u\n", &RenderOptions::default()),
        "<p><a href=\"/u\" class=\"a\">x</a></p>"
    );
}

// tests/reference_definition_attributes.rs :: a_brace_run_with_no_space_stays_in_the_destination [line 58]
#[test]
fn compat01_html_e76ae3074c11() {
    assert_eq!(
        render("[x][r]\n\n[r]: /u{.x}\n", &RenderOptions::default()),
        "<p><a href=\"/u{.x}\">x</a></p>"
    );
}

// tests/reference_definition_attributes.rs :: a_junk_tail_is_not_a_definition [line 77]
#[test]
fn compat01_html_eff0fdf5bdc5() {
    assert_eq!(
        render("[x][r]\n\n[r]: /u junk here\n", &RenderOptions::default()),
        "<p>[x][r]</p>\n<p>[r]: /u junk here</p>"
    );
}

// tests/reference_definition_attributes.rs :: an_invalid_block_stops_the_line_from_defining [line 105]
#[test]
fn compat01_html_f8933b0d2311() {
    assert_eq!(
        render("[x][r]\n\n[r]: /u {!!!}\n", &RenderOptions::default()),
        "<p>[x][r]</p>\n<p>[r]: /u {!!!}</p>"
    );
}

// tests/symbol_attribute_run_4171_4172.rs :: symbol_consumes_all_glued_attribute_blocks [line 6]
#[test]
fn compat01_html_b2a02b4048a3() {
    assert_eq!(
        render(":s:{.a}{.b}", &RenderOptions::default()),
        "<p><span class=\"a b\">:s:</span></p>"
    );
}

// tests/list_item_attribute_line.rs :: braces_trailed_by_text_stay_literal [line 22]
#[test]
fn compat01_html_148c421b33a8() {
    assert_eq!(
        render("- {.c} literal text\n", &RenderOptions::default()),
        "<ul>\n  <li>{.c} literal text</li>\n</ul>"
    );
}

// tests/list_item_attribute_line.rs :: abutting_braces_attribute_the_item_itself [line 30]
#[test]
fn compat01_html_c9b24187552c() {
    assert_eq!(
        render("-{.item} An attributed item.\n", &RenderOptions::default()),
        "<ul>\n  <li class=\"item\">An attributed item.</li>\n</ul>"
    );
}

// tests/list_item_attribute_line.rs :: an_invalid_brace_run_keeps_its_lazy_line_in_the_item [line 64]
#[test]
fn compat01_html_b8ed4aefa0af() {
    assert_eq!(
        render("- {not attrs\nlazy\n", &RenderOptions::default()),
        "<ul>\n  <li>{not attrs\nlazy</li>\n</ul>"
    );
}
