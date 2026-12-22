use carve::api::{Carve, FormatOptions};
use carve::options::{Profile, RenderOptions};
use serde_json::{Value, json};

#[test]
fn c2_b_254_glued_div_attribute_is_applied() {
    let input = "::: word{k=v}\ntext\n:::";
    assert_eq!(
        carve::render(input, &RenderOptions::default()),
        "<div class=\"word\" k=\"v\">\n  <p>text</p>\n</div>"
    );
}

#[test]
fn c2_i_118_open_bracket_and_delimiter_counts() {
    let input = format!("{}*:n[a]", "> ".repeat(199));
    let html = carve::render(&input, &RenderOptions::default());
    assert!(
        html.contains("<p>*<span class=\"ext-n\">a</span></p>"),
        "{html}"
    );
}

#[test]
fn c2_h_165_degraded_block_uses_plain_text() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let input = "> a <b:c> {#x#} d";
    assert_eq!(carve::render(input, &opts), "<p>&gt; a b:c  d</p>");
}

#[test]
fn c2_h_166_keeps_paragraph_in_list_at_bound() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let input = "- - a `b` <c:d>";
    let expected =
        "<ul>\n  <li>\n    <ul>\n      <li>a <code>b</code> c:d</li>\n    </ul>\n  </li>\n</ul>";
    assert_eq!(carve::render(input, &opts), expected);
}

#[test]
fn c2_h_051_raw_html_passes_without_carrier() {
    let opts = {
        let mut value = RenderOptions::default();
        value.roundtrip = true;
        value.raw_html = true;
        value
    };
    assert_eq!(carve::render("`<b>x</b>`{=html}", &opts), "<p><b>x</b></p>");
}

#[test]
fn c2_b_010_crlf_dropped_and_lone_cr_kept_in_degraded_text() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(carve::render("> a\r\nb", &opts), "<p>&gt; a b</p>");
    assert_eq!(carve::render("> a\rb", &opts), "<p>&gt; a\rb</p>");
}

#[test]
fn c2_h_165_degraded_link_child_uses_plain_raw_text() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let input = "[a `<br>`{=html}](u) b";
    assert_eq!(carve::render(input, &opts), "<p>a &lt;br&gt; b</p>");
}

#[test]
fn c2_h_016_r11_kept_nested_item_has_source_line() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value.source_lines = true;
        value
    };
    let html = carve::render("- - -C2-A-034", &opts);
    assert!(
        html.contains("<li data-source-line=\"1\">-C2-A-034</li>"),
        "{html}"
    );
}

#[test]
fn c2_h_165_childless_raw_uses_plain_value() {
    let article = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Article;
        value
    };
    assert_eq!(carve::render("`x`{=html}", &article), "<p>x</p>");
}

#[test]
fn c2_b_119_tab_after_space_opens_anonymous_div() {
    let input = ":::: \tx\nz\n::::";
    assert_eq!(
        carve::render(input, &RenderOptions::default()),
        "<div>\n  <p>z</p>\n</div>"
    );
}

#[test]
fn c2_b_119_glued_name_opens_div_without_lint_warning() {
    let input = ":::note\nx\n:::\n";
    assert_eq!(
        carve::render(input, &RenderOptions::default()),
        "<aside class=\"admonition note\" aria-label=\"Note\">\n  <p>x</p>\n</aside>"
    );
    assert!(
        !carve::lint::lint(input, &carve::lint::LintOptions::default())
            .iter()
            .any(|d| d.code == "block-marker-as-text")
    );
}

#[test]
fn c2_b_119_c2_i_094_c2_i_129_writer_spelling() {
    let writer = Carve::new();
    let opts = FormatOptions::default();
    assert_eq!(
        writer.format(":::note\nx\n:::\n", &opts).unwrap(),
        "::: note\nx\n:::\n"
    );
    for source in [
        "::name[x]\n",
        "std::vec[0]\n",
        ":a-[x]\n",
        ":a_[x]\n",
        "\\::name[x]\n",
    ] {
        assert_eq!(writer.format(source, &opts).unwrap(), source);
    }
    assert_eq!(
        writer.format("\\:{%c%}:name[x]\n", &opts).unwrap(),
        "\\:{% c %}:name[x]\n"
    );
    let response: Value = serde_json::from_str(&carve::api::json::call(
        &json!({"call":"writeWithDiagnostics","tree":{
            "type":"document","astVersion":"3.0","children":[
                {"type":"paragraph","children":[{"type":"text","value":":::note"}]}
            ]
        }})
        .to_string(),
    ))
    .unwrap();
    assert_eq!(response["ok"]["output"], "\\:::note\n");
}

