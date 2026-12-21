//! C2-W-146, literal starts reported by the five text rules.
use carve::api::{Carve, FormatOptions, LintOptions, RenderOptions, Severity, lint};

fn check(input: &str, expected: &str) {
    let host = Carve::new();
    let options = FormatOptions::default();
    let render = |source: &str| {
        host.render(source, &RenderOptions::default())
            .expect("HTML")
    };
    assert_eq!(host.format(input, &options).expect("format"), expected);
    assert_eq!(host.format(expected, &options).expect("reformat"), expected);
    assert_eq!(render(input), render(expected));
}

#[test]
fn literal_starts_keep_one_escape_and_no_warning() {
    for (input, expected) in [
        ("\\<u\\>\n", "\\<u>\n"),
        ("\\*2024\n", "\\*2024\n"),
        ("\\~\\{v\\}\n", "\\~{v}\n"),
        ("\\{v\\}\\%%\n", "\\{v}%%\n"),
        ("- \\|..\\%%\n", "- \\|..%%\n"),
    ] {
        check(input, expected);
        let findings = lint(expected, &LintOptions::default()).expect("lint");
        for entry in findings.diagnostics {
            assert_eq!(entry.severity, Severity::Hint);
            assert_eq!(entry.code.as_str(), "unattached-inline-attribute");
        }
    }
}

#[test]
fn adjacent_markup_uses_the_written_byte_offset() {
    check("> - π <u> and `<i>`\n", "> - π \\<u> and `<i>`\n");
    check(
        "%% carve-lint-disable-next-line bare-html-tag\n<b>\n",
        "%% carve-lint-disable-next-line bare-html-tag\n\\<b>\n",
    );
    for source in ["*a * b*{.c}\n", "a < b and /path\n", "a *word*\n"] {
        check(source, source);
    }
}

#[test]
fn rollback_keeps_the_last_successful_round() {
    check("^ test <b> {k=\"<i>\"}\n", "\\^ test \\<b> {k=\"<i>\"}\n");
    check("{#z} text <u>\n", "{#z} text <u>\n");
}

#[test]
fn positioned_fence_titles_take_the_same_round_as_the_group() {
    for (title, escaped) in [
        ("~{v} _x_", "\\~{v} \\_x_"),
        ("**{v}x**", "\\*\\*{v}x**"),
        ("a \\\" **bold**", "a \\\" **bold**"),
    ] {
        let input = format!("```mermaid \"{title}\"\nx\n```\n");
        let expected = format!("```mermaid \"{escaped}\"\nx\n```\n");
        check(&input, &expected);
        let mut options = FormatOptions::default();
        options.extensions.push(
            "carve.fencedRender.mermaid"
                .parse()
                .expect("standard fence"),
        );
        let host = Carve::new();
        assert_eq!(host.format(&input, &options).expect("claimed"), expected);
        assert_eq!(host.format(&expected, &options).expect("again"), expected);
    }
}

#[test]
fn chains_settle_behind_nonwritable_findings_and_before_a_failed_round() {
    let repeated = "[link](x) *3 ".repeat(80);
    let links = format!("[x ~{{v}}][] {}\n", repeated.trim_end());
    check(&links, &links.replace("*3", "\\*3"));
    let tail = format!(" {{k=\"<i>\"}} {}\n", "<b>".repeat(1533));
    check(&("<a>".repeat(205) + &tail), &("\\<a>".repeat(205) + &tail));
}

#[test]
fn escaping_a_delimiter_can_expose_an_attribute_line() {
    check(
        &("x\n".to_owned() + &"{k=(*3}\n[y](u)\n".repeat(65)),
        &("x\n".to_owned() + &"\\{k=(\\*3}\n[y](u)\n".repeat(65)),
    );
    check("<a> <b>\n{#z}{._x_}", "\\<a> <b>\n{#z}{.\\_x_}\n");
}

