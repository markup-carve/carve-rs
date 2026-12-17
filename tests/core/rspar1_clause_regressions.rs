use carve::RenderOptions;
use carve::include::{Cause, Includes, Request};
use carve::lint::{LintOptions, lint};
use std::sync::Arc;

fn findings(source: &str, code: &str) -> Vec<carve::diagnostic::Diagnostic> {
    lint(source, &{
        let mut value = LintOptions::default();
        value.rules.insert(code.into(), carve::api::RuleSetting::On);
        value
    })
    .into_iter()
    .filter(|finding| finding.code == code)
    .collect()
}

#[test]
fn c2_b_234_list_marker_past_term_mark_ends_term() {
    // carve#6758: inside an item a term ends where a heading ends.
    let nested = "<ul>\n  <li>\n    <dl>\n      <dt>a</dt>\n    </dl>\n    <ul>\n      <li>b</li>\n    </ul>\n  </li>\n</ul>";
    assert_eq!(
        carve::render("- :: a\n   - b", &RenderOptions::default()),
        nested
    );
    assert_eq!(
        carve::render("- :: a\n     - b", &RenderOptions::default()),
        nested
    );
    assert_eq!(
        carve::render("> - :: a\n>      * b", &RenderOptions::default()),
        "<blockquote>\n  <ul>\n    <li>\n      <dl>\n        <dt>a</dt>\n      </dl>\n      <ul>\n        <li>b</li>\n      </ul>\n    </li>\n  </ul>\n</blockquote>"
    );
    assert_eq!(
        carve::render("1. :: a\n       1. b", &RenderOptions::default()),
        "<ol>\n  <li>\n    <dl>\n      <dt>a</dt>\n    </dl>\n    <ol>\n      <li>b</li>\n    </ol>\n  </li>\n</ol>"
    );
    assert!(findings("- :: a\n     - b", "list-marker-without-blank-line").is_empty());
}

#[test]
fn c2_b_234_term_keeps_markers_no_heading_takes() {
    assert_eq!(
        carve::render("- :: a\n     2. b", &RenderOptions::default()),
        "<ul>\n  <li>\n    <dl>\n      <dt>a\n2. b</dt>\n    </dl>\n  </li>\n</ul>"
    );
    assert_eq!(
        carve::render(":: a\n   - b", &RenderOptions::default()),
        "<dl>\n  <dt>a\n- b</dt>\n</dl>"
    );
    let escaped = "- :: a\n     \\- b\n";
    let written = carve::api::Carve::new()
        .format(escaped, &carve::api::FormatOptions::default())
        .unwrap();
    assert_eq!(written, escaped);
    assert_eq!(
        carve::render(escaped, &RenderOptions::default()),
        "<ul>\n  <li>\n    <dl>\n      <dt>a\n- b</dt>\n    </dl>\n  </li>\n</ul>"
    );
}

#[test]
fn c2_b_119_space_then_tab_opens_anonymous_div() {
    assert_eq!(
        carve::render("::: \tnote\nx\n:::", &RenderOptions::default()),
        "<div>\n  <p>x</p>\n</div>"
    );
}

#[test]
fn c2_w_107_escaped_mark_is_no_unclosed_emphasis() {
    assert_eq!(findings("a\\*b", "unclosed-inline-emphasis"), Vec::new());
    assert_eq!(findings("a\\/b", "unclosed-inline-emphasis"), Vec::new());
}

#[test]
fn c2_b_024_lazy_heading_is_no_overindented_block() {
    let source = "- a\n   # b";
    assert_eq!(findings(source, "list-item-block-overindented"), Vec::new());
    let heading = findings(source, "block-opener-without-blank-line");
    assert_eq!(heading.len(), 1);
    assert!(heading[0].message.contains("a heading"));
}

#[test]
fn c2_b_081_definition_in_quote_reports_label_and_colon() {
    let definition = findings("> [a]: /u", "definition-in-container");
    assert_eq!(definition.len(), 1);
    let pos = definition[0].pos.expect("range");
    assert_eq!((pos.start_offset, pos.end_offset), (2, 6));
}