#[test]
fn c2_i_023_line_comment_after_tab_accepts_combining_mark() {
    let input = "a\t%%́x";
    assert_eq!(carve::render(input, &RenderOptions::default()), "<p>a</p>");
}

#[test]
fn c2_h_181_supplied_abbreviation_line_break_is_spelled_as_space() {
    let opts = {
        let mut value = RenderOptions::default();
        value.roundtrip = true;
        value
    };
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in("*[A]: A B", &opts, &arena).unwrap();
    let mut tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    for expansion in ["A\nB", "A\r\nB"] {
        tree["children"][0]["expansion"] = serde_json::Value::String(expansion.to_string());
        let carve::ast::owned::Node::Document(doc) =
            carve::ast::owned::wire::from_value(tree.clone()).unwrap()
        else {
            panic!("expected a document");
        };
        let (html, losses) = carve::html::render_with_losses(&doc.in_arena(&arena), &opts);
        assert_eq!(
            html,
            "<template data-carve-abbreviations>*[A]: A B</template>"
        );
        assert_eq!(losses, ["field-unspellable"]);
    }
}

#[test]
fn c2_h_166_inline_code_adds_no_profile_level() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Comment;
        value
    };
    assert_eq!(
        carve::render("*{+{-{=```a``b```=}-}+}*", &opts),
        "<p><strong><ins><del><mark><code>a``b</code></mark></del></ins></strong></p>"
    );
}

#[test]
fn c2_w_117_supplied_abbreviation_trailing_space_reports_loss() {
    let opts = {
        let mut value = RenderOptions::default();
        value.roundtrip = true;
        value
    };
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in("*[A]: A", &opts, &arena).unwrap();
    let mut tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    tree["children"][0]["expansion"] = serde_json::Value::String("A ".to_string());
    let carve::ast::owned::Node::Document(doc) = carve::ast::owned::wire::from_value(tree).unwrap()
    else {
        panic!("expected a document");
    };
    let (_, losses) = carve::html::render_with_losses(&doc.in_arena(&arena), &opts);
    assert_eq!(losses, ["field-unspellable"]);
}

#[test]
fn c2_h_165_degraded_block_image_uses_fallback_spelling() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(
        carve::render("> ![i](a.png)", &opts),
        "<p>&gt; [img: i]</p>"
    );
}

#[test]
fn c2_a_092_joined_span_mark_discards_its_prefix() {
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(
        "|= H |\n|={.x} ^ |\n| a |",
        &RenderOptions::default(),
        &arena,
    )
    .unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    let mark = &tree["children"][0]["children"][0]["children"][1]["children"][0];
    assert_eq!(mark["header"], false);
    assert_eq!(mark["span"], "rowspan");
    assert_eq!(mark["children"], serde_json::json!([]));
    for field in ["attrs", "lang", "align"] {
        assert!(mark.get(field).is_none(), "{field}: {mark}");
    }
    // C2-A-158 over the older sentence of C2-A-092: the mark cell spans its pipes.
    assert_eq!(mark["pos"]["startOffset"], 8);
}

#[test]
fn c2_a_082_code_caption_skips_sibling_comment() {
    let input = "```js\nx\n```\n%% c\n^ Listing #: L";
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(input, &RenderOptions::default(), &arena).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    assert_eq!(tree["children"][0]["type"], "code_block");
    assert_eq!(tree["children"][0]["caption"]["type"], "caption");
    assert_eq!(tree["children"][1]["type"], "comment");
    assert!(
        carve::render(input, &RenderOptions::default())
            .contains("<figcaption>Listing 1: L</figcaption>")
    );
}

