//! Append-only parse sessions (C2-T-056 through C2-T-060).

use super::{Error, RenderOptions, Tree};
use crate::ast::owned::{Children, Document, Node};
use crate::{Arena, block, source::Source, tree};

/// A full resolved tree and HTML after one append.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct StreamingSnapshot {
    /// The resulting typed document tree.
    pub tree: Tree,
    /// The rendered HTML.
    pub html: String,
    /// Indexes of blocks changed by the update.
    pub changed: Vec<usize>,
}

/// The options of a [`StreamingSession`]: the render options and whether
/// each snapshot tree keeps positions (C2-T-056).
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct StreamingOptions {
    /// The render options; their parse settings parse every append.
    pub render: RenderOptions,
    /// Keep source positions in the snapshot trees.
    pub positions: bool,
}

impl Default for StreamingOptions {
    fn default() -> Self {
        Self {
            render: RenderOptions::default(),
            positions: true,
        }
    }
}

impl From<RenderOptions> for StreamingOptions {
    /// These render options, with positions kept.
    fn from(render: RenderOptions) -> Self {
        Self {
            render,
            positions: true,
        }
    }
}

/// An append-only parsing session. Each returned snapshot owns its contents.
#[non_exhaustive]
pub struct StreamingSession {
    options: RenderOptions,
    source: Vec<u8>,
    tail: Vec<u8>,
    retained: Children,
    retained_bytes: usize,
    retained_lines: u32,
    global_syntax: bool,
    closed: bool,
    current: StreamingSnapshot,
    block_values: Vec<(Node, String)>,
}

impl std::fmt::Debug for StreamingSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("StreamingSession")
            .field("source_bytes", &self.source.len())
            .field("retained_bytes", &self.retained_bytes)
            .field("finished", &self.closed)
            .field("blocks", &self.current.tree.document().children.len())
            .field("html_bytes", &self.current.html.len())
            .finish_non_exhaustive()
    }
}

impl StreamingSession {
    /// Starts an empty source with fixed parse and render options.
    ///
    /// # Errors
    ///
    /// The same options as [`super::parse`] and [`super::render`].
    pub fn new(options: StreamingOptions) -> Result<Self, Error> {
        let StreamingOptions {
            render: mut options,
            positions,
        } = options;
        options.positions = positions;
        let tree = super::parse("", &options.parse_options())?;
        let html = super::render("", &options)?;
        Ok(Self {
            options,
            source: Vec::new(),
            tail: Vec::new(),
            retained: Children::new(),
            retained_bytes: 0,
            retained_lines: 0,
            global_syntax: false,
            closed: false,
            current: StreamingSnapshot {
                tree,
                html,
                changed: Vec::new(),
            },
            block_values: Vec::new(),
        })
    }

    /// Appends text or bytes and returns the complete new snapshot.
    ///
    /// # Errors
    ///
    /// `session` after [`Self::finish`], or a parse or render error.
    pub fn append(&mut self, chunk: impl AsRef<[u8]>) -> Result<StreamingSnapshot, Error> {
        if self.closed {
            return Err(Error::option("session", "already finished"));
        }
        let bytes = chunk.as_ref();
        super::check_length(self.source.len().saturating_add(bytes.len()), &self.options)?;
        self.source.extend_from_slice(bytes);
        self.tail.extend_from_slice(bytes);
        let raw = self.advance_syntax();
        let next_tree = if self.global_syntax || !self.can_retain() {
            super::parse_collecting(
                super::Input::Bytes(self.source.as_slice()),
                &self.options,
                &mut Vec::new(),
            )?
            .0
        } else {
            self.resolve_retained(raw)
        };
        let (html, next_values) = if let Some(snapshot) = self.independent_snapshot(&next_tree) {
            snapshot
        } else {
            // Rendering can read source-dependent facts in addition to the tree.
            (
                super::render(self.source.as_slice(), &self.options)?,
                block_values(&next_tree, &self.options),
            )
        };
        let changed = changed_indexes(&self.block_values, &next_values);
        self.block_values = next_values;
        self.current = StreamingSnapshot {
            tree: next_tree.with_positions(self.options.positions),
            html,
            changed,
        };
        Ok(self.current.clone())
    }

