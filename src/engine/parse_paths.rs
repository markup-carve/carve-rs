//! C2-T-020. The block scanner knows byte ranges before nodes have tree slots.

use crate::ast::preorder::{self, View};
use crate::ast::{self, Document, Node};
use crate::diagnostic::Diagnostic;
use crate::resolve::order::addr;
use crate::tree_paths::node_paths;
use crate::{block, diagnostic, source};
use std::collections::HashSet;

mod claimed;
pub(crate) mod duplicates;
pub(crate) use claimed::{IncludePaths, Slot};

/// Parse paths are independent of render-loss paths and diagnostic ranges.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Keep,
    Skip,
}

struct Site {
    start: u32,
    end: u32,
    entry: usize,
    owner: Option<usize>,
}

/// Visit parents first so a nested block can replace its container as owner.
/// A title warning can cover just a suffix of the opener.
fn locate(node: &Node<'_>, sites: &mut [Site]) {
    preorder::visit(std::slice::from_ref(node), View::Fields, |node| {
        locate_node(node, sites);
        true
    });
}

fn locate_node(node: &Node<'_>, sites: &mut [Site]) {
    if let Some(pos) = node.pos() {
        let first = sites.partition_point(|site| site.start < pos.start_offset);
        let last = sites.partition_point(|site| site.start <= pos.end_offset);
        for site in sites.get_mut(first..last).unwrap_or_default() {
            if site.end <= pos.end_offset {
                site.owner = Some(addr(node));
            }
        }
    }
}

/// Keep slot addresses until the selected children of every include are in place.
#[derive(Default)]
pub(crate) struct Owners(Vec<Site>);

impl Owners {
    /// The owner of a finding about one node that already has its tree slot.
    pub(crate) fn node(&mut self, node: &Node<'_>, entry: usize) {
        if let Some(pos) = node.pos() {
            self.0.push(Site {
                start: pos.start_offset,
                end: pos.end_offset,
                entry,
                owner: Some(addr(node)),
            });
        }
    }

