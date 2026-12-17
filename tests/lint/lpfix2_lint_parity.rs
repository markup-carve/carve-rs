use carve::lint::{LintOptions, lint};

fn spans(source: &str, rule: &str) -> Vec<(u32, u32)> {
    lint(source, &{
        let mut value = LintOptions::default();
        value.rules.insert(rule.into(), carve::api::RuleSetting::On);
        value
    })
    .into_iter()
    .filter(|finding| finding.code == rule)
    .filter_map(|finding| finding.pos)
    .map(|pos| (pos.start_offset, pos.end_offset))
    .collect()
}

#[test]
fn list_opener_uses_its_owner_and_visual_column() {
    assert_eq!(
        spans("* a\n\n   :: a\n", "list-item-block-overindented"),
        vec![(8, 12)]
    );
    assert_eq!(
        spans("* a\n\n\t## H\n", "list-item-block-overindented"),
        vec![(6, 10)]
    );
    assert_eq!(
        spans(
            "10. {{ x.crv }}\n\n     ![alt](i.png)\n",
            "list-item-block-overindented"
        ),
        vec![(22, 35)]
    );
}

#[test]
fn hyphen_runs_use_the_parsed_paragraph_and_item() {
    assert_eq!(
        spans("- a\n- ---\n", "setext-heading-underline"),
        Vec::new()
    );
    assert_eq!(
        spans("> { #id }\n-----\n", "setext-heading-underline"),
        vec![(10, 15)]
    );
    assert_eq!(
        spans("> { #id }\n-----\n", "thematic-break-spelling"),
        Vec::new()
    );
    assert_eq!(
        spans(":: t\n: d\n  - ----\n", "thematic-break-spelling"),
        Vec::new()
    );
}

#[test]
fn nested_opener_uses_div_content_column() {
    assert_eq!(
        spans("   :::\n  ***\n", "block-opener-overindented"),
        vec![(3, 6)]
    );
    assert_eq!(
        spans(
            "{{x.crv}}\n\n[^n]: :: x y\n       : text ~sub~\n       ::: bibliography\n       :: term  \n: def \n\t:::",
            "block-opener-overindented"
        ),
        // C2-B-234: `: def` closes the list and the note, so `\t:::` opens a div.
        vec![(51, 54), (93, 96)]
    );
}

#[test]
fn caption_checks_neighbor_behind_container_prefixes() {
    assert_eq!(
        spans("> : x\n> | a |\n", "caption-looking-paragraph"),
        vec![(2, 3)]
    );
}

#[test]
fn colon_run_uses_its_actual_open_container() {
    assert_eq!(
        spans("1. ::::\n:::\n", "colon-fence-length-mismatch"),
        Vec::new()
    );
    assert_eq!(
        spans("{.c}\n::::\n:::\n", "colon-fence-length-mismatch"),
        vec![(10, 13)]
    );
    assert_eq!(
        spans("::::\n{#id .c k=v}\n:::\n", "colon-fence-length-mismatch"),
        vec![(18, 21)]
    );
    assert_eq!(
        spans("{.c}\r\n::::\r\n:::\r\n", "colon-fence-length-mismatch"),
        vec![(12, 15)]
    );
    assert_eq!(
        spans(
            "::::\n\n2) - > ::: glossary\n     :::\n\n     > *[HTML]: Hyper\n   term *strong*\n   word [ref][]",
            "colon-fence-length-mismatch"
        ),
        Vec::new()
    );
}

#[test]
fn attribute_run_must_be_an_attribute_leaf() {
    assert_eq!(
        spans("a\n{.c}\nb\n", "unattached-block-attribute"),
        Vec::new()
    );
    assert_eq!(
        spans(":: a\n   {.c}\n", "unattached-block-attribute"),
        Vec::new()
    );
    // C2-B-234: an unindented line below a term closes the list.
    assert_eq!(
        spans(":: a\n{.c}\n", "unattached-block-attribute"),
        vec![(5, 9)]
    );
}

#[test]
fn text_quote_prefix_does_not_hide_inline_attribute() {
    assert_eq!(
        spans(">{.c}\n", "unattached-inline-attribute"),
        vec![(1, 5)]
    );
    assert_eq!(
        spans("a\n> {.c}\n", "unattached-inline-attribute"),
        vec![(4, 8)]
    );
}

#[test]
fn lazy_term_line_is_not_a_definition() {
    assert_eq!(
        spans("i) :: a\n[a]: u\n", "definition-in-container"),
        Vec::new()
    );
    assert_eq!(
        spans(
            "   :: term\n: #H\n  [a]: u\n::::\n",
            "definition-in-container"
        ),
        vec![(18, 22)]
    );
}

#[test]
fn nested_list_columns_use_actual_marker_positions() {
    assert_eq!(
        spans(
            "- a.\n     * +\n    - c\n",
            "list-marker-below-content-column"
        ),
        vec![(18, 21)]
    );
}

#[test]
fn marker_in_nested_div_is_a_paragraph_line() {
    assert_eq!(
        spans(
            "10. :::\n    a\n    - x\n",
            "list-marker-without-blank-line"
        ),
        vec![(18, 21)]
    );
    let source = "1. ^ x\n  1. ![](i.png)\n";
    assert_eq!(
        spans(source, "list-item-body-below-content-column"),
        vec![(9, 22)]
    );
    assert_eq!(spans(source, "list-marker-without-blank-line"), Vec::new());
    assert_eq!(
        spans(
            "- [@key]: author\n  * * *\n\n[^n]: %%\n",
            "list-marker-without-blank-line"
        ),
        Vec::new()
    );
}

#[test]
fn div_bounds_list_interruption_below_description() {
    for source in ["- ::::\n  x\n - y\n", "- ::::\n  :: t\n  : x\n - y\n"] {
        let len = u32::try_from(source.len()).expect("short fixture");
        assert_eq!(
            spans(source, "list-marker-without-blank-line"),
            vec![(len - 4, len - 1)]
        );
    }
    let html = carve::render(
        "- ::::\n  :: t\n  : x\n - y\n",
        &carve::RenderOptions::default(),
    );
    assert!(html.contains("<dd>x\n- y</dd>"), "{html}");
}

#[test]
fn sibling_item_interrupts_a_term() {
    assert_eq!(
        spans("2) :: a\n10. -\n", "description-term-multi-line"),
        Vec::new()
    );
}

#[test]
fn lazy_heading_lines_do_not_join_the_outline() {
    assert_eq!(
        spans(":x\n\t  # H\n ### H\n", "heading-level-skip"),
        Vec::new()
    );
}

#[test]
fn hidden_comment_body_has_no_html_tag() {
    assert_eq!(
        spans(
            "\t>:::\n## H\ni) i) %%%%\n       %%% \n>  a <b>\n",
            "bare-html-tag"
        ),
        Vec::new()
    );
}

#[test]
fn later_html_tag_still_reports_after_a_comparison() {
    assert_eq!(
        spans("x < 3 and <b>text</b>\n", "bare-html-tag"),
        vec![(10, 13)]
    );
}

#[test]
fn list_item_owner_suppresses_nested_opener_warning() {
    assert_eq!(
        spans(
            "2) ***\n   ::: box\n   - [ ] task\n\n   :: x y\n   :::\n",
            "block-opener-overindented"
        ),
        Vec::new()
    );
}