#[test]
fn c2_h_062_captioned_image_in_single_description_keeps_figure() {
    let html = carve::render(":: t\n: ![a](x.png)\n  ^ cap", &RenderOptions::default());
    assert!(html.contains("<dd>\n    <figure>"), "{html}");
    assert!(html.contains("<figcaption>cap</figcaption>"), "{html}");
}

#[test]
fn c2_h_165_nested_degradation_keeps_captions() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let list = carve::render("- ![a](x.png)\n  ^ cap", &opts);
    assert!(list.contains("[img: a]"), "{list}");
    assert!(list.contains("cap"), "{list}");
    let quote = carve::render("> > q\n> ^ cap", &opts);
    assert!(quote.contains("cap"), "{quote}");
}

#[test]
fn c2_b_174_head_test_ignores_unmarked_joining_caret() {
    let input = "|= H |= A |\n|= B | ^ |\n| 1 | 2 |";
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(input, &RenderOptions::default(), &arena).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    let head = &tree["children"][0]["children"][0];
    assert_eq!(head["type"], "table_head");
    assert_eq!(head["children"].as_array().unwrap().len(), 2);
    assert_eq!(head["children"][0]["children"][1]["rowspan"], 2);
}

#[test]
fn c2_b_174_head_test_counts_blocked_less_than_mark() {
    let input = "|= a |= b |\n|= ^ | < |\n| 1 | 2 |";
    let html = carve::render(input, &RenderOptions::default());
    assert!(html.contains("<tbody>"), "{html}");
    assert!(
        html.contains("<th colspan=\"2\" scope=\"row\">^</th>"),
        "{html}"
    );
}

#[test]
fn c2_h_016_inner_captioned_quote_uses_its_own_source_line() {
    let opts = {
        let mut value = RenderOptions::default();
        value.source_lines = true;
        value
    };
    let html = carve::render("{.k}\n> q\n^ cap", &opts);
    assert!(
        html.contains("<figure class=\"k\" data-source-line=\"1\">"),
        "{html}"
    );
    assert!(
        html.contains("<blockquote data-source-line=\"2\">"),
        "{html}"
    );
}

#[test]
fn c2_b_137_comment_only_line_does_not_separate_image_caption() {
    let input = "![a](x.png)\n%% c\n^ cap";
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(input, &RenderOptions::default(), &arena).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    assert_eq!(tree["children"][0]["caption"]["type"], "caption");
    assert!(
        carve::render(input, &RenderOptions::default()).contains("<figcaption>cap</figcaption>")
    );
}

#[test]
fn c2_i_006_unformed_bracket_does_not_bound_delimiter_pairing() {
    let input = format!("{}[.*.]", "*a ".repeat(199));
    let html = carve::render(&input, &RenderOptions::default());
    assert!(html.ends_with("<strong>a [.</strong>.]</p>"), "{html}");
}

#[test]
fn c2_i_006_unclosed_bracket_does_not_bound_delimiter_pairing() {
    let input = "*a ".repeat(197) + "/}*{/[{_^}b{/*}";
    let html = carve::render(&input, &RenderOptions::default());
    assert!(
        html.ends_with("<strong>a <strong>a /}</strong>{/[{_^}b{/</strong>}</p>"),
        "{html}"
    );
}

#[test]
fn c2_h_006_degraded_captioned_child_counts_the_paragraphs_it_leaves() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Comment;
        value
    };
    for (source, html) in [
        (
            "> ```js\n> \n> ```\n> ^ Cap",
            "<blockquote><p>Cap</p></blockquote>",
        ),
        (
            "> ![a](x.png)\n> ^ {%c%}",
            "<blockquote><p>[img: a]</p></blockquote>",
        ),
        (
            "> ![a](x.png)\n> ^ Cap",
            "<blockquote>\n  <p>[img: a]</p>\n  <p>Cap</p>\n</blockquote>",
        ),
        // C2-N-077: a captioned include in an item is degraded like any block.
        (
            "- {{ f @code }}\n  ^ {%c%}",
            "<ul>\n  <li>{{ f @code }}</li>\n</ul>",
        ),
    ] {
        assert_eq!(carve::render(source, &opts), html, "{source}");
    }
    // A captioned block inside the profile stays a figure on its own lines (C2-H-062).
    let html = carve::render("> ![a](x.png)\n> ^ Cap", &RenderOptions::default());
    assert!(html.starts_with("<blockquote>\n  <figure>"), "{html}");
}

