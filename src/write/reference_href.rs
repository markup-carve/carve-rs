//! C2-B-085, C2-I-084, C2-W-117: a supplied keyed link must reread with its href.

use super::node::{self, N, children, id, s};
use super::state::{Writer, lose_href};
use crate::ast::NodeKind;
use crate::chars::fold_label;
use crate::options::HeadingIds;
use crate::view::V;
use crate::write::grammar::ch;
use crate::write::node::kind;
use std::collections::{HashMap, HashSet};
use unicode_normalization::UnicodeNormalization;

type Targets = HashMap<String, String>;
type Headings = HashMap<String, Option<String>>;

fn first_definitions(doc: N<'_>) -> Targets {
    let mut first = Targets::new();
    for child in children(doc) {
        if kind(child) == NodeKind::LinkReferenceDefinition
            && let (Some(key), Some(href)) = (s(child, "key"), s(child, "href"))
        {
            first
                .entry(fold_label(key))
                .or_insert_with(|| href.to_string());
        }
    }
    first
}

/// A simple source has no authored IDs or nested headings, so its current slugs suffice.
fn simple_headings(doc: N<'_>, source: &str, w: &Writer<'_>) -> Option<Headings> {
    if source.contains(ch::LBRACE) || !w.sp.losses.is_empty() {
        return None;
    }
    let mut found = Headings::new();
    let mut seen = HashSet::new();
    for child in children(doc) {
        match kind(child) {
            NodeKind::Paragraph | NodeKind::LinkReferenceDefinition => {}
            NodeKind::Heading => {
                let plain = node::plain_text(children(child));
                let id = s(child, "generatedId")?;
                if node::attrs(child)
                    .and_then(|attrs| attrs.get("id"))
                    .is_some()
                    || id != crate::resolve::slug::slug(&plain, HeadingIds::KeepCase)
                    || !seen.insert(id)
                {
                    return None;
                }
                let key: String = fold_label(&plain).nfc().collect();
                if !key.is_empty() {
                    found.entry(key).or_insert_with(|| Some(format!("#{id}")));
                }
            }
            _ => return None,
        }
    }
    Some(found)
}

struct HeadingWalk<'t> {
    found: Headings,
    definitions: HashMap<String, N<'t>>,
    notes: Vec<N<'t>>,
    seen: HashSet<usize>,
}

impl<'t> HeadingWalk<'t> {
    fn queue(&mut self, note: Option<N<'t>>) {
        if let Some(note) = note
            && self.seen.insert(id(note))
        {
            self.notes.push(note);
        }
    }

    fn scan(&mut self, root: N<'t>) {
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            match kind(node) {
                NodeKind::Footnote | NodeKind::SnippetDefinition => continue,
                NodeKind::FootnoteRef => {
                    self.queue(s(node, "key").and_then(|key| self.definitions.get(key).copied()));
                    continue;
                }
                NodeKind::InlineFootnote => {
                    self.queue(Some(node));
                    continue;
                }
                NodeKind::Heading => {
                    let key: String = fold_label(&node::plain_text(children(node)))
                        .nfc()
                        .collect();
                    if !key.is_empty() {
                        // A heading with no ID still wins its label and resolves to no target.
                        let heading_id = node::attrs(node)
                            .and_then(|attrs| attrs.get("id"))
                            .and_then(V::as_str)
                            .or_else(|| s(node, "generatedId"));
                        self.found.entry(key).or_insert_with(|| {
                            heading_id.map(|heading_id| format!("#{heading_id}"))
                        });
                    }
                }
                _ => {}
            }
            let first = pending.len();
            node::for_each_slot(node, true, &mut |slot, _, _| {
                pending.extend(slot.iter());
            });
            if let Some(children) = pending.get_mut(first..) {
                children.reverse();
            }
        }
    }
}

fn written_headings(doc: N<'_>) -> Headings {
    let mut walk = HeadingWalk {
        found: Headings::new(),
        definitions: HashMap::new(),
        notes: Vec::new(),
        seen: HashSet::new(),
    };
    for child in children(doc) {
        if kind(child) == NodeKind::Footnote
            && let Some(key) = s(child, "key")
        {
            walk.definitions.entry(key.to_string()).or_insert(child);
        }
    }
    walk.scan(doc);
    let mut at = 0;
    while let Some(note) = walk.notes.get(at).copied() {
        at += 1;
        for child in children(note) {
            walk.scan(child);
        }
    }
    walk.found
}