#[test]
fn c2_b_028_structural_openers_report_indent_in_each_owner() {
    for (source, offset, owner) in [
        (" > a", 1, "document"),
        (">  # h", 3, "block quote"),
        ("::: note\n  # h\n:::", 11, "its fenced container"),
    ] {
        let findings = findings(source, "block-opener-overindented");
        assert_eq!(findings.len(), 1, "{source:?}: {findings:?}");
        assert_eq!(findings[0].pos.expect("range").start_offset, offset);
        assert!(findings[0].message.contains(owner));
    }
}

#[test]
fn c2_b_119_refused_glued_label_reports_inside_containers() {
    for source in ["> :::[x]", "- :::[x]"] {
        let markers = findings(source, "block-marker-as-text");
        assert_eq!(markers.len(), 1, "{source:?}: {markers:?}");
        assert_eq!(markers[0].pos.expect("range").start_offset, 2);
        assert!(markers[0].message.contains("a colon fence"));
    }
}

#[test]
fn c2_w_138_fence_on_later_paragraph_line_has_no_first_line_warning() {
    let findings = findings("a\n  ~~~\n", "block-marker-as-text");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn c2_b_125_short_colon_fence_names_its_enclosing_close() {
    let findings = findings("::: a\n:::: b\nx\n:::\n", "colon-fence-length-mismatch");
    assert_eq!(findings.len(), 1);
    assert!(
        findings[0]
            .message
            .contains("closes an enclosing container")
    );
}

#[test]
fn c2_h_172_math_bidi_control_is_reported() {
    let bidi = findings("$`x\u{2066}y`\n", "bidi-control-in-source");
    assert_eq!(bidi.len(), 1);
    let pos = bidi[0].pos.expect("range");
    assert_eq!(
        (pos.start_line, pos.start_column, pos.end_column),
        (1, 4, 5)
    );
    assert!(bidi[0].message.contains("U+2066"));
}

#[test]
fn c2_w_138_closing_marker_before_attributes_uses_span_variant() {
    let attribute = findings("*a * b*{.c}", "emphasis-marker-before-attributes");
    assert_eq!(attribute.len(), 1);
    let pos = attribute[0].pos.expect("range");
    assert_eq!((pos.start_offset, pos.end_offset), (6, 7));
    assert!(attribute[0].message.contains("closes the strong span"));
}

#[test]
fn c2_h_116_reserved_carrier_names_appear_in_loss_messages() {
    let rendered =
        carve::render_with_diagnostics("[t]{data-carve-raw=html}", &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "carrier-attribute-dropped")
        .expect("carrier loss");
    assert_eq!(
        loss.message,
        "Dropped the authored attribute data-carve-raw: the name is reserved for roundtrip import"
    );
    let pos = loss.pos.expect("range");
    assert_eq!((pos.start_offset, pos.end_offset), (4, 23));
}

#[test]
fn c2_h_116_multiple_carrier_losses_keep_their_own_keys() {
    let source = "[a]{data-carve-raw=html} [b]{data-carve-ref=x}";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let losses: Vec<_> = rendered
        .diagnostics
        .iter()
        .filter(|finding| finding.code == "carrier-attribute-dropped")
        .collect();
    assert_eq!(losses.len(), 2);
    for (loss, expected) in losses
        .iter()
        .zip(["data-carve-raw=html", "data-carve-ref=x"])
    {
        assert!(
            loss.message
                .contains(expected.split('=').next().unwrap_or(""))
        );
        let pos = loss.pos.expect("carrier range");
        assert_eq!(
            &source[pos.start_offset as usize..pos.end_offset as usize],
            expected
        );
    }
}

#[test]
fn c2_h_116_nested_carrier_losses_use_each_nodes_attribute_range() {
    let source = "[outer [inner]{data-carve-ref=x}]{data-carve-raw=html}";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let losses: Vec<_> = rendered
        .diagnostics
        .iter()
        .filter(|finding| finding.code == "carrier-attribute-dropped")
        .collect();
    assert_eq!(losses.len(), 2);
    for (loss, expected) in losses
        .iter()
        .zip(["data-carve-raw=html", "data-carve-ref=x"])
    {
        let pos = loss.pos.expect("carrier range");
        assert_eq!(
            &source[pos.start_offset as usize..pos.end_offset as usize],
            expected
        );
    }
}

#[test]
fn c2_h_116_valueless_carrier_loss_uses_the_authored_key_range() {
    let source = "[x]{data-carve-ref}";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "carrier-attribute-dropped")
        .expect("carrier loss");
    let pos = loss.pos.expect("carrier key range");
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "data-carve-ref"
    );
}