    /// Returns the current snapshot without modifying the source.
    #[must_use]
    pub fn snapshot(&self) -> StreamingSnapshot {
        let mut current = self.current.clone();
        current.changed.clear();
        current
    }

    /// Ends the session and releases parse state. A later append is refused.
    #[must_use]
    pub fn finish(&mut self) -> StreamingSnapshot {
        self.closed = true;
        self.tail.clear();
        self.retained.clear();
        self.source.clear();
        self.block_values.clear();
        self.snapshot()
    }

    fn can_retain(&self) -> bool {
        self.options.includes.is_none()
            && self.options.profile == crate::options::Profile::Full
            && self.options.mode == crate::options::Mode::Interactive
    }

    /// Plain paragraphs have no document-wide render effects. Reuse their HTML
    /// when their resolved nodes have not changed since the prior append.
    fn independent_snapshot(&self, tree: &Tree) -> Option<(String, Vec<(Node, String)>)> {
        if !self.can_retain()
            || self.global_syntax
            || self.options.source_lines
            || self.options.roundtrip
            || self.source.windows(3).any(|bytes| bytes == b"...")
            || !self.source.iter().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(*byte, b' ' | b'\n' | b'.' | b',' | b'*' | b'/')
            })
        {
            return None;
        }
        let nodes = &tree.document().children;
        if !nodes.iter().all(independent_paragraph) {
            return None;
        }
        let previous: Vec<Option<&str>> = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| {
                self.block_values
                    .get(index)
                    .filter(|(old, _)| old == node)
                    .map(|(_, html)| html.as_str())
            })
            .collect();
        let arena = Arena::new();
        let doc = tree.document().in_arena(&arena);
        let fragments = crate::html::IndependentFragments { previous }.render(&doc, &self.options);
        let html = fragments.join("\n");
        let values = nodes.iter().cloned().zip(fragments).collect();
        Some((html, values))
    }

    /// Full-tree assembly belongs to the resolution pass, not tail parsing.
    fn resolve_retained(&mut self, mut tail: Document) -> Tree {
        let prefix_len = self.retained.len();
        let mut children = std::mem::take(&mut self.retained);
        children.append(&mut tail.children);
        tail.children = children;
        tail.src_byte_length = i64::try_from(self.source.len()).ok();
        let arena = Arena::new();
        let mut borrowed = tail.in_arena(&arena);
        crate::resolve::resolve(&mut borrowed, &self.options, &arena);
        let tree = Tree::parsed(
            borrowed.owned_in(&arena),
            None,
            None,
            std::collections::HashMap::new(),
            self.options.heading_ids,
        );
        self.retained = std::mem::take(&mut tail.children);
        self.retained.truncate(prefix_len);
        tree
    }

    fn advance_syntax(&mut self) -> Document {
        if !self.can_retain() || self.global_syntax {
            return parse_raw(&self.source, true);
        }
        if let Some((cut, mut prefix)) = closed_paragraph(&self.tail, self.retained_bytes == 0) {
            if has_global_syntax(&prefix) {
                self.global_syntax = true;
            } else {
                shift_children(
                    &mut prefix.children,
                    self.retained_bytes,
                    self.retained_lines,
                );
                self.retained.append(&mut prefix.children);
                self.retained_bytes += cut;
                self.retained_lines += count_lines(self.tail.get(..cut).unwrap_or_default());
                self.tail.drain(..cut);
            }
        }
        let mut tail = parse_raw(&self.tail, self.retained_bytes == 0);
        self.global_syntax |= has_global_syntax(&tail);
        if self.global_syntax {
            return parse_raw(&self.source, true);
        }
        shift_children(&mut tail.children, self.retained_bytes, self.retained_lines);
        tail
    }
}

fn parse_raw(bytes: &[u8], first: bool) -> Document {
    let src = Source::from_bytes(bytes);
    let arena = Arena::new();
    let blocks = block::scan_with_frontmatter(&src, first);
    let doc = tree::build(&src, &arena, blocks.events, &blocks.own_starts);
    doc.owned()
}