#[test]
fn retrying_a_large_suffix_keeps_each_successful_tag() {
    let tail = format!(" {{k=\"<i>\"}} {}\n", "<b>".repeat(32_768));
    let input = format!("<a><a>{tail}");
    let expected = format!("\\<a>\\<a>{tail}");
    let carve = Carve::new();
    let options = FormatOptions::default();
    assert_eq!(carve.format(&input, &options).expect("format"), expected);
    assert_eq!(carve.format(&expected, &options).expect("again"), expected);
}

#[test]
fn newly_exposed_markers_share_their_round_with_other_chains() {
    check(
        "<a><b><c>\n{#z}{k=(*3}\n[y](u) *3\n[y](u) *3\n",
        "\\<a>\\<b><c>\n{#z}{k=(\\*3}\n[y](u) \\*3\n[y](u) \\*3\n",
    );
}

#[test]
fn joined_cells_use_the_physical_mark_offset() {
    check("| \\<u> | x |\n+ a | |\n", "| \\<u> | x |\n+ a | |\n");
    check("| <u> |\n+ a |\n", "| <u> |\n+ a |\n");
}

#[test]
fn pair_chains_and_other_rules_share_rounds() {
    check("_a _b _c ~{v}_{v}", "\\_a \\_b _c \\~{v}\\_{v}\n");
    check(
        "_a <a><b><c>\n{#z}{a _x_=v}",
        "\\_a \\<a>\\<b><c>\n{#z}{a \\_x_=v}\n",
    );
}

#[test]
fn repeated_extension_list_leaves_need_no_escapes() {
    let source = "- a:b\n- a<b\n".repeat(1024);
    let mut options = FormatOptions::default();
    options.extensions.push(
        "carve.fencedRender.mermaid"
            .parse()
            .expect("standard fence"),
    );
    assert_eq!(
        Carve::new().format(&source, &options).expect("format"),
        source
    );
}

#[test]
fn a_later_angle_cannot_hide_a_failed_intermediate_round() {
    check("<a> {k=<b><x:y>}", "\\<a> {k=<b><x:y>}\n");
    check("<a> {k=\"=x\"}=<b><c>", "\\<a> {k=\"=x\"}=\\<b><c>\n");
}

#[test]
fn separate_text_runs_share_the_delimiter_scan() {
    for count in [128, 512, 2048] {
        let line = "`x` *3 ".repeat(count);
        let source = line.trim_end().to_owned() + "\n";
        check(&source, &source.replace("*3", "\\*3"));
    }
}

#[test]
fn independent_attributes_do_not_interrupt_tag_chains() {
    let source = "p ".to_owned() + &"{a=<b>} ".repeat(80) + "z {v}\n";
    check(&source, &source.replace('<', "\\<"));
    let source = "{k=".to_owned() + &"<b>".repeat(80) + "}\n";
    check(&source, &source.replace('<', "\\<").replace('{', "\\{"));
}

#[test]
fn earlier_tags_can_share_the_same_closing_angle() {
    for count in [20, 64, 256] {
        let input = "<a ".repeat(count) + "<b>\n";
        check(&input, &input.replace('<', "\\<"));
    }
    check("<z> {k=\"<a \"} <b><c>", "\\<z> {k=\"<a \"} \\<b><c>\n");
    check("<a> {k=z{q<b><x:y>}", "\\<a> {k=z{q<b><x:y>}\n");
}

#[test]
fn highlight_transitions_follow_the_inline_text_run() {
    let source = "`{k=\"=x\"}`".to_owned() + &" =<b>".repeat(80) + "\n";
    check(&source, &source.replace('<', "\\<"));
    check(
        "<z> =x=<a><b> [y](u) {k=\"<i>\"}",
        "\\<z> \\=x=\\<a>\\<b> [y](u) {k=\"<i>\"}\n",
    );
}