    pub(crate) fn collect(&mut self, nodes: &[Node<'_>], entries: &[Diagnostic], first: usize) {
        if first >= entries.len() {
            return;
        }
        let mut sites: Vec<_> = entries
            .iter()
            .enumerate()
            .skip(first)
            .filter_map(|(entry, diagnostic)| {
                let pos = diagnostic.pos?;
                diagnostic.path.is_none().then_some(Site {
                    start: pos.start_offset,
                    end: pos.end_offset,
                    entry,
                    owner: None,
                })
            })
            .collect();
        if sites.is_empty() {
            return;
        }
        sites.sort_unstable_by_key(|site| site.start);
        for node in nodes {
            locate(node, &mut sites);
        }
        self.0.extend(sites);
    }

    pub(crate) fn attach(self, doc: &Document<'_>, entries: &mut [Diagnostic]) {
        if self.0.is_empty() {
            return;
        }
        let targets: HashSet<_> = self.0.iter().filter_map(|site| site.owner).collect();
        let paths = node_paths(doc.children, &targets, None);
        for site in self.0 {
            let path = site.owner.and_then(|owner| paths.get(&owner));
            if let (Some(entry), Some(path)) = (entries.get_mut(site.entry), path) {
                entry.path = Some(path.clone());
            }
        }
    }
}

/// Keep the scanner, definition and tree findings in their original order.
pub(super) fn findings(
    doc: &Document<'_>,
    src: &source::Source<'_>,
    blocks: &[block::Finding],
    tree: &[block::Finding],
    entries: &mut Vec<Diagnostic>,
    paths: Mode,
) {
    let first = entries.len();
    let diagnostic = |f: &block::Finding| Diagnostic::from_finding(f, src, None);
    entries.extend(blocks.iter().map(diagnostic));
    duplicate_definitions(doc.children, src, None, &mut |index, mut entry| {
        entry.path = (paths == Mode::Keep).then(|| format!("/children/{index}"));
        entries.push(entry);
    });
    entries.extend(tree.iter().map(diagnostic));
    if paths == Mode::Skip {
        return;
    }
    let mut owners = Owners::default();
    owners.collect(doc.children, entries, first);
    owners.attach(doc, entries);
}

pub(super) fn duplicate_ids(
    doc: &Document<'_>,
    src: &source::Source<'_>,
    files: Option<&crate::resolve::files::Files<'_>>,
    dups: Vec<crate::resolve::Duplicate>,
    diags: &mut Vec<Diagnostic>,
    paths: Mode,
) {
    let id_paths = (paths == Mode::Keep).then(|| id_paths(doc, &dups));
    for (id, pos, at, key) in dups {
        let file = files.and_then(|f| f.file_at(at));
        let pos = if let Some(name) = file {
            files
                .and_then(|f| f.sources().find(|(id, _)| *id == name))
                .and_then(|(_, text)| super::key_range(&source::Source::new(text), &id, pos, key))
                .or(pos)
        } else {
            super::key_range(src, &id, pos, key).or(pos)
        };
        let mut diagnostic =
            diagnostic::Diagnostic::new(duplicates::CODE, &[("explicit", &id)], file, pos);
        diagnostic.path = id_paths.as_ref().and_then(|map| map.get(&at)).cloned();
        if file.is_some() {
            diagnostic.included_by = files.map(|f| f.chain_at(at)).unwrap_or_default();
        }
        diags.push(diagnostic);
    }
}

fn id_paths(
    doc: &Document<'_>,
    duplicates: &[crate::resolve::Duplicate],
) -> std::collections::HashMap<usize, String> {
    let targets = duplicates.iter().map(|duplicate| duplicate.2).collect();
    crate::tree_paths::node_paths_by(doc.children, &targets, |node| {
        node.pos().map_or(0, |pos| std::ptr::from_ref(pos).addr())
    })
}

/// C2-B-083, C2-B-085: only the first definition of each label among the blocks
/// of a file wins; `report` gets the index of each later one and its finding.
pub(crate) fn duplicate_definitions(
    blocks: &[Node<'_>],
    src: &source::Source<'_>,
    file: Option<&str>,
    report: &mut dyn FnMut(usize, Diagnostic),
) {
    let mut links = std::collections::HashSet::new();
    let mut abbreviations = std::collections::HashSet::new();
    let mut footnotes = std::collections::HashSet::new();
    let mut snippets = std::collections::HashSet::new();
    for (index, node) in blocks.iter().enumerate() {
        // C2-N-090: a later definition of a snippet name reports at its `$` and name.
        if let ast::Node::SnippetDefinition(x) = node {
            if !snippets.insert(x.name) {
                let pos = x.pos.and_then(|p| {
                    let marker = format!("{{${}", x.name);
                    let at = p.start() + src.text().get(p.start()..)?.find(&marker)?;
                    Some(src.pos(at + 1, at + 2 + x.name.len()))
                });
                let values = [("name", x.name)];
                report(
                    index,
                    Diagnostic::new("duplicate-snippet", &values, file, pos),
                );
            }
            continue;
        }
        let code = match node {
            ast::Node::LinkReferenceDefinition(x)
                if !links.insert(crate::chars::fold_label(x.key)) =>
            {
                "duplicate-link-reference-definition"
            }
            ast::Node::AbbreviationDef(x)
                if !abbreviations.insert(crate::chars::fold_label(x.key)) =>
            {
                "duplicate-abbreviation-definition"
            }
            ast::Node::Footnote(x) if !footnotes.insert(crate::chars::fold_label(x.key)) => {
                "duplicate-footnote-definition"
            }
            _ => continue,
        };
        let pos = definition_range(node, src, code);
        let values = match node {
            ast::Node::Footnote(x) => vec![("label", x.key)],
            _ => Vec::new(),
        };
        report(index, Diagnostic::new(code, &values, file, pos));
    }
}

fn definition_range(node: &Node<'_>, src: &source::Source<'_>, code: &str) -> Option<ast::Pos> {
    node.pos().copied().map(|p| {
        if code == "duplicate-footnote-definition" {
            let (start, end) = src.line_range(p.start_line.saturating_sub(1) as usize);
            let marker_end = src
                .text()
                .get(start..end)
                .and_then(|line| {
                    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
                    block::shapes::footnote_marker_len(&line[indent..])
                        .map(|marker| start + indent + marker)
                })
                .unwrap_or(end);
            src.pos(p.start(), marker_end)
        } else {
            p
        }
    })
}