fn closed_paragraph(bytes: &[u8], first: bool) -> Option<(usize, Document)> {
    for at in (1..bytes.len()).rev() {
        if bytes.get(at) != Some(&b'\n') {
            continue;
        }
        let start = bytes
            .get(..at)
            .unwrap_or_default()
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |p| p + 1);
        if start == 0
            || !bytes
                .get(start..at)
                .unwrap_or_default()
                .iter()
                .all(|b| matches!(b, b' ' | b'\t' | b'\r'))
        {
            continue;
        }
        let prefix = parse_raw(bytes.get(..start).unwrap_or_default(), first);
        if let Some(Node::Paragraph(p)) = prefix.children.last()
            && p.role.is_none()
            && p.pos.as_ref().is_some_and(|pos| pos.end() < start)
        {
            return Some((start, prefix));
        }
        return None;
    }
    None
}

fn count_lines(bytes: &[u8]) -> u32 {
    let mut count = 0u32;
    for byte in bytes {
        if *byte == b'\n' {
            count = count.saturating_add(1);
        }
    }
    count
}

fn shift_children(children: &mut Children, byte_offset: usize, line_offset: u32) {
    for child in children.as_mut_slice() {
        shift_node(child, byte_offset, line_offset, 0);
    }
}

fn shift_node(node: &mut Node, byte_offset: usize, line_offset: u32, depth: usize) {
    if depth > crate::resolve::WALK_CAP {
        return;
    }
    if let Some(Some(pos)) = node.pos_slot() {
        pos.start_offset = pos
            .start_offset
            .saturating_add(crate::ast::Pos::at(byte_offset));
        pos.end_offset = pos
            .end_offset
            .saturating_add(crate::ast::Pos::at(byte_offset));
        pos.start_line = pos.start_line.saturating_add(line_offset);
        pos.end_line = pos.end_line.saturating_add(line_offset);
    }
    node.for_each_child_mut(&mut |child| shift_node(child, byte_offset, line_offset, depth + 1));
}

fn has_global_syntax(doc: &Document) -> bool {
    doc.children.iter().any(|node| global_node(node, 0))
}

fn global_node(node: &Node, depth: usize) -> bool {
    if matches!(
        node,
        Node::LinkReferenceDefinition(_)
            | Node::AbbreviationDef(_)
            | Node::SnippetDefinition(_)
            | Node::SnippetUse(_)
    ) {
        return true;
    }
    if depth >= crate::resolve::WALK_CAP {
        return false;
    }
    let mut found = false;
    node.for_each_child(&mut |child| found |= global_node(child, depth + 1));
    found
}

fn independent_paragraph(node: &Node) -> bool {
    if !matches!(node, Node::Paragraph(_)) {
        return false;
    }
    let mut independent = true;
    node.for_each_child(&mut |child| independent &= independent_inline(child, 0));
    independent
}

fn independent_inline(node: &Node, depth: usize) -> bool {
    if depth >= crate::resolve::WALK_CAP
        || !matches!(
            node,
            Node::Text(_)
                | Node::SoftBreak(_)
                | Node::HardBreak(_)
                | Node::Emphasis(_)
                | Node::Strong(_)
        )
    {
        return false;
    }
    let mut independent = true;
    node.for_each_child(&mut |child| independent &= independent_inline(child, depth + 1));
    independent
}

fn block_values(tree: &Tree, options: &RenderOptions) -> Vec<(Node, String)> {
    let arena = Arena::new();
    let mut doc = tree.document().in_arena(&arena);
    crate::heading_shift::apply(doc.children, options.heading_shift);
    let _snippets = crate::expand_tree(&mut doc, options, &arena, &mut Vec::new());
    let _files = crate::resolve_tree(&mut doc, options, &arena);
    let html = crate::html::render_block_fragments(&doc, options, None);
    tree.document()
        .children
        .iter()
        .cloned()
        .enumerate()
        .map(|(index, node)| (node, html.get(index).cloned().unwrap_or_default()))
        .collect()
}

fn changed_indexes(before: &[(Node, String)], after: &[(Node, String)]) -> Vec<usize> {
    (0..before.len().max(after.len()))
        .filter(|&i| before.get(i) != after.get(i))
        .collect()
}

#[cfg(test)]
mod bench {
    use super::{StreamingSession, parse_raw};
    use std::hint::black_box;