#[test]
fn attribute_transitions_depend_on_the_exposed_inline() {
    let source = "p ".to_owned() + &"{a=<b><c>} ".repeat(80) + "z\n";
    check(&source, &source.replace('<', "\\<"));
    check(
        "<a> <b> {k=(*3<x:y>} [y](u) *3",
        "\\<a> <b> {k=(*3<x:y>} [y](u) \\*3\n",
    );
}

fn write_tree(source: &str) -> String {
    use carve::api::{TreeReadOptions, WriteOptions, decode_tree};
    let tree = decode_tree(source, &TreeReadOptions::default()).expect("decode");
    Carve::new()
        .write_with_diagnostics(&tree, &WriteOptions::default())
        .expect("write")
        .source
}

#[test]
fn reported_wrapper_losses_preserve_the_written_content() {
    let small = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"small_caps","children":[{"type":"text","value":"_x_ <b>"}]}]}]}"#;
    assert_eq!(write_tree(small), "\\_x_ \\<b>\n");
    let ruby = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"_x_"}],"annotation":[{"type":"text","value":"<b>"}]}]}]}]}"#;
    assert_eq!(write_tree(ruby), "\\_x_(\\<b>)\n");
}

#[test]
fn resolved_include_children_do_not_supply_written_marks() {
    let doc = r#"{"type":"document","astVersion":"3.0","children":[{"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight","children":[{"type":"list_item","children":[{"type":"include","path":"doc.crv","file":"doc.crv","children":[{"type":"paragraph","children":[{"type":"text","value":"_"}]}]}]},{"type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}]}"#;
    assert_eq!(write_tree(doc), "- {{ doc.crv }}\n- \\<b>\n");
}

#[test]
fn written_extension_occupies_its_positions_once() {
    let mut options = FormatOptions::default();
    options
        .extensions
        .push("carve.spoiler".parse().expect("spoiler"));
    let host = Carve::new();
    let expected = "A :spoiler[a/b] word \\<b>.\n";
    for input in ["A :spoiler[a/b] word <b>.", expected] {
        assert_eq!(host.format(input, &options).expect("format"), expected);
    }
}

#[test]
fn exposed_highlights_share_the_same_closer() {
    check(
        r#"<z> =x =y=<a><b><c> [y](u) {k="<i>"}"#,
        "\\<z> \\=x \\=y=\\<a>\\<b>\\<c> [y](u) {k=\"<i>\"}\n",
    );
}

#[test]
fn flattened_ruby_keeps_its_neighbors() {
    let ruby = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"foo"},{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"_x_"}],"annotation":[{"type":"text","value":"z"}]}]}]}]}"#;
    assert_eq!(write_tree(ruby), "foo_x_(z)\n");
}

#[test]
fn stored_inline_sources_do_not_supply_writable_marks() {
    let mut options = FormatOptions::default();
    options.extensions.push("carve.wiki".parse().expect("wiki"));
    let host = Carve::new();
    for target in ["Page|Label", "Page|a/b", "Page|a_b_"] {
        let input = format!("A :wiki[{target}] word <b>.\n");
        let expected = input.replace("<b>", "\\<b>");
        assert_eq!(host.format(&input, &options).expect("format"), expected);
        assert_eq!(host.format(&expected, &options).expect("again"), expected);
    }
}

#[test]
fn interacting_text_and_pair_rules_share_the_last_successful_round() {
    check(
        r#"<z> =a =a =<a> =x= <b> {k="<i>"}"#,
        "\\<z> \\=a \\=a \\=\\<a> =x= \\<b> {k=\"<i>\"}\n",
    );
    check(
        r#"~{v}~{v} _a _b _c end_ <a><b> {k="<i>"}"#,
        "\\~{v}\\~{v} \\_a \\_b _c end_ \\<a>\\<b> {k=\"<i>\"}\n",
    );
}

#[test]
fn shared_openers_before_a_late_closer_can_stay_batched() {
    check(
        &("=<a> ".repeat(80) + "x=<b>"),
        &(r"\=\<a> ".repeat(80) + "x=\\<b>\n"),
    );
}

