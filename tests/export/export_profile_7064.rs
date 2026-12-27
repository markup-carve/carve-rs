//! Ports carve-rs 0.1.14 `tests/profiles.rs::applies_to_non_html_renderers_too`.

use crate::cli_stdin::WriteStdin;
use carve::api::{self, ParseOptions};
use carve::export::{self, ExportOptions};
use carve::options::Profile;
use std::process::{Command, Stdio};

#[test]
fn profile_degrades_the_resolved_export_view() {
    let tree = api::parse("![a](x.png)\n", &ParseOptions::default()).unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let plain = export::to_plain_text(&tree, &minimal).unwrap();
    assert_eq!(plain.output, "[img: a]\n");
    assert_eq!(plain.diagnostics.len(), 1);
    assert_eq!(plain.diagnostics[0].code, "profile-construct-degraded");
    assert_eq!(
        plain.diagnostics[0].path.as_deref(),
        Some("/children/0/children/0")
    );
    assert_eq!(
        export::to_ansi(&tree, &minimal).unwrap().output,
        "[img: a]\n"
    );
    assert_eq!(
        export::to_plain_text(&tree, &ExportOptions::default())
            .unwrap()
            .output,
        "a\n"
    );
    assert_eq!(
        api::Carve::new()
            .write_to("plain", &tree, &minimal)
            .unwrap()
            .output,
        "[img: a]\n"
    );
    // The same 0.1 assertion also pins a degraded heading in Markdown.
    let heading = api::parse("= Title\n", &ParseOptions::default()).unwrap();
    assert!(
        export::to_markdown(&heading, &{
            let mut value = ExportOptions::default();
            value.profile = Profile::Comment;
            value
        })
        .unwrap()
        .output
        .contains("# Title")
    );
}

#[test]
fn degraded_leaf_text_and_caption_remain_visible() {
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let autolink = api::parse("<https://example.com>\n", &ParseOptions::default()).unwrap();
    assert_eq!(
        export::to_plain_text(&autolink, &minimal).unwrap().output,
        "https://example.com\n"
    );
    let captioned = api::parse("![p](p.png)\n^ Figure #: q\n", &ParseOptions::default()).unwrap();
    let text = export::to_plain_text(&captioned, &minimal).unwrap().output;
    assert!(text.contains("[img: p]"), "{text}");
    assert!(text.contains("Figure 1: q"), "{text}");
    let losses = export::to_plain_text(&captioned, &minimal)
        .unwrap()
        .diagnostics;
    assert!(
        losses
            .iter()
            .any(|entry| entry.message.contains("does not allow: figure"))
    );
}

#[test]
fn degraded_smart_punctuation_uses_source_when_requested() {
    let tree = api::parse("a --- b\n", &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value.smart_typography = false;
        value
    };
    assert_eq!(
        export::to_plain_text(&tree, &options).unwrap().output,
        "a --- b\n"
    );
}

#[test]
fn a_degraded_footnote_reference_does_not_export_its_definition() {
    let tree = api::parse("x[^n]\n\n[^n]: ![a](x.png)\n", &ParseOptions::default()).unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let text = export::to_plain_text(&tree, &minimal).unwrap().output;
    assert_eq!(text, "x[^n]\n");
}

#[test]
fn disallowed_reference_definitions_do_not_export() {
    let tree = api::parse("[a]: https://example.com\n", &ParseOptions::default()).unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let written = export::to_plain_text(&tree, &minimal).unwrap();
    assert_eq!(written.output, "\n");
    assert_eq!(written.diagnostics.len(), 1);
    assert_eq!(written.diagnostics[0].code, "profile-construct-degraded");
}

#[test]
fn degraded_ruby_keeps_base_and_annotation() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"ruby","pairs":[{"type":"ruby_pair","base":[{"type":"text","value":"漢"}],"annotation":[{"type":"text","value":"kan"}]}]}]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(
        export::to_plain_text(&tree, &minimal).unwrap().output,
        "漢(kan)\n"
    );
}

#[test]
fn degraded_block_extension_keeps_its_fallback() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"block_extension","name":"org.x.box","version":"1","children":[],"fallback":[{"type":"paragraph","children":[{"type":"text","value":"Fallback"}]}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(
        export::to_plain_text(&tree, &minimal).unwrap().output,
        "Fallback\n"
    );
}