#[test]
fn c2_i_118_enclosing_link_counts_when_inner_link_forms() {
    let input = format!("{}- *[x](u)", "> ".repeat(197));
    let html = carve::render(&input, &RenderOptions::default());
    assert!(html.contains("<li>*<a href=\"u\">x</a></li>"), "{html}");
}

#[test]
fn c2_h_165_comment_only_paragraph_writes_nothing() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(carve::render("{#c#}", &opts), "");
    assert_eq!(carve::render("> {#c#}", &opts), "");
    for input in ["{#c#}", "- - {#c#}", "- - - {#c#}"] {
        let arena = carve::Arena::new();
        let doc = carve::parse_resolved_in(input, &opts, &arena).unwrap();
        let (_, losses) = carve::html::render_with_losses(&doc, &opts);
        assert_eq!(losses, ["profile-construct-degraded"], "{input}");
        let strict = {
            let mut value = opts.clone();
            value.strict_losses = true;
            value
        };
        assert!(
            matches!(
                carve::try_render(input, &strict),
                Err(carve::RenderError::Losses(_))
            ),
            "{input}"
        );
    }
}

#[test]
fn c2_h_166_list_at_bound_keeps_empty_item() {
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(
        carve::render("- - - {#c#}\n- b", &opts),
        "<ul>\n  <li>\n    <ul>\n      <li></li>\n    </ul>\n  </li>\n  <li>b</li>\n</ul>"
    );
}

#[test]
fn c2_h_062_captioned_math_at_end_of_footnote_keeps_figure() {
    let input = "x[^a]\n\n[^a]: n\n\n  $$`x`\n  ^ Eq";
    let html = carve::render(input, &RenderOptions::default());
    assert!(html.contains("<figure>"), "{html}");
    assert!(html.contains("<figcaption>Eq</figcaption>"), "{html}");
}

#[test]
fn c2_b_147_raw_block_is_not_a_caption_target() {
    let input = "```=html\n<b>\n```\n^ cap";
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(input, &RenderOptions::default(), &arena).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    assert_eq!(tree["children"][0]["type"], "raw_block");
    let html = carve::render(input, &RenderOptions::default());
    assert!(html.contains("<p>^ cap</p>"), "{html}");
    assert!(!html.contains("<figcaption>"), "{html}");
}

#[test]
fn c2_a_082_comment_after_closed_figure_group_stays_inside_it() {
    let input = "::: figure\n![a](b)\n:::\n%% c\n^ cap";
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(input, &RenderOptions::default(), &arena).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    let group = &tree["children"][0];
    assert_eq!(group["type"], "figure_group");
    assert_eq!(
        group["children"].as_array().unwrap().last().unwrap()["type"],
        "comment"
    );
    assert_eq!(group["caption"]["type"], "caption");
}

#[test]
fn c2_a_082_comment_after_closed_quote_fence_stays_inside_it() {
    let input = "::: >\nq\n:::\n%% c\n^ cap";
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in(input, &RenderOptions::default(), &arena).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&carve::to_json(&doc)).unwrap();
    let quote = &tree["children"][0];
    assert_eq!(quote["type"], "block_quote");
    assert_eq!(
        quote["children"].as_array().unwrap().last().unwrap()["type"],
        "comment"
    );
    assert_eq!(quote["caption"]["type"], "caption");
}

#[test]
fn c2_b_184_continuation_below_blocked_less_than_stays_in_its_cell() {
    let input = "| a | b |\n| ^ | < |\n+ x | y |";
    let html = carve::render(input, &RenderOptions::default());
    assert!(html.contains("<td>&lt; y</td>"), "{html}");
    assert!(!html.contains("a x y"), "{html}");
}

#[test]
fn c2_b_184_continuation_below_joining_less_than_moves_to_origin() {
    let html = carve::render("| a | < |\n+ x | y |", &RenderOptions::default());
    assert!(html.contains("<td colspan=\"2\">a x y</td>"), "{html}");
}