#[test]
fn c2_h_116_leading_block_carrier_loss_uses_its_own_line() {
    let source = "{data-carve-ref}\n# H\n";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "carrier-attribute-dropped")
        .expect("carrier loss");
    let pos = loss.pos.expect("carrier key range");
    assert_eq!((pos.start_line, pos.start_column), (1, 2));
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "data-carve-ref"
    );
}

#[test]
fn c2_h_054_raw_format_loss_uses_catalog_message() {
    let rendered =
        carve::render_with_diagnostics("before\n\n```=latex\nx\n", &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "raw-format-dropped")
        .expect("raw loss");
    assert_eq!(
        loss.message,
        "Dropped block raw format \"latex\" while rendering HTML"
    );
}

#[test]
fn c2_h_054_multiple_raw_losses_keep_each_kind_and_format() {
    let source = "`one`{=tex} and `two`{=latex}\n\n```=svg\nimage\n```\n";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let messages: Vec<_> = rendered
        .diagnostics
        .iter()
        .filter(|finding| finding.code == "raw-format-dropped")
        .map(|finding| finding.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Dropped inline raw format \"tex\" while rendering HTML",
            "Dropped inline raw format \"latex\" while rendering HTML",
            "Dropped block raw format \"svg\" while rendering HTML",
        ]
    );
}

#[test]
fn c2_h_054_raw_loss_in_expanded_include_keeps_its_format() {
    let resolver = Arc::new(|request: &Request<'_>| {
        (if request.path == "raw.crv" {
            Ok((b"```=tex\nx\n```\n".to_vec(), "raw.crv".to_string()))
        } else {
            Err(Cause::NotFound)
        })
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    };
    let rendered = carve::render_with_diagnostics("{{ raw.crv }}", &opts);
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "raw-format-dropped")
        .expect("raw loss in included file");
    assert_eq!(
        loss.message,
        "Dropped block raw format \"tex\" while rendering HTML"
    );
    assert_eq!(loss.file.as_deref(), Some("raw.crv"));
    assert_eq!(loss.pos.expect("raw range").start_offset, 0);
}

#[test]
fn c2_n_063_render_losses_use_the_expanded_files_positions() {
    let included = "[x](javascript:) [y]{data-carve-ref}";
    let resolver = Arc::new(move |request: &Request<'_>| {
        (if request.path == "child.crv" {
            Ok((included.as_bytes().to_vec(), "child.crv".to_string()))
        } else {
            Err(Cause::NotFound)
        })
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    };
    let rendered = carve::render_with_diagnostics("{{ child.crv }}", &opts);
    for (code, expected) in [
        ("destination-denied", "javascript:"),
        ("carrier-attribute-dropped", "data-carve-ref"),
    ] {
        let loss = rendered
            .diagnostics
            .iter()
            .find(|finding| finding.code == code)
            .unwrap_or_else(|| panic!("missing {code}"));
        assert_eq!(loss.file.as_deref(), Some("child.crv"));
        let pos = loss.pos.expect("included range");
        assert_eq!(
            &included[pos.start_offset as usize..pos.end_offset as usize],
            expected
        );
    }
}

#[test]
fn c2_n_063_carrier_ranges_do_not_collide_across_included_files() {
    let included = "[x]{data-carve-ref}";
    let resolver = Arc::new(move |request: &Request<'_>| {
        (if matches!(request.path, "one.crv" | "two.crv") {
            Ok((included.as_bytes().to_vec(), request.path.to_string()))
        } else {
            Err(Cause::NotFound)
        })
        .map(|(text, id)| carve::api::IncludeAnswer::new(text, id))
    });
    let opts = {
        let mut value = RenderOptions::default();
        value.includes = Some(Includes::new(resolver));
        value
    };
    let rendered = carve::render_with_diagnostics("{{ one.crv }}\n\n{{ two.crv }}", &opts);
    let losses: Vec<_> = rendered
        .diagnostics
        .iter()
        .filter(|finding| finding.code == "carrier-attribute-dropped")
        .collect();
    assert_eq!(losses.len(), 2);
    for (loss, file) in losses.iter().zip(["one.crv", "two.crv"]) {
        assert_eq!(loss.file.as_deref(), Some(file));
        let pos = loss.pos.expect("included carrier range");
        assert_eq!(
            &included[pos.start_offset as usize..pos.end_offset as usize],
            "data-carve-ref"
        );
    }
}

