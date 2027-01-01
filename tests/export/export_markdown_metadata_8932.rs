//! C2-T-086, carve#8932: the Markdown export leaves out and reports each metadata block behind the leading frontmatter.

use super::export_markdown_list_table_blocked_span_9012::export;
use carve::api::{self, Carve, Error, Profile, RenderOptions, Tree, extensions};
use carve::export::{self, ExportOptions};
use carve::include::{Cause, Includes, Request};
use std::sync::Arc;

const DROPPED: &str = "markdown-metadata-dropped";
const CHAPTER: &str = "---\nt: c\n---\n\nChapter.\n\n---yaml\nz: 1\n---\n";

/// Options in which `c.crv` is a file with two metadata blocks and `a.crv` one with an abbreviation definition.
fn with_chapter() -> RenderOptions {
    let resolver = Arc::new(|request: &Request<'_>| {
        (request.path == "c.crv")
            .then_some(CHAPTER)
            .or_else(|| (request.path == "a.crv").then_some("*[CPU]: unit\n"))
            .map(|text| api::IncludeAnswer::new(text.as_bytes().to_vec(), request.path.to_string()))
            .ok_or(Cause::NotFound)
    });
    let mut options = RenderOptions::default();
    options.includes = Some(Includes::new(resolver));
    options
}

fn tree(source: &str) -> Tree {
    api::parse(source, &with_chapter().parse_options()).unwrap()
}

/// The code, and the first and the last line of each loss.
fn lines(tree: &Tree) -> Vec<(String, usize, usize)> {
    let losses = export(tree).diagnostics.into_iter();
    losses
        .map(|loss| {
            let node = loss.path.as_deref().unwrap_or_default();
            let json: serde_json::Value = serde_json::from_str(&api::encode_tree(tree)).unwrap();
            let pos = json.pointer(node).unwrap()["pos"].clone();
            let line = |name: &str| usize::try_from(pos[name].as_u64().unwrap()).unwrap();
            (loss.code.to_string(), line("startLine"), line("endLine"))
        })
        .collect()
}

fn dropped(places: &[(usize, usize)]) -> Vec<(String, usize, usize)> {
    let entry = |&(from, to): &(usize, usize)| (DROPPED.to_string(), from, to);
    places.iter().map(entry).collect()
}

#[test]
fn a_block_that_is_not_the_leading_frontmatter_is_left_out_and_reported() {
    for (source, output, places) in [
        (
            "---\nx: 1\n---\n\nText.\n\n---yaml\na: b\n---\n\nMore.\n",
            "---\nx: 1\n---\n\nText.\n\nMore.\n",
            &[(7, 9)][..],
        ),
        (
            "Text.\n\n---yaml\na: b\n---\n\nMore.\n",
            "Text.\n\nMore.\n",
            &[(3, 5)],
        ),
        (
            "Text.\n\n---yaml\na: b\n---\n\nMore.\n\n---toml\nc = 1\n---\n",
            "Text.\n\nMore.\n",
            &[(3, 5), (9, 11)],
        ),
        // The attributes of the block add no entry of their own.
        (
            "Text.\n\n{#ch1}\n---yaml\na: b\n---\n\nMore.\n",
            "Text.\n\nMore.\n",
            &[(3, 6)],
        ),
        (
            "%% c\n\n---yaml\na: b\n---\n\nText.\n",
            "Text.\n",
            &[(3, 5)],
        ),
        (
            "---\nx: 1\n---\n\nText.\n",
            "---\nx: 1\n---\n\nText.\n",
            &[],
        ),
        (
            "\n---yaml\na: b\n---\n\nText.\n",
            "---\na: b\n---\n\nText.\n",
            &[],
        ),
    ] {
        let tree = tree(source);
        assert_eq!(export(&tree).output, output, "{source}");
        assert_eq!(lines(&tree), dropped(places), "{source}");
    }
}

#[test]
fn every_block_of_an_include_is_reported_once_in_any_container() {
    for (source, output) in [
        ("Top.\n\n{{ c.crv }}\n", "Top.\n\nChapter.\n"),
        ("{{ c.crv }}\n", "Chapter.\n"),
        ("- x\n\n  {{ c.crv }}\n", "- x\n\n  Chapter.\n"),
        ("> {{ c.crv }}\n", "> Chapter.\n"),
        ("::: note\n{{ c.crv }}\n:::\n", "Chapter.\n"),
        (":: t\n\n   {{ c.crv }}\n", "**t**\n\nChapter.\n"),
        (
            "a[^n]\n\n[^n]: x\n\n  {{ c.crv }}\n",
            "a[^n]\n\n[^n]: x\n\n    Chapter.\n",
        ),
    ] {
        let tree = tree(source);
        assert_eq!(export(&tree).output, output, "{source}");
        assert_eq!(lines(&tree), dropped(&[(1, 3), (7, 9)]), "{source}");
    }
}

#[test]
fn a_block_in_a_list_table_is_reported_once() {
    let source = "::: list-table\n- - a\n  - b\n- - c\n\n    {{ c.crv }}\n  - d\n:::\n";
    let mut host = Carve::new();
    host.register(extensions::list_table(
        extensions::ListTableOptions::default(),
    ))
    .unwrap();
    for host in [Carve::new(), host] {
        let tree = host.parse(source, &with_chapter().parse_options()).unwrap();
        assert_eq!(
            export(&tree).output,
            "|  |  |\n| --- | --- |\n| a | b |\n| c Chapter. | d |\n"
        );
        assert_eq!(lines(&tree), dropped(&[(1, 3), (7, 9)]));
    }
}

#[test]
fn the_blocks_of_a_repeated_note_are_reported_although_it_is_not_written() {
    let source = "T[^a]\n\n[^a]: x\n\n  {{ c.crv }}\n\n[^a]: y\n\n  {{ c.crv }}\n";
    let tree = tree(source);
    assert_eq!(export(&tree).output, "T[^a]\n\n[^a]: x\n\n    Chapter.\n");
    let twice = [(1, 3), (7, 9), (1, 3), (7, 9)];
    assert_eq!(lines(&tree), dropped(&twice));
}

/// C2-T-084: a definition in a note that is not written is unused, except where a written `<abbr>` carries it.
#[test]
fn an_abbreviation_in_a_repeated_note_is_reported_only_where_nothing_uses_it() {
    let note = "[^a]: x\n\n[^a]: y\n\n  {{ a.crv }}\n";
    let unused = ("markdown-abbreviation-dropped".to_string(), 1, 1);
    for (source, losses) in [
        (format!("T[^a]\n\n{note}"), vec![unused]),
        (format!("CPU[^a]\n\n{note}\n*[CPU]: unit\n"), vec![]),
    ] {
        assert_eq!(lines(&tree(&source)), losses, "{source}");
    }
}

#[test]
fn strict_losses_fails_on_a_dropped_block() {
    let mut strict = ExportOptions::default();
    strict.strict_losses = true;
    let tree = tree("Text.\n\n---yaml\na: b\n---\n");
    let result = export::to_markdown(&tree, &strict);
    assert!(matches!(result, Err(Error::Export { .. })), "{result:?}");
}

/// The profile reports the block itself.
#[test]
fn a_profile_without_metadata_reports_each_block_once() {
    let mut options = ExportOptions::default();
    options.profile = Profile::Comment;
    let tree = tree("---\nx: 1\n---\n\nText.\n\n---yaml\na: b\n---\n");
    let result = export::to_markdown(&tree, &options).unwrap();
    assert_eq!(result.output, "Text.\n");
    let codes: Vec<_> = result.diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(codes, ["profile-construct-degraded"; 2]);
}