#[test]
fn newly_eligible_openers_take_their_place_in_source_order() {
    check(
        r#"<z> =<a> =a =b =c end= <d> {k="<b>"}"#,
        "\\<z> \\=\\<a> \\=a \\=b =c end= \\<d> {k=\"<b>\"}\n",
    );
    for n in [20, 128] {
        let input = format!("<z> {}{}end=\n", "=a ".repeat(n), "=<b> ".repeat(n));
        let expected = format!("\\<z> {}{}end=\n", "\\=a ".repeat(n), "\\=\\<b> ".repeat(n));
        check(&input, &expected);
    }
}

#[test]
fn masked_suffix_preserves_the_tag_pattern_prefix() {
    check("<z><!<a <b>", "\\<z><!<a \\<b>\n");
}

#[test]
fn ambiguous_match_boundaries_use_the_full_prefix() {
    check(
        r#"<z> {k="<<!<a "} <b><c>"#,
        "\\<z> {k=\"<<!<a \"} \\<b><c>\n",
    );
    // The >= smart punctuation separates these text runs.
    check(
        "<z> =a.=<a>=a.=x= <b>",
        "\\<z> \\=a.=\\<a>=a.\\=x= \\<b>\n",
    );
}

#[test]
fn the_triggering_closer_ends_the_batch() {
    check("<z> =a .=<b> .=a .=<b>", "\\<z> \\=a .=\\<b> .=a .=\\<b>\n");
    check(
        &("x=<b> ".repeat(20) + "=a .=<b> .=x a="),
        &("x=\\<b> ".repeat(20) + "\\=a .\\=\\<b> .\\=x a=\n"),
    );
}

#[test]
fn malformed_attributes_in_code_do_not_participate_in_tag_rounds() {
    let code = format!("`{}x{}` ", "{a=".repeat(8192), " b".repeat(8192));
    check(
        &format!("{code}<a><b><c>"),
        &format!("{code}\\<a>\\<b>\\<c>\n"),
    );
}

#[test]
fn each_activated_closer_can_open_the_next_highlight() {
    for count in [16, 20, 128, 1024] {
        let input = format!("<z> {}tail\n", "=a .=<b> ".repeat(count));
        let expected = format!(
            "\\<z> {}\\=a .=\\<b> tail\n",
            "\\=a .\\=\\<b> ".repeat(count - 1)
        );
        check(&input, &expected);
        assert!(
            lint(&expected, &LintOptions::default())
                .expect("lint")
                .diagnostics
                .is_empty()
        );
    }
}

#[test]
fn newly_activated_pair_cannot_hide_a_failed_autolink_round() {
    check(
        "<z><a><b> {k=(=x<x:y>}\n<z> end=<a>",
        "\\<z>\\<a><b> {k=(=x<x:y>}\n\\<z> end=\\<a>\n",
    );
}