#[test]
fn c2_i_096_crossref_case_variant_uses_the_catalog_phrase() {
    let source = "{#intro}\n# Intro\n\nSee </#Intro>";
    let crossrefs = findings(source, "broken-crossref");
    assert_eq!(crossrefs.len(), 1);
    assert_eq!(
        crossrefs[0].message,
        "Cross-reference </#Intro> matches no id; the id intro differs only in case, and cross-references are case-sensitive, so it renders as the literal text \"</#Intro>\"."
    );
}

#[test]
fn c2_b_081_nested_footnote_shapes_are_text() {
    let footnotes = findings(
        "- [^a b]: x\n  > [^a  b]: y",
        "footnote-labels-differ-only-in-whitespace",
    );
    assert_eq!(footnotes, Vec::new());
}

#[test]
fn c2_b_168_table_shaped_paragraph_names_its_owner() {
    let paragraphs = findings("| a | b |\n| c | d\n| e | f |", "table-shaped-paragraph");
    assert_eq!(paragraphs.len(), 1);
    assert!(paragraphs[0].message.contains("stays as paragraph text"));
}

#[test]
fn c2_b_010_lone_cr_remains_table_shaped_paragraph_text() {
    let source = "| é |\r| 字 |\r";
    let found = findings(source, "table-shaped-paragraph");
    assert_eq!(found.len(), 1);
    let pos = found[0].pos.expect("table-shaped warning range");
    assert_eq!(
        (pos.start_offset, pos.end_offset),
        (0, u32::try_from(source.len()).unwrap())
    );
    assert!(findings("| é |\r\n| 字 |", "table-shaped-paragraph").is_empty());
}

#[test]
fn c2_b_010_table_line_endings_variants() {
    for i in 0..1_000 {
        let content = format!("{}é{}字", "a".repeat(i % 13), " ".repeat(i % 5));
        let ending = if i % 2 == 0 { "\r" } else { "\r\n" };
        let source = format!("| {content} |{ending}");
        let found = findings(&source, "table-shaped-paragraph");
        assert_eq!(found.len(), usize::from(i % 2 == 0), "variant {i}");
    }
}

#[test]
fn c2_h_075_semantic_key_ignores_quoted_value_text() {
    let source = "[x](u){note=\"see kbd=x\" kbd=y}";
    let finding = findings(source, "semantic-attribute-outside-span");
    assert_eq!(finding.len(), 1);
    let pos = finding[0].pos.expect("semantic key range");
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "kbd"
    );
    assert_eq!(pos.start_offset as usize, source.rfind("kbd").unwrap());
}

#[test]
fn c2_h_082_nested_image_alt_keeps_image_loss_variant() {
    let rendered =
        carve::render_with_diagnostics("![a [b]](javascript:)", &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "destination-denied")
        .expect("denied destination");
    assert_eq!(loss.message, "Blanked a denied image source");
}

#[test]
fn c2_h_082_multiple_destinations_keep_their_ranges_and_variants() {
    let source = "[link](javascript:) ![a [b]](javascript:)";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let losses: Vec<_> = rendered
        .diagnostics
        .iter()
        .filter(|finding| finding.code == "destination-denied")
        .collect();
    assert_eq!(losses.len(), 2);
    assert_eq!(losses[0].message, "Blanked a denied destination scheme");
    assert_eq!(losses[1].message, "Blanked a denied image source");
    assert_eq!(losses[0].pos.expect("link range").start_offset, 7);
    assert_eq!(losses[1].pos.expect("image range").start_offset, 29);
}

#[test]
fn c2_h_082_suppressed_nested_link_does_not_shift_a_later_image_loss() {
    let source = "[outer [inner](javascript:)](/safe) ![image](javascript:)";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let losses: Vec<_> = rendered
        .diagnostics
        .iter()
        .filter(|finding| finding.code == "destination-denied")
        .collect();
    assert_eq!(losses.len(), 1);
    assert_eq!(losses[0].message, "Blanked a denied image source");
    let pos = losses[0].pos.expect("image source range");
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "javascript:"
    );
}