    /// Parse-phase only: the conformance target excludes resolution and HTML.
    #[test]
    #[ignore = "parse-phase timing is run explicitly on optimized builds"]
    fn streaming_parse_phase() {
        let kib = std::env::var("STREAM_KIB")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(128);
        let repeats = std::env::var("STREAM_REPEATS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(1);
        let mode = std::env::var("STREAM_MODE").unwrap_or_else(|_| "stream".into());
        let bytes = (0..kib * 1024 / 64)
            .flat_map(|_| [b'A'].into_iter().cycle().take(62).chain([b'\n', b'\n']))
            .collect::<Vec<_>>();
        let began = std::time::Instant::now();
        for _ in 0..repeats {
            if mode == "stream" {
                let Ok(mut session) = StreamingSession::new(super::StreamingOptions::default())
                else {
                    return;
                };
                for chunk in bytes.chunks(64) {
                    session.source.extend_from_slice(chunk);
                    session.tail.extend_from_slice(chunk);
                    black_box(session.advance_syntax());
                }
            } else {
                for at in (64..=bytes.len()).step_by(64) {
                    black_box(parse_raw(bytes.get(..at).unwrap_or_default(), true));
                }
            }
        }
        eprintln!(
            "{mode} {kib} KiB {} calls: {} ns",
            bytes.len() / 64 * repeats,
            began.elapsed().as_nanos()
        );
    }
}

#[cfg(test)]
mod reuse_tests {
    use super::{RenderOptions, StreamingSession, block_values, changed_indexes};
    use crate::api;

    #[test]
    fn two_thousand_append_sequences_match_fresh_snapshots() -> Result<(), api::Error> {
        for case in 0..2_000 {
            check_sequence(case, chunks(case))?;
        }
        Ok(())
    }

    fn chunks(case: usize) -> [String; 3] {
        match case / 1_000 {
            0 => match case % 3 {
                0 => [
                    format!("alpha{} beta{}\n\n", case % 37, case % 11),
                    format!("gamma{} delta{}\n\n", case % 19, case % 13),
                    format!("epsilon{} zeta{}", case % 29, case % 17),
                ],
                1 => [
                    format!("alpha{}, beta{}.\n\n", case % 37, case % 11),
                    format!("gamma{}, delta{}.\n\n", case % 19, case % 13),
                    format!("epsilon{}, zeta{}.", case % 29, case % 17),
                ],
                _ => [
                    format!("*alpha{}* /beta{}/.\n\n", case % 37, case % 11),
                    format!("/gamma{}/ *delta{}*.\n\n", case % 19, case % 13),
                    format!("*epsilon{}* zeta{}.", case % 29, case % 17),
                ],
            },
            _ => match case % 4 {
                0 => {
                    let prefix = "> ".repeat(1 + case % 3);
                    [
                        format!("{prefix}alpha{case}\n\n"),
                        format!("{prefix}beta{case}\n\n"),
                        format!("{prefix}gamma{case}"),
                    ]
                }
                1 => [
                    format!("- alpha{case}\n\n"),
                    format!("- beta{case}\n\n"),
                    format!("- gamma{case}"),
                ],
                2 => [
                    format!("# alpha{case}\n\n"),
                    format!("beta{case}\n\n"),
                    format!("gamma{case}"),
                ],
                _ => [
                    format!("*alpha{case}*\n\n"),
                    format!("/beta{case}/\n\n"),
                    format!("gamma{case}"),
                ],
            },
        }
    }

    fn check_sequence(case: usize, chunks: [String; 3]) -> Result<(), api::Error> {
        let options = RenderOptions {
            positions: case % 2 == 0,
            source_lines: case % 5 == 0,
            roundtrip: case % 7 == 0,
            ..RenderOptions::default()
        };
        let mut session = StreamingSession::new(super::StreamingOptions {
            render: options.clone(),
            positions: options.positions,
        })?;
        let mut source = String::new();
        let mut before = block_values(&api::parse("", &options.parse_options())?, &options);
        for chunk in chunks {
            source.push_str(&chunk);
            let snapshot = session.append(chunk)?;
            let fresh = api::parse(&source, &options.parse_options())?;
            let expected = block_values(&fresh, &options);
            assert_eq!(api::encode_tree(&snapshot.tree), api::encode_tree(&fresh));
            assert_eq!(snapshot.html, api::render(&source, &options)?);
            assert_eq!(snapshot.changed, changed_indexes(&before, &expected));
            before = expected;
        }
        Ok(())
    }
}
