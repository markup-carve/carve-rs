//! Complete 0.1.14 HTML outputs preserved by the 0.2 engine.
//! Each test pins one literal input and its whole rendered result.

use carve::{RenderOptions, render};

// tests/marker_line_heading.rs :: flush_left_text_after_the_heading_ends_the_item [line 65]
#[test]
fn compat01_html_8478bfd888e3() {
    assert_eq!(
        render("- # H\nlazy\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n</ul>\n<p>lazy</p>"
    );
}

// tests/marker_line_heading.rs :: blank_line_closes_marker_line_heading_and_ends_item [line 75]
#[test]
fn compat01_html_edf5876af68d() {
    assert_eq!(
        render("- # H\n\nsep\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n</ul>\n<p>sep</p>"
    );
}

// tests/marker_line_heading.rs :: blank_before_sibling_loosens_after_marker_line_heading [line 87]
#[test]
fn compat01_html_88e835be70da() {
    assert_eq!(
        render("- # H\n\n- b\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <h1 id=\"H\">H</h1>\n  </li>\n  <li><p>b</p></li>\n</ul>"
    );
}

// tests/reference_definition_anchor.rs :: a_trailing_junk_tail_is_not_a_definition [line 48]
#[test]
fn compat01_html_8eddd12e363f() {
    assert_eq!(
        render("[a]: /u zzz\n\n[a][]\n", &RenderOptions::default()),
        "<p>[a]: /u zzz</p>\n<p>[a][]</p>"
    );
}

// tests/reference_definition_anchor.rs :: a_byte_order_mark_after_the_destination_joins_the_destination [line 123]
#[test]
fn compat01_html_6b29123ee20f() {
    assert_eq!(
        render("[a]: /u\u{feff}\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\u{feff}\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_every_legal_shape_still_defines [line 135]
#[test]
fn compat01_html_4731b84894d0() {
    assert_eq!(
        render("[a]: /u\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_every_legal_shape_still_defines [line 139]
#[test]
fn compat01_html_3cb57d8af18f() {
    assert_eq!(
        render("[a]: /u \"T\"\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_every_legal_shape_still_defines [line 143]
#[test]
fn compat01_html_0eee19283b02() {
    assert_eq!(
        render("[a]: /u {.c}\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" class=\"c\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_every_legal_shape_still_defines [line 147]
#[test]
fn compat01_html_a21cb3d7602b() {
    assert_eq!(
        render("[a]: /u \"T\" {.c}\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"T\" class=\"c\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_a_glued_brace_run_is_the_destination [line 159]
#[test]
fn compat01_html_65726059000d() {
    assert_eq!(
        render("[a]: /u{.c}\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u{.c}\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_an_escaped_quote_inside_a_title_does_not_end_it [line 170]
#[test]
fn compat01_html_9c0e5adce1f6() {
    assert_eq!(
        render("[a]: /u \"a\\\"b\"\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" title=\"a&quot;b\">a</a></p>"
    );
}

// tests/reference_definition_anchor.rs :: control_a_footnote_definition_is_a_different_production [line 194]
#[test]
fn compat01_html_1df70301054a() {
    assert_eq!(
        render(
            "x[^f]\n\n[^f]: note with several words\n",
            &RenderOptions::default()
        ),
        "<p>x<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>note with several words<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/semantic_span_sugar.rs :: keeps_remaining_hardened_attributes_on_one_outer_span [line 19]
#[test]
fn compat01_html_eb862baad21c() {
    assert_eq!(
        render(
            "[*Ctrl*+C]{#copy .shortcut kbd data-key=\"copy\" onclick=\"alert(1)\"}",
            &RenderOptions::default()
        ),
        "<p><kbd id=\"copy\" class=\"shortcut\" data-key=\"copy\"><strong>Ctrl</strong>+C</kbd></p>"
    );
}

// tests/semantic_span_sugar.rs :: leaves_unknown_and_case_variant_attributes_ordinary [line 38]
#[test]
fn compat01_html_4c746eb65568() {
    assert_eq!(
        render("[x]{widget KBD}", &RenderOptions::default()),
        "<p><span widget=\"\" KBD=\"\">x</span></p>"
    );
}

// tests/semantic_span_sugar.rs :: explicit_abbr_takes_precedence_over_automatic_expansion [line 46]
#[test]
fn compat01_html_697d7d1dbc9d() {
    assert_eq!(
        render(
            "*[HTML]: Hyper Text Markup Language\n\n[HTML]{abbr=\"Custom\"}",
            &RenderOptions::default()
        ),
        "<p><abbr title=\"Custom\">HTML</abbr></p>"
    );
}

// tests/indented_verse_comment_opener.rs :: an_unclosed_indented_verse_comment_hides_the_rest_of_the_host [line 4]
#[test]
fn compat01_html_0382a8b0bf17() {
    assert_eq!(
        render("::: |\n %%%\n", &RenderOptions::default()),
        "<div class=\"line-block\">\n\n</div>"
    );
}

// tests/plain_unresolved_footnote.rs :: it_agrees_with_the_html_target_about_the_same_input [line 25]
#[test]
fn compat01_html_24d0419607de() {
    assert_eq!(
        render("Use [^a].\n", &RenderOptions::default()),
        "<p>Use [^a].</p>"
    );
}

// tests/symbol_quote_context.rs :: quote_direction_uses_the_symbol_output [line 13]
#[test]
fn compat01_html_b4dd9f5e8d1b() {
    assert_eq!(
        render("x :a:{.c}\"", &RenderOptions::default()),
        "<p>x <span class=\"c\">:a:</span>”</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_tab_does_not_separate_two_attributes [line 41]
#[test]
fn compat01_html_9b864cacc6f9() {
    assert_eq!(
        render("*x*{.a\t.b}\n", &RenderOptions::default()),
        "<p><strong>x</strong>{.a\t.b}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_tab_does_not_pad_after_the_opening_brace [line 49]
#[test]
fn compat01_html_25723d616237() {
    assert_eq!(
        render("*y*{\t.c}\n", &RenderOptions::default()),
        "<p><strong>y</strong>{\t.c}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_tab_does_not_pad_before_the_closing_brace [line 57]
#[test]
fn compat01_html_1d13b31e60fe() {
    assert_eq!(
        render("*z*{.d\t}\n", &RenderOptions::default()),
        "<p><strong>z</strong>{.d\t}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_tab_after_an_unquoted_value_ends_the_value_and_satisfies_no_separator [line 66]
#[test]
fn compat01_html_9494c377ee9b() {
    assert_eq!(
        render("*x*{k=a\t.b}\n", &RenderOptions::default()),
        "<p><strong>x</strong>{k=a\t.b}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_tab_in_the_blessed_empty_block_is_not_padding [line 73]
#[test]
fn compat01_html_4cbe413e5196() {
    assert_eq!(
        render("[x]{\t}\n", &RenderOptions::default()),
        "<p>[x]{\t}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_no_break_space_does_not_separate_two_attributes_either [line 86]
#[test]
fn compat01_html_fb643192c822() {
    assert_eq!(
        render("[x]{a b}\n", &RenderOptions::default()),
        "<p>[x]{a&nbsp;b}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: a_no_break_space_does_not_separate_two_attributes_either [line 88]
#[test]
fn compat01_html_0c3c89b29d58() {
    assert_eq!(
        render("[x]{a　b}\n", &RenderOptions::default()),
        "<p>[x]{a　b}</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: control_a_tab_inside_a_quoted_value_is_content [line 100]
#[test]
fn compat01_html_7f95c5dcd5b6() {
    assert_eq!(
        render("*y*{k=\"a\tb\"}\n", &RenderOptions::default()),
        "<p><strong k=\"a\tb\">y</strong></p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: control_the_space_spelling_of_every_position_still_works [line 108]
#[test]
fn compat01_html_79be755f00d5() {
    assert_eq!(
        render("*x*{ .a  .b }\n", &RenderOptions::default()),
        "<p><strong class=\"a b\">x</strong></p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: control_the_space_spelling_of_every_position_still_works [line 111]
#[test]
fn compat01_html_11fdf4b1747e() {
    assert_eq!(
        render("[x]{ }\n", &RenderOptions::default()),
        "<p><span>x</span></p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: block_attributes_reject_interior_tabs_but_allow_edge_whitespace [line 121]
#[test]
fn compat01_html_84d013c938ff() {
    assert_eq!(
        render("{\t.a\t.b\t}\n\nparagraph\n", &RenderOptions::default()),
        "<p>{\t.a\t.b\t}</p>\n<p>paragraph</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: control_a_reference_definitions_trailing_block_reads_the_same_production [line 136]
#[test]
fn compat01_html_4f9978cadc6b() {
    assert_eq!(
        render("[a]: /u {.a\t.b}\n\n[a][]\n", &RenderOptions::default()),
        "<p>[a]: /u {.a\t.b}</p>\n<p>[a][]</p>"
    );
}

// tests/inline_attribute_interior_is_space_only.rs :: control_a_reference_definitions_trailing_block_reads_the_same_production [line 137]
#[test]
fn compat01_html_3a19326f857f() {
    assert_eq!(
        render("[a]: /u {.a .b}\n\n[a][]\n", &RenderOptions::default()),
        "<p><a href=\"/u\" class=\"a b\">a</a></p>"
    );
}

// tests/nested_lazy_continuation.rs :: the_unspaced_spelling_stays_literal [line 26]
#[test]
fn compat01_html_514faab00fec() {
    assert_eq!(
        render("> a\n>> b\nc\n", &RenderOptions::default()),
        "<blockquote><p>a\n&gt;&gt; b\nc</p></blockquote>"
    );
}

// tests/nested_lazy_continuation.rs :: depth_one_is_unchanged [line 36]
#[test]
fn compat01_html_d346d91efc13() {
    assert_eq!(
        render("> a\nb\n", &RenderOptions::default()),
        "<blockquote><p>a\nb</p></blockquote>"
    );
}

// tests/nested_lazy_continuation.rs :: a_nested_container_opener_still_closes_the_paragraph [line 79]
#[test]
fn compat01_html_a61a88962335() {
    assert_eq!(
        render(
            "> a\n> ::: note\n> body\n> :::\nc\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n  <p>a</p>\n  <aside class=\"admonition note\" aria-label=\"Note\">\n    <p>body</p>\n  </aside>\n</blockquote>\n<p>c</p>"
    );
}

// tests/indented_wrapped_attribute_columns.rs :: a_wrapped_attribute_between_definition_columns_attaches_after_the_definition [line 6]
#[test]
fn compat01_html_ebf7e26d18db() {
    assert_eq!(
        render(":: t\n: a\n {.c\n}\npara\n", &RenderOptions::default()),
        "<dl>\n  <dt>t</dt>\n  <dd>a\n{.c\n}\npara</dd>\n</dl>"
    );
}

// tests/indented_wrapped_attribute_columns.rs :: a_wrapped_attribute_between_nested_list_columns_ends_both_items [line 14]
#[test]
fn compat01_html_342580424d5a() {
    assert_eq!(
        render(
            "- outer\n  - a\n   {.c\n  }\npara\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>outer\n    <ul>\n      <li>a\n{.c\n}\npara</li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/nested_marker_term_lazy.rs :: a_separator_below_a_nested_marker_line_term_is_text [line 20]
#[test]
fn compat01_html_941ca40835e9() {
    assert_eq!(
        render("- - :: t\n    : a\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <dl>\n          <dt>t</dt>\n          <dd>a</dd>\n        </dl>\n      </li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/positions_index_the_original_file.rs :: the_mark_is_still_stripped_for_parsing [line 58]
#[test]
fn compat01_html_dea9417ba186() {
    assert_eq!(
        render("\u{feff}# T\n", &RenderOptions::default()),
        "<section id=\"T\">\n  <h1>T</h1>\n</section>"
    );
}

// tests/positions_index_the_original_file.rs :: the_mark_is_still_stripped_for_parsing [line 58]
#[test]
fn compat01_html_5bb3ba4f4000() {
    assert_eq!(
        render("# T\n", &RenderOptions::default()),
        "<section id=\"T\">\n  <h1>T</h1>\n</section>"
    );
}

// tests/link_title_padding_and_citation_separator.rs :: tab_is_not_title_padding [line 20]
#[test]
fn compat01_html_e68e9d3d9df3() {
    assert_eq!(
        render("[t](/u \"T\"\t)", &RenderOptions::default()),
        "<p>[t](/u “T”\t)</p>"
    );
}

// tests/link_def_prepass_line_block_column.rs :: a_line_block_at_the_document_column_under_a_list [line 13]
#[test]
fn compat01_html_dc7fce01f30f() {
    assert_eq!(
        render(". r\n::: |\n[f]: t\n", &RenderOptions::default()),
        "<ol>\n  <li>r</li>\n</ol>\n<div class=\"line-block\">\n  <p>[f]: t</p>\n</div>"
    );
}

// tests/link_def_prepass_line_block_column.rs :: a_line_block_at_the_document_column_keeps_its_closer [line 21]
#[test]
fn compat01_html_eb8798bd8567() {
    assert_eq!(
        render(
            ". r\n::: |\n[f]: t\n:::\n\n[f]\n",
            &RenderOptions::default()
        ),
        "<ol>\n  <li>r</li>\n</ol>\n<div class=\"line-block\">\n  <p>[f]: t</p>\n</div>\n<p>[f]</p>"
    );
}

// tests/quote_frame_brace_runs_5787.rs :: a_comment_run_past_its_brace_after_a_narrower_outer_quote_prefix_is_hidden [line 9]
#[test]
fn compat01_html_50814da9a6f1() {
    assert_eq!(
        render("  > - {% a\n>    b %}\n", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li></li>\n  </ul>\n</blockquote>"
    );
}

// tests/quote_frame_brace_runs_5787.rs :: a_comment_run_past_its_brace_after_a_narrower_outer_quote_prefix_is_hidden [line 13]
#[test]
fn compat01_html_b755d094f12b() {
    assert_eq!(
        render("  > {% a\n>  b\n>  z %}\n", &RenderOptions::default()),
        "<blockquote>\n\n</blockquote>"
    );
}

// tests/quote_frame_brace_runs_5787.rs :: a_quote_behind_item_markers_frames_its_comment_run [line 41]
#[test]
fn compat01_html_e7aa21fe24c6() {
    assert_eq!(
        render("- > {% a\n  >  b\n  >  z %}\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <blockquote>\n\n    </blockquote>\n  </li>\n</ul>"
    );
}

// tests/quote_frame_brace_runs_5787.rs :: a_quote_behind_item_markers_frames_its_comment_run [line 45]
#[test]
fn compat01_html_8c0d26fbd908() {
    assert_eq!(
        render("> - > {% a\n>   >  b %}\n", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li>\n      <blockquote>\n\n      </blockquote>\n    </li>\n  </ul>\n</blockquote>"
    );
}

// tests/lazy_fold_before_an_abbreviation.rs :: an_abbreviation_below_a_marker_line_term_ends_it [line 15]
#[test]
fn compat01_html_30f06fcec69a() {
    assert_eq!(
        render(". :: t\n*[A]: b\n", &RenderOptions::default()),
        "<ol>\n  <li>\n    <dl>\n      <dt>t</dt>\n    </dl>\n  </li>\n</ol>"
    );
}

// tests/lazy_fold_before_an_abbreviation.rs :: an_abbreviation_below_a_top_level_term_defines [line 23]
#[test]
fn compat01_html_445b89dd3d7b() {
    assert_eq!(
        render(":: t\n*[A]: b\n\nA\n", &RenderOptions::default()),
        "<dl>\n  <dt>t</dt>\n</dl>\n<p><abbr title=\"b\">A</abbr></p>"
    );
}

// tests/recursion_and_panics.rs :: link_def_lone_quote_does_not_panic [line 8]
#[test]
fn compat01_html_547fe3f72815() {
    assert_eq!(
        render("[a]: http://x \"\n", &RenderOptions::default()),
        "<p>[a]: http://x “</p>"
    );
}

// tests/recursion_and_panics.rs :: link_def_lone_quote_does_not_panic [line 9]
#[test]
fn compat01_html_e64e07ca89f2() {
    assert_eq!(
        render("[a]: http://x '\n", &RenderOptions::default()),
        "<p>[a]: http://x ‘</p>"
    );
}

// tests/recursion_and_panics.rs :: link_def_lone_quote_does_not_panic [line 11]
#[test]
fn compat01_html_a26069f69d13() {
    assert_eq!(
        render("[a]: http://x \"t\"\n\n[a][]", &RenderOptions::default()),
        "<p><a href=\"http://x\" title=\"t\">a</a></p>"
    );
}

// tests/recursion_and_panics.rs :: normal_nesting_still_renders [line 95]
#[test]
fn compat01_html_57f1808410f0() {
    assert_eq!(
        render(
            "# H\n\n- a\n  - b\n\n> q\n\n[t](u) /i/ *b*\n",
            &RenderOptions::default()
        ),
        "<section id=\"H\">\n  <h1>H</h1>\n  <ul>\n    <li>a\n      <ul>\n        <li>b</li>\n      </ul>\n    </li>\n  </ul>\n  <blockquote><p>q</p></blockquote>\n  <p><a href=\"u\">t</a> <em>i</em> <strong>b</strong></p>\n</section>"
    );
}

// tests/indented_term_in_list_hosted_div.rs :: a_description_at_the_term_column_stays_in_the_div [line 15]
#[test]
fn compat01_html_1405b3d92857() {
    assert_eq!(
        render(
            "- a\n  ::: box\n   :: sub\n   : def\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>a\n    <div class=\"box\">\n      <dl>\n        <dt>sub</dt>\n        <dd>def</dd>\n      </dl>\n    </div>\n  </li>\n</ul>"
    );
}

// tests/verse_stanza_lazy_followers.rs :: a_description_after_a_closed_span_and_more_verse_is_a_sibling [line 30]
#[test]
fn compat01_html_eea323babbc5() {
    assert_eq!(
        render(
            ":: t\n: ::: |\n  x\n\n  %%% c\n  %%%\n  y\n: d\n",
            &RenderOptions::default()
        ),
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <div class=\"line-block\">\n      <p>x</p>\n      <p>y</p>\n    </div>\n  </dd>\n  <dd>d</dd>\n</dl>"
    );
}

// tests/verse_stanza_lazy_followers.rs :: an_unquoted_description_after_an_open_span_is_a_sibling [line 38]
#[test]
fn compat01_html_7c383de80578() {
    assert_eq!(
        render(
            ":: t\n: ::: |\n  x\n  %%%\n: d\n",
            &RenderOptions::default()
        ),
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <div class=\"line-block\">\n      <p>x</p>\n    </div>\n  </dd>\n  <dd>d</dd>\n</dl>"
    );
}

// tests/verse_stanza_lazy_followers.rs :: a_footnote_definition_ends_an_item_stanza [line 62]
#[test]
fn compat01_html_3a22e3e59d52() {
    assert_eq!(
        render("- ::: |\n  x\n[^m]: n\n\n[^m]\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div class=\"line-block\">\n      <p>x</p>\n    </div>\n  </li>\n</ul>\n<p><a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>n<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/verse_stanza_lazy_followers.rs :: a_footnote_definition_ends_a_quoted_stanza [line 70]
#[test]
fn compat01_html_7103e2fbe217() {
    assert_eq!(
        render("> ::: |\n> x\n[^m]: n\n\n[^m]\n", &RenderOptions::default()),
        "<blockquote>\n  <div class=\"line-block\">\n    <p>x</p>\n  </div>\n</blockquote>\n<p><a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <p>n<a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/verse_stanza_lazy_followers.rs :: a_footnote_definition_inside_a_root_line_block_is_verse [line 78]
#[test]
fn compat01_html_85865ff608a6() {
    assert_eq!(
        render("::: |\nx\n[^m]: n\n:::\n", &RenderOptions::default()),
        "<div class=\"line-block\">\n  <p>x<br>\n[^m]: n</p>\n</div>"
    );
}

// tests/line_block_and_arrow.rs :: arrow_does_not_open_a_highlight [line 12]
#[test]
fn compat01_html_470216417cf0() {
    assert_eq!(
        render("a => b; x != y\n", &RenderOptions::default()),
        "<p>a =&gt; b; x ≠ y</p>"
    );
}

// tests/line_block_and_arrow.rs :: line_block_renders_as_a_verse_div [line 22]
#[test]
fn compat01_html_ba7fa7a60b53() {
    assert_eq!(
        render(
            "::: |\nRoses are red,\n  Violets are blue.\n\nStanza two.\n:::\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>Roses are red,<br>\n&nbsp;&nbsp;Violets are blue.</p>\n  <p>Stanza two.</p>\n</div>"
    );
}

// tests/line_block_and_arrow.rs :: indented_hardbreak_block_stays_literal [line 48]
#[test]
fn compat01_html_c1d1572dc62d() {
    assert_eq!(
        render(" ::: \\\n one\n two\n :::\n", &RenderOptions::default()),
        "<div class=\"hardbreaks\">\n  <p>one<br>\ntwo</p>\n</div>"
    );
}

// tests/line_block_and_arrow.rs :: flush_left_line_block_still_opens [line 58]
#[test]
fn compat01_html_b3235389dfd0() {
    assert_eq!(
        render(
            "::: |\nRoses are red,\nViolets are blue.\n:::\n",
            &RenderOptions::default()
        ),
        "<div class=\"line-block\">\n  <p>Roses are red,<br>\nViolets are blue.</p>\n</div>"
    );
}

// tests/line_block_and_arrow.rs :: flush_left_hardbreak_block_still_opens [line 67]
#[test]
fn compat01_html_b8d28457b729() {
    assert_eq!(
        render("::: \\\none\ntwo\n:::\n", &RenderOptions::default()),
        "<div class=\"hardbreaks\">\n  <p>one<br>\ntwo</p>\n</div>"
    );
}

// tests/line_block_and_arrow.rs :: indented_colon_fence_in_quote_keeps_lazy_continuation [line 90]
#[test]
fn compat01_html_006900cb4230() {
    assert_eq!(
        render("> a\n>  ::: |\nlazy\n", &RenderOptions::default()),
        "<blockquote>\n  <p>a</p>\n  <div class=\"line-block\">\n\n  </div>\n</blockquote>\n<p>lazy</p>"
    );
}

// tests/line_block_and_arrow.rs :: indented_colon_fence_in_quote_keeps_lazy_continuation [line 94]
#[test]
fn compat01_html_6d0b593784a9() {
    assert_eq!(
        render("> a\n>  ::: note\nlazy\n", &RenderOptions::default()),
        "<blockquote>\n  <p>a</p>\n  <aside class=\"admonition note\" aria-label=\"Note\">\n\n  </aside>\n</blockquote>\n<p>lazy</p>"
    );
}

// tests/line_block_and_arrow.rs :: flush_colon_fence_in_quote_ends_lazy_continuation [line 105]
#[test]
fn compat01_html_0f1356e42412() {
    assert_eq!(
        render("> a\n> ::: |\nlazy\n", &RenderOptions::default()),
        "<blockquote>\n  <p>a</p>\n  <div class=\"line-block\">\n\n  </div>\n</blockquote>\n<p>lazy</p>"
    );
}

// tests/line_block_and_arrow.rs :: flush_colon_fence_in_quote_ends_lazy_continuation [line 117]
#[test]
fn compat01_html_66f34b13277f() {
    assert_eq!(
        render("> a\n> ::: note\nlazy\n", &RenderOptions::default()),
        "<blockquote>\n  <p>a</p>\n  <aside class=\"admonition note\" aria-label=\"Note\">\n\n  </aside>\n</blockquote>\n<p>lazy</p>"
    );
}

// tests/reference_image_caption_boundary.rs :: later_reference_resolution_keeps_same_caption_boundary [line 16]
#[test]
fn compat01_html_60f2fdc852ab() {
    assert_eq!(
        render("![a][r]\n^ cap\n^ cap\n\n[r]: u", &RenderOptions::default()),
        "<figure>\n  <img src=\"u\" alt=\"a\">\n  <figcaption>cap</figcaption>\n</figure>\n<p>^ cap</p>"
    );
}

// tests/source_lines.rs :: source_lines_disabled_by_default [line 7]
#[test]
fn compat01_html_fb5468654080() {
    assert_eq!(
        render("# Heading\n\nPara one.\n", &RenderOptions::default()),
        "<section id=\"Heading\">\n  <h1>Heading</h1>\n  <p>Para one.</p>\n</section>"
    );
}

// tests/nested_spans_survive_declined_bracket_runs.rs :: nested_spans_survive_declined_bracket_runs [line 6]
#[test]
fn compat01_html_f6e8213ad851() {
    assert_eq!(
        render("[[a]{#1}][]#}\n", &RenderOptions::default()),
        "<p>[<span id=\"1\">a</span>][]#}</p>"
    );
}

// tests/task_state_enumeration.rs :: the_bracket_text_survives [line 55]
#[test]
fn compat01_html_7dbc6afca790() {
    assert_eq!(
        render("- [%] urgent\n", &RenderOptions::default()),
        "<ul>\n  <li>[%] urgent</li>\n</ul>"
    );
}

// tests/task_state_enumeration.rs :: two_characters_were_already_rejected [line 64]
#[test]
fn compat01_html_854867ca0a0c() {
    assert_eq!(
        render("- [ab] item\n", &RenderOptions::default()),
        "<ul>\n  <li>[ab] item</li>\n</ul>"
    );
}

// tests/table_cell_glued_alignment.rs :: a_marker_after_whitespace_is_content_not_alignment [line 53]
#[test]
fn compat01_html_d2cf4ac68abd() {
    assert_eq!(
        render("|= <  A |= B |\n| 1 | 2 |", &RenderOptions::default()),
        "<table>\n  <thead>\n    <tr><th scope=\"col\">&lt;  A</th><th scope=\"col\">B</th></tr>\n  </thead>\n  <tbody>\n    <tr><td>1</td><td>2</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/table_cell_glued_alignment.rs :: valid_glued_markers_align_and_invalid_runs_stay_literal [line 66]
#[test]
fn compat01_html_f5a0ba78e77d() {
    assert_eq!(
        render("|= << Note |= B |\n| 1 | 2 |", &RenderOptions::default()),
        "<table>\n  <thead>\n    <tr><th scope=\"col\">&lt;&lt; Note</th><th scope=\"col\">B</th></tr>\n  </thead>\n  <tbody>\n    <tr><td>1</td><td>2</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/table_cell_glued_alignment.rs :: a_vertical_marker_needs_a_horizontal_partner [line 104]
#[test]
fn compat01_html_725a67b33d96() {
    assert_eq!(
        render(
            "|= ^ Top |= v Bottom |\n| a | b |",
            &RenderOptions::default()
        ),
        "<table>\n  <thead>\n    <tr><th scope=\"col\">^ Top</th><th scope=\"col\">v Bottom</th></tr>\n  </thead>\n  <tbody>\n    <tr><td>a</td><td>b</td></tr>\n  </tbody>\n</table>"
    );
}

// tests/the_markdown_targets_escaping_narrows_on_the_line.rs :: control_the_other_targets_do_not_escape [line 239]
#[test]
fn compat01_html_b0a919c5c129() {
    assert_eq!(render("a _ b", &RenderOptions::default()), "<p>a _ b</p>");
}