#[test]
fn five_hundred_image_contexts_degrade_in_each_text_export() {
    let mut checked = 0;
    for container in 0..5 {
        for alt in 0..10 {
            for sibling in 0..10 {
                let image = format!("![a{alt}](x.png)");
                let content = format!("p{sibling} {image} z{sibling}");
                let source = match container {
                    0 => format!("{content}\n"),
                    1 => format!("> {content}\n"),
                    2 => format!("- {content}\n"),
                    3 => format!("::: note\n{content}\n:::\n"),
                    _ => format!("- parent\n  - {content}\n"),
                };
                let tree = api::parse(&source, &ParseOptions::default()).unwrap();
                let options = {
                    let mut value = ExportOptions::default();
                    value.profile = Profile::Minimal;
                    value.use_colors = Some(false);
                    value
                };
                let expected = format!("[img: a{alt}]");
                let plain = export::to_plain_text(&tree, &{
                    let mut value = options.clone();
                    value.use_colors = None;
                    value
                })
                .unwrap();
                let ansi = export::to_ansi(&tree, &options).unwrap();
                assert!(
                    plain.output.contains(&expected),
                    "{source}: {}",
                    plain.output
                );
                assert!(ansi.output.contains(&expected), "{source}: {}", ansi.output);
                assert!(
                    plain
                        .diagnostics
                        .iter()
                        .any(|diagnostic| diagnostic.code == "profile-construct-degraded"),
                    "{source}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 500);
}

#[test]
fn colorless_ansi_preserves_terminal_layout() {
    let tree = api::parse("= Title\n\nSee </#Title>.\n", &ParseOptions::default()).unwrap();
    let colored = export::to_ansi(&tree, &ExportOptions::default())
        .unwrap()
        .output;
    let colorless = export::to_ansi(&tree, &{
        let mut value = ExportOptions::default();
        value.use_colors = Some(false);
        value
    })
    .unwrap()
    .output;
    assert_eq!(colorless, "Title\n═════\n\nSee Title.\n");
    assert!(colored.contains("\x1b["));
    assert!(!colorless.contains("\x1b["));
    assert!(
        export::to_plain_text(&tree, &{
            let mut value = ExportOptions::default();
            value.use_colors = Some(false);
            value
        })
        .is_err()
    );
}

fn cli(args: &[&str], input: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_carve"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all_or_broken_pipe(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn cli_passes_profile_and_color_options() {
    let plain = cli(
        &["render", "--to", "plain", "--profile", "minimal"],
        "![a](x.png)\n",
    );
    assert!(plain.status.success());
    assert_eq!(plain.stdout, b"[img: a]\n");
    let ansi = cli(
        &["render", "--to", "ansi", "--no-color"],
        "= Title\n\nSee </#Title>.\n",
    );
    assert!(ansi.status.success());
    assert_eq!(ansi.stdout, "Title\n═════\n\nSee Title.\n".as_bytes());
}

fn exported(source: &str, profile: Profile) -> [String; 3] {
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.profile = profile;
        value.smart_typography = false;
        value
    };
    [
        export::to_markdown(&tree, &options).unwrap().output,
        export::to_plain_text(&tree, &options).unwrap().output,
        export::to_ansi(&tree, &options).unwrap().output,
    ]
}

#[test]
fn degraded_table_keeps_cell_text_with_a_break_per_row() {
    let [markdown, plain, _] = exported("| a --- b | *c* |\n| d | e |\n", Profile::Minimal);
    assert_eq!(markdown, "a --- b | c\\\nd | e\n");
    assert_eq!(plain, "a --- b | c\nd | e\n");
}

#[test]
fn note_reference_in_a_degraded_block_leaves_no_text() {
    let [_, plain, _] = exported("> x[^n]\n", Profile::Minimal);
    assert_eq!(plain, "> x\n");
    let [_, plain, _] = exported("= x[^n]\n\n[^n]: d\n", Profile::Comment);
    assert_eq!(plain, "# x\n");
}

#[test]
fn a_profile_keeps_a_note_that_lost_no_reference() {
    for source in [
        "x\n\n[^n]: note x\n",
        "x\n\n[^a]: one [^b]\n[^b]: two\n",
        "x\n\n[^a]: one [^b]\n[^b]: two [^a]\n",
        "x[^a]\n\n[^a]: one\n[^b]: two\n",
    ] {
        let written = exported(source, Profile::Article);
        assert_eq!(written[0], source);
        assert_eq!(written, exported(source, Profile::Full));
    }
    let [_, plain, _] = exported("x\n\n[^n]: note x\n", Profile::Comment);
    assert_eq!(plain, "x\n");
}

#[test]
fn a_kept_note_reports_what_the_profile_degrades_in_it() {
    let tree = api::parse("x\n\n[^n]: a `<b>`{=html}\n", &ParseOptions::default()).unwrap();
    let article = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Article;
        value
    };
    let plain = export::to_plain_text(&tree, &article).unwrap();
    assert_eq!(plain.output, "x\n\n[^n]: a <b>\n");
    let paths: Vec<_> = plain
        .diagnostics
        .iter()
        .map(|entry| entry.path.as_deref())
        .collect();
    assert_eq!(paths, [Some("/children/1/children/0/children/1")]);
}

/// No export writes a named slot of an extension, so a reference there neither keeps a note nor drops it.
#[test]
fn a_profile_keeps_a_note_that_only_a_slot_refers_to() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","extensions":[{"name":"x.y","version":"1.0.0","required":false,"slots":["s"]}],"children":[{"type":"block_extension","name":"x.y","version":"1.0.0","children":[],"slots":{"s":[{"type":"paragraph","children":[{"type":"footnote_ref","key":"a","namespace":"footnote"}]}]},"fallback":[{"type":"paragraph","children":[{"type":"text","value":"fb"}]}]},{"type":"footnote","key":"a","namespace":"footnote","children":[{"type":"paragraph","children":[{"type":"text","value":"note a"}]}]}]}"#,
        &api::TreeReadOptions::default(),
    )
    .unwrap();
    let article = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Article;
        value
    };
    assert_eq!(
        export::to_markdown(&tree, &article).unwrap().output,
        "fb\n\n[^a]: note a\n"
    );
}

