//! Private Markdown export entry stage.

use super::{
    Exporter, HashMap, HashSet, R, State, VerseMode, blocks, children, collapse_blank_lines,
    each_owned_node, footnote_section, frontmatter, heading_slugs, holds_slug_heading,
    is_unresolved, strip_bidi, sv, trim_end_line, ty, unwritten_note_definitions,
    visible_footnotes,
};

struct Initial<'v> {
    footnotes: HashSet<&'v str>,
    reserved_footnote_keys: HashSet<String>,
    referenced: HashSet<&'v str>,
    slugs: HashMap<String, String>,
    /// A note definition holds a metadata block.
    note_definitions: bool,
}

fn collect<'v>(x: &Exporter<'v>) -> Initial<'v> {
    let document = x.document;
    let mut footnotes = HashSet::new();
    let mut reserved_footnote_keys = x.labeled.clone().unwrap_or_default();
    let mut referenced = HashSet::new();
    let mut notes_hold_headings = false;
    let mut note_refs = Vec::new();
    let mut line_blocks = false;
    let mut note_definitions = false;
    each_owned_node(document, &mut |node, owner| match ty(node) {
        "footnote" => {
            let key = sv(node, "key").unwrap_or("");
            footnotes.insert(key);
            reserved_footnote_keys.insert(key.to_string());
            notes_hold_headings = notes_hold_headings || holds_slug_heading(children(node));
        }
        "footnote_ref" => {
            let key = sv(node, "key").unwrap_or("");
            if x.labeled.is_none() || node.get("number").is_some() {
                note_refs.push((owner, key));
            }
            reserved_footnote_keys.insert(key.to_string());
        }
        "frontmatter" | "abbreviation_def" => note_definitions |= owner.is_some(),
        "link" | "image" => {
            if let Some(key) = sv(node, "key").filter(|_| !is_unresolved(node)) {
                referenced.insert(key);
            }
        }
        "table_cell" => line_blocks |= children(node).iter().any(|c| ty(c) != "cell_paragraph"),
        "caption" => line_blocks |= children(node).iter().any(|c| ty(c) != "paragraph"),
        _ => {}
    });
    // Only a footnote with a heading can shift the slug numbering.
    let referenced_footnotes = if notes_hold_headings {
        visible_footnotes(x, &note_refs)
    } else {
        HashSet::new()
    };
    let slugs = heading_slugs(x, &referenced_footnotes, line_blocks);
    Initial {
        footnotes,
        reserved_footnote_keys,
        referenced,
        slugs,
        note_definitions,
    }
}

fn state<'x, 'v>(x: &'x mut Exporter<'v>, initial: Initial<'v>, roundtrip: bool) -> State<'x, 'v> {
    let Initial {
        footnotes,
        reserved_footnote_keys,
        referenced,
        slugs,
        note_definitions: _,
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
        used_expansions: HashSet::new(),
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
    let note_definitions = initial.note_definitions;
    let mut m = state(x, initial, roundtrip);
    let written = format!(
        "{}{}",
        blocks(&mut m, children(document))?,
        footnote_section(&mut m, document)?
    );
    if note_definitions {
        unwritten_note_definitions(&mut m)?;
    }
    m.x.drop_used_definitions(&m.used_expansions);
    let body = collapse_blank_lines(&written);
    let body = trim_end_line(body.trim_start_matches('\n'));
    let head = frontmatter(m.x);
    if body.is_empty() {
        return Ok(if head.is_empty() {
            String::new()
        } else {
            format!("{}\n", head.trim_end())
        });
    }
    let opens_with_break = body == "---" || body.starts_with("---\n");
    let written = strip_bidi(&format!("{head}{body}\n"));
    Ok(if head.is_empty() {
        guard_start(written, opens_with_break)
    } else {
        written
    })
}

/// `written` with a start that a reader takes as it is meant. What would be frontmatter becomes a break `***` or a text
/// line behind a backslash. A byte-order mark is text here, but a reader takes it off, which could open a block.
fn guard_start(mut written: String, opens_with_break: bool) -> String {
    if !crate::api::opens_frontmatter(&written) {
        return match written.strip_prefix('\u{feff}') {
            Some(text) if !text.starts_with(|c: char| c == '\n' || c.is_alphabetic()) => {
                format!("&#xFEFF;{text}")
            }
            _ => written,
        };
    }
    if opens_with_break {
        written.replace_range(..3, "***");
    } else {
        // A reader takes a byte-order mark off, so the backslash goes behind it.
        let mark = written.len() - written.trim_start_matches('\u{feff}').len();
        written.insert(mark, '\\');
    }
    written
}