#[test]
fn shared_closer_reopens_in_the_same_round_as_the_next_tag() {
    for mark in ['_', '~'] {
        check(
            &format!(r#"<a><b><c> {mark}a {mark}b {{k=".{mark}."}} end{mark}"#),
            &format!("\\<a>\\<b><c> \\{mark}a \\{mark}b {{k=\".{mark}.\"}} end{mark}\n"),
        );
    }
}

#[test]
fn extension_losses_repair_the_written_fallback() {
    let doc = r#"{"type":"document","astVersion":"3.0","children":[{"type":"block_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"paragraph","children":[{"type":"text","value":"_x_ <b>"}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#;
    assert_eq!(write_tree(doc), "\\_x_ \\<b>\n");
    let doc = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"inline_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"text","value":"_x_ <b>"}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#;
    assert_eq!(write_tree(doc), "\\_x_ \\<b>\n");
    let doc = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"_"},{"type":"inline_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"text","value":"x_ <b>"}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#;
    assert_eq!(write_tree(doc), "\\_x_ \\<b>\n");
}

#[test]
fn surviving_double_closers_can_reject_the_next_tag_round() {
    check(
        r#"<a><b><c> ~~x~~. ~~x {k=".~~."} ~~x~~. ~~x~~"#,
        "\\<a>\\<b><c> \\~\\~x\\~\\~. \\~\\~x {k=\".~~.\"} \\~\\~x\\~\\~. \\~\\~x~~\n",
    );
}

#[test]
fn nested_attribute_protection_keeps_independent_tag_rounds_batched() {
    for n in [20, 128, 1024] {
        let input = format!("p {}\n", "{k=<b>{q=<x:y>}".repeat(n));
        check(&input, &input.replace('<', "\\<"));
    }
    let input = format!("p {}end\n", "{k=<b>{q=<x:y>} ".repeat(20));
    check(&input, &input.replace('<', "\\<"));
}

#[test]
fn double_tilde_requests_retire_single_closers() {
    check(
        "~a ~b.~.~~a~~.~.~a~~",
        "\\~a \\~b.\\~.\\~\\~a\\~\\~.\\~.\\~a~~\n",
    );
}

#[test]
fn independent_double_pair_transitions_share_one_schedule() {
    use std::fmt::Write;
    let mut input = "<i>".repeat(20);
    let mut expected = "\\<i>".repeat(20);
    for n in 2..=16 {
        write!(input, " `-` {}end~~ ~~", "~~a ".repeat(n)).expect("input text");
        write!(expected, " `-` {}end~~ ~~", "\\~\\~a ".repeat(n)).expect("expected text");
    }
    check(&input, &format!("{expected}\n"));
}

#[test]
fn stored_fence_ignores_the_inactive_fallback_body() {
    let doc = r#"{"type":"document","astVersion":"3.0","children":[{"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight","children":[{"type":"list_item","children":[{"type":"block_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"paragraph","children":[{"type":"text","value":"_"}]}],"source":{"form":"fence","name":"demo","body":"x\n"}}]},{"type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#;
    assert_eq!(write_tree(doc), "- ```demo\n  x\n  ```\n- \\<b>\n");
    let titled = doc.replace(r#""form":"fence""#, r#""form":"fence","title":"_""#);
    assert_eq!(
        write_tree(&titled),
        "- ```demo \"_\"\n  x\n  ```\n- \\<b>\n"
    );
}

#[test]
fn stored_block_bodies_do_not_supply_writable_marks() {
    let div = r#"{"type":"document","astVersion":"3.0","children":[{"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight","children":[{"type":"list_item","children":[{"type":"block_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"paragraph","children":[{"type":"text","value":"_"}]}],"source":{"form":"div","name":"demo","body":"a/b\n"}}]},{"type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#;
    assert_eq!(write_tree(div), "- ::: demo\n  a/b\n  :::\n- \\<b>\n");
    let leaf = r#"{"type":"document","astVersion":"3.0","children":[{"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight","children":[{"type":"list_item","children":[{"type":"block_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"paragraph","children":[{"type":"text","value":"_"}]}],"source":{"form":"leaf","name":"demo","body":"a/b"}}]},{"type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#;
    assert_eq!(write_tree(leaf), "- ::demo[a/b]\n- \\<b>\n");
}

#[test]
fn malformed_braces_do_not_hide_an_earlier_protecting_suffix() {
    for nested in ["{9", "{9{9{9", "{z=x{9", "<x:y>{z=x{9"] {
        let value = format!("{{k=<b>{{q=x{nested}<x:y>}} ");
        let input = format!("p {}end\n", value.repeat(128));
        check(&input, &input.replace('<', "\\<"));
    }
}

#[test]
fn a_later_pair_cannot_hide_braced_markup_from_a_failed_round() {
    check("<z> _a _b {k=<b>{_.x_}", "\\<z> \\_a _b {k=<b>{_.x_}\n");
}

#[test]
fn lint_repairs_keep_the_settled_adjacent_code_loss() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"_x_ <b> "},{"type":"code","value":"a"},{"type":"code","value":"b"}]}]}"#;
    assert_eq!(write_tree(input), "\\_x_ \\<b> `ab`\n");
}

