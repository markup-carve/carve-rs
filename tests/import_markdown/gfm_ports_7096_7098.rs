//! 0.1 importer assertions ported from JavaScript tests
//! `a-markdown-comment-that-ends-a-list-keeps-the-lists-apart.test.ts` and
//! `a-markdown-import-uses-writer-spelling-for-inline-and-container-cases.test.ts`.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions};

fn imported(source: &str) -> String {
    Carve::new()
        .import_from(
            source,
            ImportFormat::Gfm,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .unwrap()
        .source
}

#[test]
fn a_comment_between_lists_is_native_and_invisible() {
    assert_eq!(
        imported("- a\n<!-- c -->\n- b\n"),
        "- a\n\n  %% c\n\n\n\n- b\n"
    );
}

#[test]
fn a_blank_line_keeps_the_canonical_list_comment() {
    assert_eq!(imported("- a\n\n<!-- c -->\n"), "- a\n\n  %% c\n");
}

#[test]
fn known_inline_tags_map_to_native_emphasis() {
    assert_eq!(imported("foo \\A <b>hi</b>\n"), "foo \\A *hi*\n");
    assert_eq!(imported("<u>z</u>/y/\n"), "{_z_}\\/y/\n");
    assert_eq!(
        imported("<b>bold <i>and italic</i></b>\n"),
        "*bold /and italic/*\n"
    );
    assert_eq!(imported("<B>big</b>\n"), "*big*\n");
    assert!(imported("<b>open only\n").contains("{=html}"));
}

#[test]
fn comment_family_1000_variants() {
    for i in 0..1000 {
        let input = match i % 4 {
            0 => format!("- a{i}\n<!-- c{i} -->\n- b{i}\n"),
            1 => format!("> - a{i}\n>\n> <!-- c{i} -->\n>\n> - b{i}\n"),
            2 => format!("before{i}\n\n<!-- c{i} -->\n\nafter{i}\n"),
            _ => format!("- x{i}\n  - a{i}\n\n  <!-- c{i} -->\n\n  - b{i}\n"),
        };
        let output = imported(&input);
        assert!(
            output.contains(&format!("%% c{i}")),
            "{input:?}: {output:?}"
        );
        assert!(!output.contains("```=html"), "{input:?}: {output:?}");
    }
}

#[test]
fn semantic_tag_family_1000_variants() {
    for i in 0..1000 {
        let (tag, marker) = match i % 4 {
            0 => ("b", '*'),
            1 => ("strong", '*'),
            2 => ("i", '/'),
            _ => ("em", '/'),
        };
        let input = format!("prefix{i} <{tag}>word{i}</{tag}> suffix{i}\n");
        let output = imported(&input);
        assert!(
            output.contains(&format!("{marker}word{i}{marker}")),
            "{input:?}: {output:?}"
        );
        assert!(!output.contains("{=html}"), "{input:?}: {output:?}");
    }
}

#[test]
fn comment_spanning_lines_stays_a_block_comment() {
    assert_eq!(imported("<!--\nmulti\n-->\n"), "%%%\nmulti\n%%%\n");
    assert_eq!(imported("<!-- one -->\n"), "%% one\n");
    assert_eq!(imported("<!--\n  a\n  b\n-->\n"), "%%%\na\n  b\n%%%\n");
}