fn heading_key(key: &str, arena: &crate::Arena) -> String {
    if key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b' ') {
        fold_label(key)
    } else {
        crate::resolve::heading_key_plain(key, arena)
    }
}

fn href_lost(
    link: N<'_>,
    first: &Targets,
    headings: &Headings,
    external_keys: Option<&HashSet<String>>,
    arena: Option<&crate::Arena>,
) -> bool {
    let (Some(key), Some(href)) = (s(link, "key"), s(link, "href")) else {
        return false;
    };
    let folded = fold_label(key);
    if !first.contains_key(&folded) && external_keys.is_some_and(|keys| keys.contains(&folded)) {
        return false;
    }
    let target = first.get(&folded).map(String::as_str).or_else(|| {
        if s(link, "refForm") == Some("shortcut") || headings.is_empty() {
            None
        } else {
            let arena = arena?;
            headings
                .get(&heading_key(key, arena))
                .and_then(Option::as_deref)
        }
    });
    Some(href) != target
}

// A parsed link starts resolved. Check it again only when a definition was lost.
fn lost_definition(w: &Writer<'_>, doc: N<'_>) -> bool {
    !w.sp.lost.is_empty()
        && children(doc).iter().any(|child| {
            kind(child) == NodeKind::LinkReferenceDefinition && w.sp.lost.contains(&id(child))
        })
}

fn keyed_links<'t>(doc: N<'t>, mut visit: impl FnMut(N<'t>)) {
    let mut pending = vec![doc];
    while let Some(node) = pending.pop() {
        if kind(node) == NodeKind::Link && s(node, "key").is_some() {
            visit(node);
        }
        node::for_each_slot(node, false, &mut |slot, _, _| {
            pending.extend(slot.iter().rev());
        });
    }
}

/// Parsed links already have their resolved targets. Only a change to the
/// winning definition can invalidate that result here (C2-B-085).
fn report_definition_changes(w: &mut Writer<'_>, doc: N<'_>, source: &str) {
    let Some(written) = super::parse_plain(source) else {
        return;
    };
    let after = first_definitions(V::Json(&written));
    let mut changed = first_definitions(doc);
    changed.retain(|key, href| after.get(key) != Some(href));
    if changed.is_empty() {
        return;
    }
    keyed_links(doc, |link| {
        if let (Some(key), Some(href)) = (s(link, "key"), s(link, "href"))
            && changed.get(&fold_label(key)).is_some_and(|old| old == href)
        {
            lose_href(w, link);
        }
    });
}

/// Report each href that the source resolves differently, after the final write.
pub(super) fn report<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    source: &str,
    external_keys: Option<&HashSet<String>>,
) {
    let lost_definition = lost_definition(w, doc);
    if w.origin != super::Origin::Supplied {
        if lost_definition {
            report_definition_changes(w, doc, source);
        }
        return;
    }
    if w.keyed_link_hrefs.is_empty() {
        return;
    }
    let written = lost_definition
        .then(|| super::parse_plain(source))
        .flatten();
    let first = match written.as_ref() {
        Some(value) => first_definitions(V::Json(value)),
        None => first_definitions(doc),
    };
    let needs_heading = w.keyed_link_hrefs.iter().any(|link| {
        s(*link, "key").is_some_and(|key| !first.contains_key(&fold_label(key)))
            && s(*link, "refForm") != Some("shortcut")
    });
    let headings = if needs_heading {
        simple_headings(doc, source, w).unwrap_or_else(|| match written.as_ref() {
            Some(value) => written_headings(V::Json(value)),
            None => super::parse_plain(source)
                .as_ref()
                .map_or_else(Headings::new, |value| written_headings(V::Json(value))),
        })
    } else {
        Headings::new()
    };
    let arena = needs_heading.then(crate::Arena::new);
    if !w
        .keyed_link_hrefs
        .iter()
        .copied()
        .any(|link| href_lost(link, &first, &headings, external_keys, arena.as_ref()))
    {
        return;
    }
    keyed_links(doc, |link| {
        if href_lost(link, &first, &headings, external_keys, arena.as_ref()) {
            lose_href(w, link);
        }
    });
}