#[test]
fn matching_outer_braces_can_stop_a_pair_round() {
    check(
        "p _a _b _c {_=(*3_} [x](u) *3",
        "p \\_a _b _c {_=(*3_} [x](u) \\*3\n",
    );
}

#[test]
fn unmatched_braces_do_not_split_independent_chains() {
    let input = format!("p {}end\n", "{k=<b>{=<c>x=.} ".repeat(128));
    check(
        &input,
        &format!("p {}end\n", "{k=\\<b>{\\=\\<c>x=.} ".repeat(128)),
    );
}

#[test]
fn image_description_is_omitted_from_source_alignment() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"image","src":"u","alt":"x","longDescription":[{"type":"paragraph","children":[{"type":"text","value":"_"}]}]},{"type":"text","value":" <b>"}]}]}"#;
    assert_eq!(write_tree(input), "![x](u) \\<b>\n");
}

#[test]
fn title_escapes_follow_the_flattened_inline_spelling() {
    for input in [
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"code_block","syntax":"r","title":[{"type":"strong","children":[{"type":"text","value":"abc"}]},{"type":"text","value":" _x_"}],"value":"x\n"}]}"#,
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"code_block","syntax":"r","title":[{"type":"strong","children":[{"type":"text","value":"abc _x_"}]}],"value":"x\n"}]}"#,
    ] {
        assert_eq!(write_tree(input), "```r \"abc \\_x_\"\nx\n```\n");
    }
}

#[test]
fn written_containers_keep_their_slot_after_a_field_loss() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"div","groupLabel":"a]","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}"#;
    assert_eq!(write_tree(input), ":::\n\\<b>\n:::\n");
}

#[test]
fn flattened_titles_use_one_context_and_keep_opaque_positions() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"code_block","syntax":"r","title":[{"type":"code","value":"/"},{"type":"text","value":" _x_"}],"value":"x\n"}]}"#;
    assert_eq!(write_tree(input), "```r \"/ \\_x_\"\nx\n```\n");
    let joined = r#"{"type":"document","astVersion":"3.0","children":[{"type":"code_block","syntax":"r","title":[{"type":"text","value":"foo"},{"type":"strong","children":[{"type":"text","value":"_x_"}]}],"value":"x\n"}]}"#;
    assert_eq!(write_tree(joined), "```r \"foo_x_\"\nx\n```\n");
}

#[test]
fn a_joined_brace_mark_cannot_interrupt_a_batch() {
    let input: Vec<_> = (1..=32)
        .map(|n| format!("{}{{k=<b>{{_\u{301}._}} end_", "_a ".repeat(n)))
        .collect();
    let source = input.join(" `-` ") + "\n";
    let expected = source
        .replace("_a ", "\\_a ")
        .replace("<b>", "\\<b>")
        .replace("._}", ".\\_}");
    check(&source, &expected);
}

#[test]
fn an_empty_or_overlapping_braced_pair_cannot_interrupt_a_batch() {
    for fragment in [
        "{_}",
        "{__}",
        "{_.{__}",
        "{_.{_}",
        "{_.{_.{__}",
        "{_.{_.{_}",
        "{_.{q=x{__x_}",
        "{_.{y=x{q=x{__x_}",
    ] {
        let input: Vec<_> = (1..=32)
            .map(|n| format!("{}{{k=<b>{fragment} end_", "_a ".repeat(n)))
            .collect();
        let source = input.join(" `-` ") + "\n";
        let expected = source
            .replace("_a ", "\\_a ")
            .replace("<b>", "\\<b>")
            .replace("{_.", "{\\_.")
            .replace("{_}", "{\\_}");
        check(&source, &expected);
    }
}