#[test]
fn c2_i_026_comment_transparency_does_not_spend_depth_on_a_failed_opener() {
    let input = format!("{}*{{%c%}} *x*", "*a ".repeat(199));
    let html = carve::render(&input, &RenderOptions::default());
    assert!(html.contains("<strong>x</strong>"), "{html}");
}

#[test]
fn c2_b_010_lone_cr_in_abbreviation_expansion_is_content() {
    let opts = {
        let mut value = RenderOptions::default();
        value.roundtrip = true;
        value
    };
    let arena = carve::Arena::new();
    let doc = carve::parse_resolved_in("*[A]: A\rB", &opts, &arena).unwrap();
    let (html, losses) = carve::html::render_with_losses(&doc, &opts);
    assert_eq!(
        html,
        "<template data-carve-abbreviations>*[A]: A\rB</template>"
    );
    assert!(losses.is_empty(), "{losses:?}");
}

/// C2-H-165, C2-H-205: a paragraph of one comment writes nothing and still reports at its place.
#[test]
fn c2_h_165_lone_comment_beside_a_visible_child_reports_in_source_order() {
    let positions = |source: &str| -> Vec<String> {
        let request = serde_json::json!({
            "call": "renderWithDiagnostics", "source": source, "options": {"profile": "comment"},
        });
        let answer: serde_json::Value =
            serde_json::from_str(&carve::api::json::call(&request.to_string())).unwrap();
        let entries = answer["ok"]["diagnostics"].as_array().unwrap();
        entries
            .iter()
            .map(|entry| entry["path"].as_str().unwrap_or_default().to_owned())
            .collect()
    };
    for (source, paths) in [
        (
            "> p\n> \n> {%z%}",
            vec!["/children/0/children/1/children/0"],
        ),
        (
            "> ```js\n> \n> ```\n> ^ Cap\n> \n> {%z%}",
            vec![
                "/children/0/children/0",
                "/children/0/children/1/children/0",
            ],
        ),
        (
            "- {%y%}\n\n  :::\n  x\n  :::\n\n  {%z%}\n\n  :::\n  w\n  :::",
            vec![
                "/children/0/children/0/children/0/children/0",
                "/children/0/children/0/children/1",
                "/children/0/children/0/children/2/children/0",
                "/children/0/children/0/children/3",
            ],
        ),
        (
            "- p\n\n  {%z%}",
            vec!["/children/0/children/0/children/1/children/0"],
        ),
    ] {
        assert_eq!(positions(source), paths, "{source}");
    }
}

/// C2-H-165: a captioned block that leaves no text reports beside the one line of its quote.
#[test]
fn c2_h_165_empty_captioned_paragraph_reports_beside_a_one_line_quote() {
    let math = |value: &str| {
        json!({"type":"paragraph","role":"math","children":[{"type":"math","display":true,"value":value}],
            "caption":{"type":"caption","children":[{"type":"paragraph","children":[
                {"type":"comment","form":"braced","value":"c"}]}]}})
    };
    let tree = json!({"type":"document","astVersion":"3.0","children":[
        {"type":"block_quote","children":[math("x"), math("")]}]});
    let tree = carve::api::decode_tree(&tree.to_string(), &carve::api::TreeReadOptions::default())
        .unwrap();
    let opts = {
        let mut value = RenderOptions::default();
        value.profile = Profile::Comment;
        value
    };
    let result = Carve::new()
        .render_tree_with_diagnostics(&tree, &opts)
        .unwrap();
    assert_eq!(result.html, "<blockquote><p>x</p></blockquote>");
    assert_eq!(result.diagnostics.len(), 2, "{:?}", result.diagnostics);
}

/// C2-H-205: the include of an item is reported before the label in its caption that ends the budget.
#[test]
fn c2_h_205_degraded_item_include_reports_before_its_caption_budget() {
    let request = json!({
        "call": "renderWithDiagnostics",
        "source": "{#h}\n= ABC\n\n- {{ f @code }}\n  ^ </#h>",
        "options": {"profile": "comment"},
        "host": {"limits": {"derivedTextBytes": 1}},
    });
    let answer = carve::api::json::call(&request.to_string());
    let include = answer.find("does not allow: include").expect("include");
    let budget = answer.find("derived-text-budget").expect("budget");
    assert!(include < budget, "{answer}");
}
