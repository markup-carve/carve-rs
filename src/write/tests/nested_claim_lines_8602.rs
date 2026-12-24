//! A nest of claimed divs is written once: the source of an inner one is cut from the lines of the outer one.

use super::WRITTEN_BLOCKS;
use crate::api::{Carve, ParseOptions, StandardExtension, StandardOptions};
use serde_json::Value;

/// The bodies of the claimed divs below `node`, outer ones first.
fn bodies(node: &Value, out: &mut Vec<String>) {
    if let Some(body) = node.pointer("/source/body").and_then(Value::as_str) {
        out.push(body.to_owned());
    }
    let slots = ["/slots/tabs", "/slots/body", "/children"];
    for child in slots
        .iter()
        .filter_map(|slot| node.pointer(slot)?.as_array())
        .flatten()
    {
        bodies(child, out);
    }
}

/// The bodies of the claimed divs of `source`, and how many blocks the writer was given.
fn claimed(extension: StandardExtension, source: &str) -> (Vec<String>, usize) {
    let mut host = Carve::new();
    assert!(
        host.enable_standard(extension, StandardOptions::new())
            .is_ok()
    );
    WRITTEN_BLOCKS.with(|count| count.set(0));
    let tree = host.parse(source, &ParseOptions::default());
    let writes = WRITTEN_BLOCKS.with(std::cell::Cell::get);
    let mut out = Vec::new();
    if let Ok(value) = tree.and_then(|tree| tree.value()) {
        bodies(&value, &mut out);
    }
    (out, writes)
}

fn details(source: &str) -> (Vec<String>, usize) {
    claimed(StandardExtension::Details, source)
}

fn prefixed(block: &str, first: &str, rest: &str) -> String {
    let lines = block.split('\n').enumerate().map(|(at, line)| match line {
        _ if at == 0 => format!("{first}{line}"),
        "" => rest.trim_end().to_owned(),
        _ => format!("{rest}{line}"),
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn nest(depth: usize, first: &str, rest: &str) -> String {
    let mut source = "x".to_owned();
    for level in 0..depth {
        let run = ":".repeat(3 + level);
        let block = format!("{run}details \"t\"\n{source}\n\npara\n{run}");
        source = prefixed(&block, first, rest);
    }
    source + "\n"
}

#[test]
fn a_nest_is_written_once() {
    for (first, rest) in [
        ("", ""),
        ("- ", "  "),
        ("10. ", "    "),
        ("> ", "> "),
        ("- > ", "  > "),
    ] {
        let (found, writes) = details(&nest(12, first, rest));
        assert_eq!(writes, 1, "{first:?}");
        assert_eq!(found.len(), 12, "{first:?}");
        for level in 1..=12 {
            let (alone, _) = details(&nest(level, first, rest));
            assert_eq!(found.get(12 - level), alone.first(), "{first:?} {level}");
        }
    }
}

#[test]
fn a_tabs_group_is_written_with_its_tabs() {
    let source = "::::: tabs\n:::: tab \"A\"\n- a\n\n  > b\n::::\n:::: tab \"B\"\nc\n::::\n:::::\n";
    let (found, writes) = claimed(StandardExtension::Tabs, source);
    assert_eq!(writes, 1);
    assert_eq!(
        found.get(1..),
        Some(&["- a\n\n  > b\n".into(), "c\n".into()][..])
    );
}

#[test]
fn a_div_is_written_alone_where_the_div_around_it_changes_its_spelling() {
    let capped = |quotes| {
        let deep = "> ".repeat(quotes);
        format!(":::: details\n{deep}::: details\n{deep}- x\n{deep}:::\n::::\n")
    };
    // A list needs two levels.
    let (full, one_left) = (capped(198), capped(197));
    for (source, body) in [
        // A hard break is a bare line end only inside the hard-break block.
        (
            "::::: details\n{.hardbreaks}\n:::: box\n::: details\na\\\nb\n:::\n::::\n:::::\n",
            "a\\\nb\n",
        ),
        // The block that needs the repair stands outside the inner div, whose text needs no escape.
        (
            ":::::: details\n::::: details\n:::: note \"t\"\n\\:::x\n::::\n+ y\n::::::\n x\n",
            "::: note \"t\"\n\\:::x\n:::\n\n+ y\n",
        ),
        // A comment that ends the item leaves the fences in it open.
        (
            "::::: details\n- ::: details\n  ```\n  x\n%% c\n:::::\n",
            "```\nx\n```\n",
        ),
        // At the depth cap a list marker opens nothing.
        (full.as_str(), "\\- x\n"),
        (one_left.as_str(), "\\- x\n"),
        // The colon run in the code is no closer.
        (
            "::::: details\n- ::: details\n  ```\n  x\n  :::\n%% c\n:::::\n",
            "```\nx\n:::\n```\n",
        ),
        // The prefix of the item keeps the plus from attaching.
        (
            ":::: details\n- ::: details\n  - +\n  :::\n::::\n",
            "- \\+\n",
        ),
        // The mark takes its backslash only in the div written alone.
        (
            "::::::: details\n> > ::: details\n> > a *b\n> > *a _b* c_ `d\n",
            "a \\*b\n*a _b* c_ `d\n",
        ),
    ] {
        let (found, writes) = details(source);
        assert!(writes > 1, "{source}");
        assert_eq!(found.get(1).map(String::as_str), Some(body), "{source}");
    }
}

/// carve#8629, C2-X-026: the heading stands outside the inner div, whose reference is resolved in the document.
#[test]
fn a_reference_to_a_heading_of_the_outer_div_keeps_the_claim() {
    let source = ":::: details\n= Hello\n\n::: details\n[see][Hello]\n:::\n::::\n";
    let inner = "[see][Hello]\n";
    let outer = format!("= Hello\n\n::: details\n{inner}:::\n");
    assert_eq!(details(source).0, [outer, inner.to_owned()]);
}