#[test]
fn omitted_fence_titles_cannot_take_a_later_paragraphs_marks() {
    let input = r#"{"type":"document","astVersion":"3.0","children":[{"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight","children":[{"type":"list_item","children":[{"type":"code_block","title":[{"type":"code","value":"/`"}],"value":"x\n"}]},{"type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}]}"#;
    let newline = r#"{"type":"document","astVersion":"3.0","children":[{"type":"list","marker":{"kind":"bullet","char":"-"},"spacing":"tight","children":[{"type":"list_item","children":[{"type":"code_block","title":[{"type":"text","value":"/"},{"type":"soft_break"}],"value":"x\n"}]},{"type":"list_item","children":[{"type":"paragraph","children":[{"type":"text","value":"<b>"}]}]}]}]}"#;
    for doc in [input, newline] {
        assert_eq!(write_tree(doc), "- ```\n  x\n  ```\n- \\<b>\n");
    }
}

#[test]
fn the_reader_depth_cap_decides_which_braced_opener_can_close() {
    for n in [197, 198, 199, 200, 201, 220] {
        let middle = "{+.".repeat(n);
        let input = format!("<z> _a _b {{k=<b>{{_.{middle}{{__}} end_\n");
        let expected = if n < 199 {
            format!("\\<z> \\_a \\_b {{k=\\<b>{{\\_.{middle}{{__}} end_\n")
        } else {
            format!("\\<z> \\_a _b {{k=<b>{{_.{middle}{{__}} end_\n")
        };
        check(&input, &expected);
    }
}

#[test]
fn preceding_openers_keep_their_depth_and_their_closer() {
    for between in [" ", " p {x=y} "] {
        let input = format!("<z> _a _b {{_.{between}{{k=<b>x_}}\n");
        check(&input, &format!("\\<z> \\_a _b {{_.{between}{{k=<b>x_}}\n"));
    }
    let middle = "{+.".repeat(198);
    let input = format!("<z> {{+. _a _b {{k=<b>{{_.{middle}{{__}} end_\n");
    check(
        &input,
        &format!("\\<z> {{+. \\_a _b {{k=<b>{{_.{middle}{{__}} end_\n"),
    );
}

#[test]
fn each_list_item_starts_with_an_empty_delimiter_stack() {
    let first = format!("- p {}\n", "{+.".repeat(200));
    check(
        &format!("{first}- <z> _a _b {{k=<b>{{_.x_}}"),
        &format!("{first}- \\<z> \\_a _b {{k=<b>{{_.x_}}\n"),
    );
}

#[test]
fn a_newly_visible_closer_uses_the_openers_left_in_its_round() {
    check(
        "<z> _a _b _c {_. end_ `-` _a _b {k=<b>{_.x+} end_ `-` {q=<c>x_}",
        "\\<z> \\_a \\_b _c {_. end_ `-` \\_a \\_b {k=\\<b>{_.x+} end_ `-` {q=<c>x_}\n",
    );
}

#[test]
fn an_exposed_opener_can_close_beyond_its_attribute() {
    check(
        "<z> _a _b {k=<b>{_.x+} end_}",
        "\\<z> \\_a _b {k=<b>{_.x+} end_}\n",
    );
}

#[test]
fn masked_and_multibyte_prefixes_keep_the_tag_offset() {
    let code = format!("`{}`", "{a=λ".repeat(8192));
    let input = format!("> {code} π <a> {code} <b>");
    let expected = format!("> {code} π \\<a> {code} \\<b>\n");
    check(&input, &expected);
    let diagnostics = lint(&input, &LintOptions::default()).expect("tag lint");
    let tag = diagnostics
        .diagnostics
        .iter()
        .find(|d| d.code.as_str() == "bare-html-tag")
        .expect("tag");
    let at = input.find("<a>").expect("first tag");
    assert_eq!(tag.range.expect("position").start_offset, at);
}

