//! Djot import: a reference naming a heading points at the heading's native id
//! (carve#7221, carve-rs#5164); empty code (carve-rs#5218) and an empty image
//! destination (carve-rs#5221) follow carve-js.

use carve::api::{Carve, ImportFormat, ImportOptions, LossOptions, Options};

fn import(source: &str) -> (String, Vec<String>) {
    let imported = Carve::new()
        .import_from(
            source,
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    let codes = imported
        .diagnostics
        .iter()
        .map(|d| d.code.to_string())
        .collect();
    (imported.source, codes)
}

fn render(source: &str) -> String {
    Carve::new()
        .render(source, &Options::default())
        .expect("the written source renders")
}

#[test]
fn empty_heading_has_no_generated_authored_id_5569() {
    let imported = Carve::new()
        .import_from(
            "#\n\n##\n",
            ImportFormat::Djot,
            &ImportOptions::default(),
            &LossOptions::default(),
        )
        .expect("Djot import succeeds");
    let tree: serde_json::Value = serde_json::from_str(&carve::api::encode_tree_with(
        &imported.tree,
        carve::api::EncodeOptions::default(),
    ))
    .expect("encoded tree");
    let headings = tree["children"].as_array().expect("document children");
    assert_eq!(headings.len(), 2);
    for heading in headings {
        assert!(heading.get("attrs").is_none(), "{heading:?}");
    }
}

#[test]
fn collision_suffix_follows_native_allocation_7221() {
    let (source, _) = import("# A b\0\n\n# A-b\0\n\n[A-b\0][]");
    assert_eq!(
        source,
        "= A b\u{FFFD}\n\n= A-b\u{FFFD}\n\n[A-b\u{FFFD}](#A-b\u{FFFD}-2)\n"
    );
    assert!(render(&source).contains("<a href=\"#A-b\u{FFFD}-2\">"));
}

#[test]
fn nul_replacement_keeps_the_selected_heading_7221() {
    let (source, _) = import("# a\u{FFFD}b\n\n# a\0b\n\n[a\0b][]");
    assert_eq!(
        source,
        "= a\u{FFFD}b\n\n= a\u{FFFD}b\n\n[a\u{FFFD}b](#a\u{FFFD}b-2)\n"
    );
}

#[test]
fn authored_id_on_a_quote_before_the_heading_5164() {
    let (source, _) = import("> {#x}\n# H\0x\n\n[H\0x][]");
    // carve#7402: the quote closes before the heading, so `{#x}` is dropped.
    assert_eq!(source, ">\n\n= H\u{FFFD}x\n\n[H\u{FFFD}x](#H\u{FFFD}x)\n");
}

#[test]
fn authored_id_on_the_list_around_the_heading_5164() {
    let (source, _) = import("{#x}\n- # H\0x\n\n[H\0x][]");
    assert_eq!(
        source,
        "{#x}\n- = H\u{FFFD}x\n\n[H\u{FFFD}x](#H\u{FFFD}x)\n"
    );
    assert!(render(&source).contains("<a href=\"#H\u{FFFD}x\">"));
}

#[test]
fn punctuation_takes_the_native_slug_5164() {
    let (source, _) = import("# A(b)\0\n\n[A(b)\0][]");
    assert_eq!(source, "= A(b)\u{FFFD}\n\n[A(b)\u{FFFD}](#A-b-\u{FFFD})\n");
    assert!(render(&source).contains("<a href=\"#A-b-\u{FFFD}\">"));
}

#[test]
fn image_heading_references_use_djot_delimiters_5241() {
    let (source, _) = import("![A(b)][]\n\n# A(b)\n");
    assert_eq!(source, "![A(b)](#A-b)\n\n= A(b)\n");

    let (source, _) = import("# a:b\n\n![a:b][]\n");
    assert_eq!(source, "= a:b\n\n![a:b](#a:b)\n");

    let (source, _) = import("# A'b\n\n![A'b][]\n");
    assert_eq!(source, "= A’b\n\n![A'b](#A'b)\n");

    let (source, _) = import("# \"A\"\n\n![A][]\n");
    assert_eq!(source, "= “A”\n\n![A](#A)\n");

    let (source, _) = import("# A\u{FEFF}B\n\n![A\u{FEFF}B][]\n");
    assert_eq!(source, "= A\u{FEFF}B\n\n![A\u{FEFF}B](#A-B)\n");

    let (source, _) = import("# A\u{0085}B\n\n![A\u{0085}B][]\n");
    assert_eq!(source, "= A\u{0085}B\n\n![A\u{0085}B](#A\u{0085}B)\n");

    let (source, _) = import("# A\"B\n\n![A\"B][]\n");
    assert_eq!(source, "= A“B\n\n![A\"B](#A%22B)\n");

    let (source, _) = import("# A{\"B\n\n![A\"B][]\n");
    assert_eq!(source, "= A“B\n\n![A\"B](#A%22B)\n");

    let (source, _) = import("# A{'B\n\n![A'B][]\n");
    assert_eq!(source, "= A‘B\n\n![A'B](#A'B)\n");

    let (source, _) = import("# A(\n B\n\n![A( B][]\n");
    assert_eq!(source, "= A(\n  B\n\n![A( B](#A-B)\n");

    let (source, _) = import("![A...B][]\n\n# A...B\n");
    assert_eq!(source, "![A...B](#A-B)\n\n= A…B\n");

    let (source, _) = import("![A--B][]\n\n# A--B\n");
    assert_eq!(source, "![A--B](#A--B)\n\n= A–B\n");

    let (source, _) = import("![A---B][]\n\n# A---B\n");
    assert_eq!(source, "![A---B](#A---B)\n\n= A—B\n");
}

#[test]
fn explicit_links_and_images_keep_their_destination() {
    let (source, _) = import("# A b\0\n\n> # A-b\0\n>\n> [A-b\0][]\n\n[x](#A-b\0-1)\n\n![A-b\0][]");
    assert!(
        source.contains("> [A-b\u{FFFD}](#A-b\u{FFFD}-2)"),
        "{source}"
    );
    assert!(source.contains("[x](#A-b\u{FFFD}-1)"), "{source}");
    assert!(
        source.contains("![A-b\u{FFFD}](#A-b\u{FFFD}-1)"),
        "{source}"
    );
}

#[test]
fn an_authored_id_reserves_the_generated_slug() {
    let (source, _) = import("{#A-b\u{FFFD}}\npara\n\n# A b\0\n\n[A b\0][]");
    assert!(source.contains("[A b\u{FFFD}](#A-b\u{FFFD}-2)"), "{source}");
}

#[test]
fn a_caption_reference_is_restored_and_no_marker_leaks() {
    let (source, _) = import("# A b\0\n\n| x |\n|---|\n| y |\n^ [A b\0][]");
    assert!(source.contains("^ [A b\u{FFFD}](#A-b\u{FFFD})"), "{source}");
    assert!(!source.contains("carve-djot-heading-ref"), "{source}");
}

#[test]
fn duplicate_heading_text_selects_the_first_heading() {
    let (source, _) = import("[A][]\n\n# A\n\n# A\n");
    assert_eq!(source, "[A](#A)\n\n= A\n\n= A\n");
}

#[test]
fn a_definition_wins_over_a_heading() {
    let (source, _) = import("# A\n\n[A][]\n\n[A]: /url");
    assert_eq!(source, "= A\n\n[A](/url)\n");
}

#[test]
fn heading_labels_fold_whitespace_as_djot_js() {
    let (source, _) = import("# A  b\n\n## A b\n\n[A b][]\n");
    assert_eq!(source, "= A  b\n\n== A b\n\n[A b](#A-b)\n");
}

#[test]
fn empty_code_in_a_task_item_is_dropped_5218() {
    let (source, codes) = import("1. [ ] ```\n\n   _e_\n");
    assert_eq!(source, ". [ ]\n\n  /e/\n");
    assert!(codes.is_empty(), "{codes:?}");
}

#[test]
fn an_empty_reference_destination_is_known_5221() {
    for input in ["![t][r]\n\n[r]:\n", "![t]()\n"] {
        let (source, codes) = import(input);
        assert_eq!(source, "![t]()\n", "{input:?}");
        assert!(
            !codes.iter().any(|c| c == "image-src-unknown"),
            "{input:?}: {codes:?}"
        );
    }
}

#[test]
fn a_referenced_heading_keeps_an_id_beside_other_attributes_5405() {
    for (attrs, losses) in [
        ("#second .a", 1),
        (".a .b #second", 1),
        ("#second k=v title=t", 2),
    ] {
        let (source, codes) = import(&format!(
            "See [T][] and [t][T].\n\n{{{attrs}}}\n# T\n\n[x](#second)\n"
        ));
        assert_eq!(
            source, "See [T](#second) and [t](#second).\n\n{#second}\n= T\n\n[x](#second)\n",
            "{attrs}"
        );
        assert_eq!(codes, vec!["import-attribute-dropped"; losses], "{attrs}");
    }
}

#[test]
fn several_referenced_headings_keep_their_ids_5405() {
    let (source, _) = import("{#one .a}\n# T\n\n{#two .b}\n# T\n\n{#u .c}\n# U\n\n[T][] [U][]\n");
    assert_eq!(
        source,
        "{#one}\n= T\n\n{#two}\n= T\n\n{#u}\n= U\n\n[T](#one) [U](#u)\n"
    );
}

#[test]
fn a_reference_to_an_authored_id_with_a_space_is_encoded_5405() {
    for attrs in ["id=\"a b\"", "id=\"a b\" .c"] {
        let (source, _) = import(&format!("[T][]\n\n{{{attrs}}}\n# T\n"));
        assert_eq!(source, "[T](#a%20b)\n\n{id=\"a b\"}\n= T\n");
    }
}

#[test]
fn an_empty_heading_with_a_referenced_id_reports_no_marker_5298() {
    for empty in ["#", "{#s-1}\n#"] {
        let (_, codes) = import(&format!("{empty}\n\n{{#s-1}}\n# x\n\n[x][]\n"));
        assert_eq!(codes, ["structure-unspellable"], "{empty}");
    }
}

/// carve-rs#5540: a link to a heading's authored id keeps it, even where an
/// earlier heading generated the same id; a link to that earlier heading
/// still takes its native id.
#[test]
fn an_authored_id_shared_with_a_generated_one_5540() {
    let (source, codes) = import("#\n\n{#s-1}\n# x\n\n[x][]\n");
    assert_eq!(source, "{#s-1}\n= x\n\n[x](#s-1)\n");
    assert_eq!(codes, ["structure-unspellable"]);
    let (source, _) = import("# a\n\n{#a}\n# x\n\n[x][] [a][]\n");
    assert_eq!(source, "= a\n\n{#a}\n= x\n\n[x](#a) [a](#a-2)\n");
    // An empty id is no authored id.
    let (source, _) = import("{id=\"\"}\n# R\n\n[R][]\n");
    assert_eq!(source, "= R\n\n[R](#R)\n");
    // A heading link dropped inside an unresolved image's alt text shifts nothing.
    let (source, _) = import("# A\n\n![[A][]][missing]\n\n{#A}\n# X\n\n[X][]\n");
    assert_eq!(source, "= A\n\n![A][missing]\n\n{#A}\n= X\n\n[X](#A)\n");
}
