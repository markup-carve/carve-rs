//! Private Markdown export entry stage.

use super::{
    Exporter, HashMap, HashSet, NodeId, R, State, VerseMode, blocks, children,
    collapse_blank_lines, each_owned_node, footnote_section, frontmatter, heading_slugs,
    holds_slug_heading, is_unresolved, strip_bidi, sv, trim_end_line, ty, visible_footnotes,
};

struct Initial<'v> {
    footnotes: HashSet<&'v str>,
    reserved_footnote_keys: HashSet<String>,
    referenced: HashSet<&'v str>,
    slugs: HashMap<String, String>,
}

fn collect<'v>(x: &Exporter<'v>) -> Initial<'v> {
    let document = x.document;
    let mut footnotes = HashSet::new();
    let mut reserved_footnote_keys = HashSet::new();
    let mut referenced = HashSet::new();
    let mut notes_hold_headings = false;
    let mut note_refs = Vec::new();
    each_owned_node(document, &mut |node, owner| match ty(node) {
        "footnote" => {
            let key = sv(node, "key").unwrap_or("");
            footnotes.insert(key);
            reserved_footnote_keys.insert(key.to_string());
            notes_hold_headings = notes_hold_headings || holds_slug_heading(children(node));
        }
        "footnote_ref" => {
            let key = sv(node, "key").unwrap_or("");
            note_refs.push((owner, key));
            reserved_footnote_keys.insert(key.to_string());
        }
        "link" | "image" => {
            if let Some(key) = sv(node, "key").filter(|_| !is_unresolved(node)) {
                referenced.insert(key);
            }
        }
        _ => {}
    });
    // Only a footnote with a heading can shift the slug numbering.
    let referenced_footnotes = if notes_hold_headings {
        visible_footnotes(document, x.live_notes.as_ref(), &note_refs)
    } else {
        HashSet::new()
    };
    let mut slug_note_keys = HashMap::new();
    let mut slug_reserved = reserved_footnote_keys.clone();
    let mut slug_next = 1;
    each_owned_node(document, &mut |node, _| {
        if ty(node) == "inline_footnote" {
            while slug_reserved.contains(&slug_next.to_string()) {
                slug_next += 1;
            }
            let key = slug_next.to_string();
            slug_reserved.insert(key.clone());
            slug_note_keys.insert(NodeId::of(node), key);
            slug_next += 1;
        }
    });
    let slugs = heading_slugs(x, document, &referenced_footnotes, &slug_note_keys);
    Initial {
        footnotes,
        reserved_footnote_keys,
        referenced,
        slugs,
    }
}

fn state<'x, 'v>(x: &'x mut Exporter<'v>, initial: Initial<'v>, roundtrip: bool) -> State<'x, 'v> {
    let Initial {
        footnotes,
        reserved_footnote_keys,
        referenced,
        slugs,
    } = initial;
    State {
        x,
        slugs,
        footnotes,
        reserved_footnote_keys,
        inline_notes: HashMap::new(),
        inline_note_order: Vec::new(),
        noted_tables: Vec::new(),
        next_inline_note: 1,
        referenced,
        abbr_depth: 0,
        inline_level: 0,
        underscore_pairs: None,
        open: Vec::new(),
        html_boundary: false,
        combined_strong: false,
        star_children: false,
        star_edge: false,
        single_line: 0,
        unwrap_strong: 0,
        uncaptioned: None,
        autolinks: None,
        autolink_line: false,
        verse: VerseMode::Regular,
        quote_depth: 0,
        roundtrip,
        carrier_depth: 0,
        admonition_depth: 0,
    }
}

/// The Markdown of a resolved tree.
pub fn export_markdown(x: &mut Exporter<'_>, roundtrip: bool) -> R {
    let document = x.document;
    let initial = collect(x);
    let mut m = state(x, initial, roundtrip);
    let written = format!(
        "{}{}",
        blocks(&mut m, children(document))?,
        footnote_section(&mut m, document)?
    );
    let body = collapse_blank_lines(&written);
    let body = trim_end_line(body.trim_start_matches('\n'));
    let head = frontmatter(document);
    if body.is_empty() {
        return Ok(if head.is_empty() {
            String::new()
        } else {
            format!("{}\n", head.trim_end())
        });
    }
    Ok(strip_bidi(&format!("{head}{body}\n")))
}