#[test]
fn staggered_attributes_without_matching_closers_keep_their_escape_chains() {
    let count = 1024;
    let input = format!(
        "{}end_ `-` {}z\n",
        "_a ".repeat(count),
        "{k=<b>{+.xx} ".repeat(count)
    );
    let expected = input.replace("_a ", "\\_a ").replace("<b>", "\\<b>");
    check(&input, &expected);
}

#[test]
fn each_joined_cell_fragment_has_an_independent_delimiter_stack() {
    check(
        "| <z> _a _b {k=<b>{_.x_} | x |\n+ a | |\n",
        "| \\<z> \\_a _b {k=<b>{_.x_} | x |\n+ a | |\n",
    );
    check(
        "| <z> _a _b {k=<b>{_.x+} | x |\n+ end_} | |\n",
        "| \\<z> \\_a \\_b {k=\\<b>{\\_.x+} | x |\n+ end_} | |\n",
    );
}

#[test]
fn opaque_closers_do_not_require_a_read_for_every_tag() {
    let count = 1024;
    let input = format!(
        "{}{{_. end_ `x_}}` {}z\n",
        "_a ".repeat(count),
        "{k=<b>{+.xx} ".repeat(count)
    );
    let expected = input
        .replace("_a ", "\\_a ")
        .replace("{_.", "{\\_.")
        .replace("<b>", "\\<b>");
    check(&input, &expected);
}

#[test]
fn bracketed_closers_do_not_consume_the_outer_repair_budget() {
    for atom in ["[x_}](u)", "[x_}]{.y}"] {
        let count = 1300;
        let input = format!(
            "{}{{_. end_ {atom} {}z\n",
            "_a ".repeat(count),
            "{k=<b>{+.xx} ".repeat(count)
        );
        let expected = input
            .replace("_a ", "\\_a ")
            .replace("{_.", "{\\_.")
            .replace("<b>", "\\<b>");
        check(&input, &expected);
    }
}

#[test]
fn a_pair_alone_can_expose_markup_in_a_joined_fragment() {
    check(
        "| _a {k=x _b={_.x_} | x |\n+ a | |\n",
        "| \\_a {k=x _b={_.x_} | x |\n+ a | |\n",
    );
}

#[test]
fn an_intact_attribute_cannot_close_a_run_of_exposed_openers() {
    let count = 1300;
    let input = format!(
        "{}{{_. end_ {}{{q=x_}} z\n",
        "_a ".repeat(count),
        "{k=<b>{+.xx} ".repeat(count)
    );
    let expected = input
        .replace("_a ", "\\_a ")
        .replace("{_.", "{\\_.")
        .replace("<b>", "\\<b>");
    check(&input, &expected);
}

#[test]
fn a_comparison_before_the_run_opens_no_highlight() {
    for glyph in [">=", "<=", "!="] {
        check(
            &format!("x {glyph}x =y= z\n"),
            &format!("x {glyph}x \\=y= z\n"),
        );
        check(
            &format!("<z> {glyph}x =y=<a> =b= z\n"),
            &format!("\\<z> {glyph}x \\=y=\\<a> \\=b= z\n"),
        );
    }
}

#[test]
fn long_tag_chains_escape_the_final_highlight() {
    for count in [32, 40, 256] {
        for (tail, written) in [
            ("x =a=", "x \\=a="),
            ("x =a= <b>", "x \\=a= \\<b>"),
            ("x =a={.c}", "x =a\\={.c}"),
            ("x =a= {.c}", "x \\=a= {.c}"),
        ] {
            check(
                &format!("{}{tail}\n", "=<b> =x =y=<a> ".repeat(count)),
                &format!("{}{written}\n", "\\=\\<b> \\=x \\=y=\\<a> ".repeat(count)),
            );
        }
    }
}
