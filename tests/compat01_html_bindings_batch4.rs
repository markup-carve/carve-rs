//! Complete HTML outputs from literal 0.1.14 source and expected bindings.
use carve::{RenderOptions, render};

// tests/lazy_line_after_description_sibling_list.rs :: no_description
#[test]
fn compat01_html_bindings_3() {
    assert_eq!(
        render("- a\n    - a\n      - b\n   q\n", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <ul>\n      <li>a\n        <ul>\n          <li>b\nq</li>\n        </ul>\n      </li>\n    </ul>\n  </li>\n</ul>"
    );
}

// tests/line_block_payload_colon_runs.rs :: an_indented_blank_after_a_lazy_line_does_not_claim_the_next_item
#[test]
fn compat01_html_bindings_12() {
    assert_eq!(
        render("- ::: |\n  a\nlazy\n  \n- b\n", &RenderOptions::default()),
        "<ul>\n  <li>\n    <div class=\"line-block\">\n      <p>a<br>\nlazy</p>\n    </div>\n  </li>\n  <li><p>b</p></li>\n</ul>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_table_row_shaped_line_in_a_line_block_takes_a_lazy_line
#[test]
fn compat01_html_bindings_13() {
    assert_eq!(
        render("- a\n  ::: |\n  | x |\ny\n", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <div class=\"line-block\">\n      <p>| x |<br>\ny</p>\n    </div>\n  </li>\n</ul>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_lazy_line_keeps_a_line_block_open_for_its_closer
#[test]
fn compat01_html_bindings_14() {
    assert_eq!(
        render(
            "- ::: |\n  a\nlazy\n  :::\ntail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <div class=\"line-block\">\n      <p>a<br>\nlazy</p>\n    </div>\n  </li>\n</ul>\n<p>tail</p>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: multiple_lazy_lines_keep_the_bare_closer_at_the_list_boundary
#[test]
fn compat01_html_bindings_15() {
    assert_eq!(
        render(
            "- ::: |\n  a\nlazy1\nlazy2\n  :::\ntail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <div class=\"line-block\">\n      <p>a<br>\nlazy1<br>\nlazy2</p>\n    </div>\n  </li>\n</ul>\n<p>tail</p>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_nested_item_closes_after_its_line_blocks_exact_closer
#[test]
fn compat01_html_bindings_17() {
    assert_eq!(
        render(
            "- - ::: |\n    a\nlazy\n    :::\ntail\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <div class=\"line-block\">\n          <p>a<br>\nlazy</p>\n        </div>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>tail</p>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_lazy_line_keeps_a_line_block_open_in_a_description
#[test]
fn compat01_html_bindings_19() {
    assert_eq!(
        render(
            ":: t\n: ::: |\n  a\nlazy\n  :::\ntail\n",
            &RenderOptions::default()
        ),
        "<dl>\n  <dt>t</dt>\n  <dd>\n    <div class=\"line-block\">\n      <p>a<br>\nlazy</p>\n    </div>\n  </dd>\n</dl>\n<p>tail</p>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_lazy_line_keeps_a_line_block_open_in_a_note
#[test]
fn compat01_html_bindings_20() {
    assert_eq!(
        render(
            "[^n]: ::: |\n  a\nlazy\n  :::\ntail[^n]\n",
            &RenderOptions::default()
        ),
        "<p>tail<a id=\"fnref1\" href=\"#fn1\" role=\"doc-noteref\"><sup>1</sup></a></p>\n<section role=\"doc-endnotes\" aria-label=\"Footnotes\">\n  <hr>\n  <ol>\n    <li id=\"fn1\">\n      <div class=\"line-block\">\n        <p>a<br>\nlazy</p>\n      </div>\n      <p><a href=\"#fnref1\" role=\"doc-backlink\" aria-label=\"Back to reference\">↩</a></p>\n    </li>\n  </ol>\n</section>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_line_after_a_closed_nested_line_block_leaves_the_outer_item
#[test]
fn compat01_html_bindings_21() {
    assert_eq!(
        render(
            "- - ::: |\n    x\n    :::\nafter\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <ul>\n      <li>\n        <div class=\"line-block\">\n          <p>x</p>\n        </div>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>after</p>"
    );
}

// tests/list_lazy_line_block_and_term_owner.rs :: a_line_after_a_closed_line_block_under_a_nested_paragraph_leaves_the_list
#[test]
fn compat01_html_bindings_22() {
    assert_eq!(
        render(
            "- - a\n    ::: |\n    x\n    :::\nafter\n",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>\n    <ul>\n      <li>a\n        <div class=\"line-block\">\n          <p>x</p>\n        </div>\n      </li>\n    </ul>\n  </li>\n</ul>\n<p>after</p>"
    );
}

// tests/list_table_caption_flush_follower.rs :: a_sibling_item_ends_a_list_table_caption
#[test]
fn compat01_html_bindings_23() {
    assert_eq!(
        render("- |a|\n  ^ c\n- s", &RenderOptions::default()),
        "<ul>\n  <li>\n    <table>\n      <caption>c</caption>\n      <tbody>\n        <tr><td>a</td></tr>\n      </tbody>\n    </table>\n  </li>\n  <li>s</li>\n</ul>"
    );
}

// tests/plus_attribute_target_column.rs :: plus_attaches_the_block_led_by_an_attribute_at_its_column
#[test]
fn compat01_html_bindings_30() {
    assert_eq!(
        render("- a\n+\n{.x}\n> q\n", &RenderOptions::default()),
        "<ul>\n  <li>a\n    <blockquote class=\"x\"><p>q</p></blockquote>\n  </li>\n</ul>"
    );
}

// tests/quoted_comment_closer_outside_quote.rs :: an_unmarked_closer_hides_a_definition_within_the_comment_span
#[test]
fn compat01_html_bindings_45() {
    assert_eq!(
        render(
            "> %%%\n> [r]: /url\n%%%\n\nSee [r][].\n",
            &RenderOptions::default()
        ),
        "<blockquote>\n\n</blockquote>\n<p>See [r][].</p>"
    );
}

// tests/quoted_lazy_attribute_5223.rs :: a_lazy_line_one_source_column_deeper_does_not_refuse
#[test]
fn compat01_html_bindings_47() {
    assert_eq!(
        render("> q\n> {.k\n tail\n>  #x}\n", &RenderOptions::default()),
        "<blockquote><p>q\n{.k\ntail\n<span class=\"tag\"><strong>#x</strong></span>}</p></blockquote>"
    );
}

// tests/relative_continuation_marker.rs :: a_refused_plus_in_a_quoted_nested_item_keeps_lazy_text
#[test]
fn compat01_html_bindings_60() {
    assert_eq!(
        render("> - a\n>   - b\n>  +\n> tail", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li>a\n      <ul>\n        <li>b\n+\ntail</li>\n      </ul>\n    </li>\n  </ul>\n</blockquote>"
    );
}

// tests/unclosed_div_table_column.rs :: a_table_ends_the_paragraph_that_could_retain_a_flush_continuation
#[test]
fn compat01_html_bindings_63() {
    assert_eq!(
        render(
            "- a\n  ::: box\n    | x | y |\n+ c",
            &RenderOptions::default()
        ),
        "<ul>\n  <li>a\n    <div class=\"box\">\n      <table>\n        <tbody>\n          <tr><td>x</td><td>y</td></tr>\n        </tbody>\n      </table>\n    </div>\n  </li>\n</ul>\n<p>+ c</p>"
    );
}