#[test]
fn comment_profile_writes_a_denied_link_as_its_text() {
    let source = "[a --- b](javascript:foo)\n";
    let [markdown, plain, ansi] = exported(source, Profile::Comment);
    assert_eq!(markdown, "a --- b\n");
    assert_eq!(plain, "a --- b\n");
    assert_eq!(ansi, "a --- b\n");
    let tree = api::parse(source, &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Comment;
        value
    };
    let result = export::to_plain_text(&tree, &options).unwrap();
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "destination-denied")
    );
}

#[test]
fn extension_declarations_are_not_filtered_as_nodes() {
    let tree = api::decode_tree(
        r#"{"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":[{"type":"text","value":"a"}]}],"extensions":[{"name":"org.x.box","version":"1","required":false,"slots":[]}]}"#,
&api::TreeReadOptions::default(),
    )
    .unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    let result = export::to_plain_text(&tree, &minimal).unwrap();
    assert_eq!(result.output, "a\n");
    assert!(result.diagnostics.is_empty());
}

#[test]
fn degraded_paths_carry_multi_digit_indexes() {
    let mut source = "p\n\n".repeat(120);
    source.push_str("x ![a](x.png)\n");
    let tree = api::parse(&source, &ParseOptions::default()).unwrap();
    let comment = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Comment;
        value
    };
    let plain = export::to_plain_text(&tree, &comment).unwrap();
    let paths: Vec<_> = plain
        .diagnostics
        .iter()
        .filter_map(|d| d.path.as_deref())
        .collect();
    assert_eq!(paths, ["/children/120/children/1"]);
}

#[test]
fn breaks_in_degraded_inline_text_are_spaces() {
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    for source in ["[a\nb](https://x.org) c\n", "x [a\\\nb](https://x.org) c\n"] {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        let plain = export::to_plain_text(&tree, &minimal).unwrap();
        assert!(
            plain.output.ends_with("a b c\n"),
            "{source:?}: {:?}",
            plain.output
        );
    }
}

#[test]
fn exporter_diagnostics_keep_source_paths_after_a_dropped_sibling() {
    let tree = api::parse(
        "[r]: https://a.org\n\n[x](javascript:foo)\n",
        &ParseOptions::default(),
    )
    .unwrap();
    let comment = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Comment;
        value
    };
    for result in [
        export::to_plain_text(&tree, &comment).unwrap(),
        export::to_markdown(&tree, &comment).unwrap(),
    ] {
        let paths: Vec<_> = result
            .diagnostics
            .iter()
            .map(|d| (d.code.as_str(), d.path.as_deref()))
            .collect();
        assert_eq!(
            paths,
            [
                ("profile-construct-degraded", Some("/children/0")),
                ("destination-denied", Some("/children/1/children/0")),
            ]
        );
    }
}

#[test]
fn degraded_line_block_is_one_paragraph() {
    let tree = api::parse("::: |\na\nb\n:::\n", &ParseOptions::default()).unwrap();
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    assert_eq!(
        export::to_plain_text(&tree, &minimal).unwrap().output,
        "a b\n"
    );
    assert_eq!(
        export::to_markdown(&tree, &minimal).unwrap().output,
        "a b\n"
    );
}

#[test]
fn degraded_quote_and_list_item_without_text_leave_nothing() {
    let minimal = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value
    };
    for (source, plain) in [
        ("> [^n]\n", "\n"),
        ("x\n\n> [^n]\n\n[^n]: note\n", "x\n"),
        ("> - a\n> - [^n]\n", "> - a\n"),
    ] {
        let tree = api::parse(source, &ParseOptions::default()).unwrap();
        assert_eq!(
            export::to_plain_text(&tree, &minimal).unwrap().output,
            plain,
            "{source:?}"
        );
    }
}

#[test]
fn degraded_text_uses_the_custom_quote_glyphs() {
    let tree = api::parse("= \"a\"\n", &ParseOptions::default()).unwrap();
    let options = {
        let mut value = ExportOptions::default();
        value.profile = Profile::Minimal;
        value.quote_glyphs = Some(carve::api::extensions::QuoteGlyphs::new("«", "»", "‹", "›"));
        value
    };
    assert_eq!(
        export::to_plain_text(&tree, &options).unwrap().output,
        "# «a»\n"
    );
}