#[test]
fn c2_h_082_denied_destination_range_stays_before_trailing_attributes() {
    let source = "[x](javascript:){note=javascript:}";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "destination-denied")
        .expect("denied destination");
    let pos = loss.pos.expect("destination range");
    assert_eq!((pos.start_offset, pos.end_offset), (4, 15));
}

#[test]
fn c2_w_138_semantic_value_finding_covers_the_authored_token() {
    let source = "[x]{kbd=\"V\"}";
    let attribute = findings(source, "semantic-attribute-value-ignored");
    assert_eq!(attribute.len(), 1);
    let pos = attribute[0].pos.expect("range");
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "kbd=\"V\""
    );
}

#[test]
fn c2_w_138_semantic_value_finding_skips_matching_span_text() {
    let source = "[kbd=x]{kbd=v}";
    let findings = findings(source, "semantic-attribute-value-ignored");
    assert_eq!(findings.len(), 1);
    let pos = findings[0].pos.expect("attribute range");
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "kbd=v"
    );
}

#[test]
fn c2_h_075_non_span_semantic_range_is_only_the_authored_key() {
    let source = "[a {example}](u){kbd=yes}";
    let findings = findings(source, "semantic-attribute-outside-span");
    assert_eq!(findings.len(), 1);
    let pos = findings[0].pos.expect("attribute key range");
    assert_eq!(
        &source[pos.start_offset as usize..pos.end_offset as usize],
        "kbd"
    );
}

#[test]
fn c2_h_075_semantic_range_finds_an_earlier_glued_attribute_block() {
    for (source, code, expected) in [
        (
            "[x]{kbd=v}{.c}",
            "semantic-attribute-value-ignored",
            "kbd=v",
        ),
        (
            "[x](u){kbd=v}{.c}",
            "semantic-attribute-outside-span",
            "kbd",
        ),
    ] {
        let findings = findings(source, code);
        assert_eq!(findings.len(), 1, "{source}");
        let pos = findings[0].pos.expect("attribute range");
        assert_eq!(
            &source[pos.start_offset as usize..pos.end_offset as usize],
            expected
        );
    }
}

#[test]
fn c2_w_138_semantic_value_finding_covers_only_the_key_and_value() {
    for (source, expected) in [
        ("[x]{kbd=v .c}", "kbd=v"),
        ("[x]{kbd=\"v w\" .c}", "kbd=\"v w\""),
    ] {
        let findings = findings(source, "semantic-attribute-value-ignored");
        assert_eq!(findings.len(), 1, "{source}");
        let pos = findings[0].pos.expect("value range");
        assert_eq!(
            &source[pos.start_offset as usize..pos.end_offset as usize],
            expected
        );
    }
}

#[test]
fn c2_h_082_denied_destination_uses_catalog_range_and_message() {
    let rendered =
        carve::render_with_diagnostics("[](\u{202e}javascript:)", &RenderOptions::default());
    let loss = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "destination-denied")
        .expect("destination loss");
    assert_eq!(loss.message, "Blanked a denied destination scheme");
    let pos = loss.pos.expect("range");
    assert_eq!(
        (pos.start_line, pos.start_column, pos.end_column),
        (1, 4, 16)
    );
}

#[test]
fn c2_a_039_duplicate_id_reports_the_second_authored_id() {
    let source = "{#dup}\n# A\n\n{#dup}\n# B";
    let rendered = carve::render_with_diagnostics(source, &RenderOptions::default());
    let duplicate = rendered
        .diagnostics
        .iter()
        .find(|finding| finding.code == "duplicate-id")
        .expect("duplicate id");
    let pos = duplicate.pos.expect("range");
    assert_eq!(
        (pos.start_line, pos.start_column, pos.end_column),
        (4, 2, 6)
    );
    assert!(duplicate.message.contains("Duplicate authored id \"dup\""));
}

#[test]
fn c2_w_138_table_marker_message_has_concrete_prefix() {
    let markers = findings("|{.a}< x |", "table-marker-run-padding");
    assert_eq!(markers.len(), 1);
    assert!(markers[0].message.contains("{< .a}"));
    let pos = markers[0].pos.expect("range");
    assert_eq!((pos.start_offset, pos.end_offset), (1, 6));
}
