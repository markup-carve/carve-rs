impl<'a> Records<'a> {
    fn block_column(&self, block: &BlockRec<'a>) -> usize {
        *block.column.get_or_init(|| {
            column_of(
                self.positions,
                self.ranges[block.range as usize].start,
                block.quotes,
            )
        })
    }

    fn block_mark_column(&self, block: &BlockRec<'a>) -> usize {
        *block
            .mark_column
            .get_or_init(|| column_of(self.positions, block.opener_start, block.quotes))
    }

    fn prev_type(&self, block: &BlockRec<'a>) -> Option<&'a str> {
        let range = &self.ranges[block.range as usize];
        if range.index == 0 {
            return None;
        }
        range.prev.map(|sibling| self.kind(sibling))
    }

    fn block_field(&self, block: &BlockRec<'a>, name: F) -> Val<'a> {
        let range = &self.ranges[block.range as usize];
        let source = self.source;
        match name {
            F::Node => self.tree_node(block.range),
            F::Ancestors => Val::BlockAncestors(block.range),
            F::AncestorIds => Val::AncestorIds(block.range),
            F::Type => Val::Str(Cow::Borrowed(block.kind)),
            F::Start => Val::num(range.start),
            F::End => Val::num(range.end),
            F::Text => Val::Str(Cow::Borrowed(text_at(source, range.start, range.end))),
            F::Column => Val::num(self.block_column(block)),
            F::OpenerColumn => Val::num(if range.has_attrs {
                self.block_column(block)
            } else {
                self.block_mark_column(block)
            }),
            F::MarkColumn => Val::num(self.block_mark_column(block)),
            _ => self.block_place(block, name),
        }
    }

    /// The fields of a block that place it among its lines, siblings and containers.
    fn block_place(&self, block: &BlockRec<'a>, name: F) -> Val<'a> {
        let range = &self.ranges[block.range as usize];
        let source = self.source;
        match name {
            F::OpenerStart => Val::num(block.opener_start),
            F::OpenerText => Val::Str(Cow::Borrowed(block_opener_text(
                source,
                block.opener_start,
                block.kind,
                block.opener_rule,
            ))),
            // C2-B-031: read before opener_start, which for an attributed block is past its attribute lines.
            F::AfterQuoteMark => {
                let at = block.opener_start.min(source.len());
                let line = source.as_bytes()[..at]
                    .iter()
                    .rposition(|b| *b == b'\n')
                    .map_or(0, |n| n + 1);
                Val::Bool(text_at(source, line, at).ends_with("> "))
            }
            F::Attributed => Val::Bool(range.has_attrs),
            F::ImageLine => Val::Bool(range.image_line),
            F::Index => Val::num(range.index as usize),
            F::Line => Val::Line(block.line_index as u32),
            F::LastLine => Val::Line(block.last_line_index as u32),
            F::PrevType => self
                .prev_type(block)
                .map_or(Val::Null, |kind| Val::Str(Cow::Borrowed(kind))),
            F::Owner => Val::Owner(block.owner),
            F::ItemOwner => Val::Owner(block.item_owner),
            F::Parent => Val::Owner(block.parent),
            _ => self.block_fields_150(block.range, name),
        }
    }

    /// The block fields of C2-W-149 and C2-W-150.
    fn block_fields_150(&self, range: u32, name: F) -> Val<'a> {
        match name {
            F::Identity => Val::num(range as usize),
            F::Layout => Self::layout_entry(range),
            F::SourceFormat => self.table_format(range),
            F::Group => self.group_of(range),
            F::RowIndex => self.row_index(range),
            _ => Val::Null,
        }
    }
}

/// Whether `range` is the leaf of its lines. A joined row is one too, although its lines can stand apart.
fn lines_are_leaf(range: &Range<'_>) -> bool {
    line_leaf(range.kind)
        && (!range.joined || range.kind == "table_row")
        && (range.kind != "comment" || range.form_block)
}

/// C2-B-175: a comment line between the lines of a joined row is no line of that row.
fn comment_line(line: &Line) -> bool {
    let text = line.text.trim_start_matches([' ', '\t', '>']);
    text.starts_with("%%")
}

struct LeafIndex {
    leaves: Vec<Option<u32>>,
    attached: Vec<bool>,
    /// Whether any block can be a colon fence.
    has_colons: bool,
}

impl<'a> Records<'a> {
    fn leaf_index(&self, model: &[&Line]) -> LeafIndex {
        let count = model.len();
        let mut leaves: Vec<Option<u32>> = vec![None; count];
        let mut attached = vec![false; count];
        let mut has_colons = false;
        for (at, range) in self.ranges.iter().enumerate() {
            has_colons |= matches!(
                range.kind,
                "div" | "directive" | "admonition" | "figure_group" | "line_block"
            );
            if range.synthetic || self.inline_held(range) {
                continue;
            }
            if (range.has_attrs || range.lifted_attrs)
                && let Some(slot) = attached.get_mut(range.start_line.saturating_sub(1))
            {
                *slot = true;
            }
            if !lines_are_leaf(range) {
                continue;
            }
            let first = range.start_line.saturating_sub(1);
            let last = range.end_line.min(count).max(first);
            let own = model.get(first..last).unwrap_or(&[]);
            let places = leaves.get_mut(first..last).unwrap_or(&mut []);
            for (line, place) in own.iter().zip(places) {
                if range.joined && comment_line(line) {
                    continue;
                }
                if place
                    .is_none_or(|known| self.ranges[known as usize].path.len() <= range.path.len())
                {
                    *place = Some(at as u32);
                }
            }
        }
        LeafIndex {
            leaves,
            attached,
            has_colons,
        }
    }

    /// The containers that hold each line, for the owner of a colon fence.
    fn boundaries(&self, count: usize) -> Vec<Vec<u32>> {
        let mut boundaries = vec![Vec::new(); count];
        for (at, range) in self.ranges.iter().enumerate() {
            if self.inline_held(range)
                || !matches!(
                    range.kind,
                    "block_quote" | "list_item" | "footnote" | "definition_description"
                )
            {
                continue;
            }
            let first = range.start_line.saturating_sub(1);
            for owners in boundaries
                .get_mut(first..range.end_line.min(count))
                .into_iter()
                .flatten()
            {
                owners.push(at as u32);
            }
        }
        boundaries
    }

    fn boundary_at(&self, at: usize, boundaries: &[Vec<u32>]) -> Option<u32> {
        boundaries
            .get(self.positions.line_of(at))
            .into_iter()
            .flatten()
            .copied()
            .filter(|range| {
                let range = &self.ranges[*range as usize];
                range.start <= at && at < range.end
            })
            .max_by_key(|range| self.ranges[*range as usize].path.len())
    }

    fn colon_layouts(&self, boundaries: &[Vec<u32>]) -> Vec<Colon> {
        let source = self.source;
        let positions = self.positions;
        let colon_kind = |kind: &str| {
            matches!(
                kind,
                "div" | "directive" | "admonition" | "figure_group" | "line_block"
            )
        };
        let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
        for (at, range) in self.ranges.iter().enumerate() {
            if let Some(parent) = range
                .holder
                .and_then(|holder| self.holders[holder as usize].range)
                .filter(|parent| colon_kind(self.kind(*parent)))
            {
                children.entry(parent).or_default().push(at as u32);
            }
        }
        let mut colons = Vec::new();
        for (at, range) in self.ranges.iter().enumerate() {
            if !colon_kind(range.kind) {
                continue;
            }
            let from = opener_start(source, range.start, usize::MAX);
            let width = source
                .as_bytes()
                .get(from..)
                .unwrap_or(&[])
                .iter()
                .take_while(|b| **b == b':')
                .count();
            if width < 3 {
                continue;
            }
            let kind = match range.kind {
                "admonition" => "admonition",
                "figure_group" => "figure group",
                "line_block" => "line block",
                _ if source
                    .get(from + width..)
                    .is_some_and(|s| s.starts_with(" \\")) =>
                {
                    "hard-break block"
                }
                _ => "div",
            };
            let (line, column) = positions.line_col(from);
            let final_index = positions.line_of(range.end.saturating_sub(1));
            let final_line = positions.line(final_index);
            let closer = trim_end(final_line.trim_start_matches([' ', '\t', '>']));
            let closer_start = positions.line_range(final_index).0
                + final_line
                    .len()
                    .saturating_sub(final_line.trim_start_matches([' ', '\t', '>']).len());
            let closer_owned_by_child = children.get(&(at as u32)).is_some_and(|direct| {
                direct.iter().any(|child| {
                    let child = &self.ranges[*child as usize];
                    child.start <= closer_start && child.end >= closer_start + closer.len()
                })
            });
            colons.push(Colon {
                from,
                end: range.end,
                closed: !closer_owned_by_child
                    && closer.len() >= width
                    && closer.bytes().all(|byte| byte == b':'),
                own_closed: false,
                owner: self.boundary_at(from, boundaries),
                width,
                line,
                column,
                kind,
            });
        }
        colons.sort_by_key(|colon| colon.from);
        colons
    }

    fn build_lines(&mut self, model: &'a [Line]) {
        let source = self.source;
        let model: Vec<&'a Line> = model
            .iter()
            .filter(|line| line.start < source.len() || !source.ends_with('\n'))
            .collect();
        let count = model.len();
        let LeafIndex {
            leaves,
            attached,
            has_colons,
        } = self.leaf_index(&model);
        let boundaries = if has_colons {
            self.boundaries(count)
        } else {
            Vec::new()
        };
        self.colons = if has_colons {
            self.colon_layouts(&boundaries)
        } else {
            Vec::new()
        };
        let mut next_colon = 0;
        let mut active: Vec<u32> = Vec::new();
        let mut lines = Vec::with_capacity(count);
        for (index, line) in model.into_iter().enumerate() {
            let leaf = leaves[index];
            let leaf_range = leaf.map(|at| &self.ranges[at as usize]);
            let leaf_kind = leaf_range.map_or("none", |range| {
                if range.kind == "comment" && range.form_block {
                    "comment_block"
                } else {
                    range.kind
                }
            });
            let raw = text_at(source, line.start, line.start + line.text.len());
            let line_text = if verbatim(leaf_kind) {
                raw
            } else {
                line.escaped.as_deref().unwrap_or(&line.text)
            };
            let quote_depth = leaf_range.map_or(0, |range| self.quotes_at(range.holder));
            let body_start = line.content.map_or_else(
                || {
                    line.start
                        + quoted_start(
                            line_text,
                            if verbatim(leaf_kind) {
                                quote_depth
                            } else {
                                usize::MAX
                            },
                        )
                },
                |at| line.start + at,
            );
            let from = body_start.saturating_sub(line.start).min(line_text.len());
            let body = trim_end(line_text.get(from..).unwrap_or(""));
            let first_colon = self.line_colons.len() as u32;
            if has_colons {
                self.open_colons(
                    &boundaries,
                    &mut active,
                    &mut next_colon,
                    body_start,
                    line.start,
                );
            }
            let colons = (first_colon, self.line_colons.len() as u32);
            let bare = body.len() >= 3 && body.bytes().all(|byte| byte == b':');
            let closes = bare
                && self.line_colons[colons.0 as usize..colons.1 as usize]
                    .first()
                    .is_some_and(|at| body.len() >= self.colons[*at as usize].width);
            self.mark_own_closed(bare, body.len(), colons);
            lines.push(LineRec {
                start: line.start,
                end: line.start + raw.len(),
                text: line_text,
                body,
                body_start,
                leaf,
                leaf_kind,
                quote_depth,
                quote_marks: quote_marks(line_text),
                attached: attached[index],
                closes,
                own_closer: false,
                colons,
            });
        }
        if has_colons {
            self.mark_own_closers(&mut lines);
        }
        self.lines = lines;
    }

    /// The container a bare run closes first: the innermost open one it is long enough for (C2-B-125).
    fn mark_own_closed(&mut self, bare: bool, length: usize, colons: (u32, u32)) {
        if !bare {
            return;
        }
        let closed = self.line_colons[colons.0 as usize..colons.1 as usize]
            .iter()
            .find(|at| length >= self.colons[**at as usize].width);
        if let Some(at) = closed {
            self.colons[*at as usize].own_closed = true;
        }
    }

    /// carve#6974: the anonymous div a bare run opens has its own closer when a later run closed it first.
    fn mark_own_closers(&self, lines: &mut [LineRec<'a>]) {
        for line in lines {
            if let Ok(at) = self
                .colons
                .binary_search_by_key(&line.body_start, |colon| colon.from)
            {
                let colon = &self.colons[at];
                line.own_closer = colon.kind == "div" && colon.own_closed;
            }
        }
    }

    fn open_colons(
        &mut self,
        boundaries: &[Vec<u32>],
        active: &mut Vec<u32>,
        next: &mut usize,
        body_start: usize,
        line_start: usize,
    ) {
        while self
            .colons
            .get(*next)
            .is_some_and(|colon| colon.from < body_start)
        {
            active.push(*next as u32);
            *next += 1;
        }
        let source = self.source;
        let colons = &self.colons;
        active.retain(|at| {
            let colon = &colons[*at as usize];
            if colon.closed && colon.end < line_start {
                return false;
            }
            if colon.end >= line_start.saturating_sub(1) {
                return true;
            }
            source.get(colon.end..line_start).is_some_and(|gap| {
                gap.bytes()
                    .all(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n' | b'>'))
            })
        });
        if active.is_empty() {
            return;
        }
        let owner = self.boundary_at(body_start, boundaries);
        for at in active.iter().rev() {
            if self.colons[*at as usize].owner == owner {
                self.line_colons.push(*at);
            }
        }
    }

    /// The record of a node, or `Skip` when no rule can select it; `block` and `inline` say whether a
    /// rule can select that node type, given its parent type for a block.
    pub fn node(
        &self,
        at: usize,
        block: &mut dyn FnMut(&'a str, &'a str) -> bool,
        inline: &mut dyn FnMut(&'a str, &'a str) -> bool,
    ) -> Node<'a> {
        let range = &self.ranges[at];
        let line_index = range.start_line.saturating_sub(1);
        if line_index >= self.lines.len() {
            return Node::Skip;
        }
        let kind = range.kind;
        if self.inline_held(range) {
            let text = text_at(self.source, range.start, range.end);
            if !inline(kind, text)
                || !((kind == "comment" && !range.form_block) || inline_kind(kind))
            {
                return Node::Skip;
            }
            let Some(leaf) = self.inline_leaf(range) else {
                return Node::Skip;
            };
            return Node::Inline(InlineRec {
                range: at as u32,
                kind,
                line_index,
                start: range.start,
                end: range.end,
                text,
                leaf,
                parent: self.holder_kind(range.holder),
            });
        }
        if matches!(kind, "soft_break" | "hard_break" | "line_break") {
            return Node::Skip;
        }
        let parent_kind = self.holder_kind(range.holder);
        if !block(kind, parent_kind) {
            return Node::Skip;
        }
        Node::Block(self.block_record(at, line_index))
    }

    /// The text leaf that holds an inline node.
    fn inline_leaf(&self, range: &Range) -> Option<&'a str> {
        let mut holder = range.holder;
        while let Some(up) = holder {
            let node = &self.holders[up as usize];
            if let Some(kind) = node
                .range
                .map(|range| self.kind(range))
                .filter(|kind| node.title || inline_leaf_kind(kind))
            {
                return Some(kind);
            }
            holder = node.up;
        }
        None
    }

    /// The text or soft break sibling right before (`back`) or after a node of those two types. They
    /// have no children, so it is a neighbouring range, whichever order the walk gave siblings.
    fn run_sibling(&self, at: usize, back: bool) -> Option<usize> {
        let range = &self.ranges[at];
        let index = if back {
            range.index.checked_sub(1)?
        } else {
            range.index + 1
        };
        [at.checked_sub(1), Some(at + 1)]
            .into_iter()
            .flatten()
            .find(|&near| {
                self.ranges.get(near).is_some_and(|other| {
                    other.holder == range.holder
                        && other.index == index
                        && matches!(other.kind, "text" | "soft_break")
                })
            })
    }

    /// C2-W-140: the text run that starts at a text or soft break node, the siblings of those two
    /// types next to it read as one record; none where the node continues a run.
    pub fn text_run(&self, at: usize) -> Option<InlineRec<'a>> {
        let range = &self.ranges[at];
        if !matches!(range.kind, "text" | "soft_break")
            || !self.inline_held(range)
            || self.run_sibling(at, true).is_some()
        {
            return None;
        }
        let line_index = range.start_line.saturating_sub(1);
        if line_index >= self.lines.len() {
            return None;
        }
        let mut last = at;
        while let Some(next) = self.run_sibling(last, false) {
            last = next;
        }
        let end = self.ranges[last].end;
        Some(InlineRec {
            range: at as u32,
            kind: "text_run",
            line_index,
            start: range.start,
            end,
            text: text_at(self.source, range.start, end),
            leaf: self.inline_leaf(range)?,
            parent: self.holder_kind(range.holder),
        })
    }

    fn block_record(&self, at: usize, line_index: usize) -> BlockRec<'a> {
        let range = &self.ranges[at];
        let kind = range.kind;
        let mut owner = range.holder;
        while self
            .holder_range(owner)
            .is_some_and(|r| self.kind(r) == "definition_list")
        {
            owner = self.up(owner);
        }
        let mut item_owner = owner;
        while self.holder_range(item_owner).is_some_and(|r| {
            matches!(
                self.kind(r),
                "admonition" | "directive" | "div" | "figure_group"
            )
        }) {
            item_owner = self.up(item_owner);
        }
        let item_owner = item_owner.filter(|_| {
            self.holder_range(item_owner)
                .is_some_and(|r| self.kind(r) == "list_item")
        });
        let quotes = self.quotes_at(range.holder);
        BlockRec {
            range: at as u32,
            kind,
            line_index,
            last_line_index: range
                .end_line
                .saturating_sub(1)
                .min(self.lines.len().saturating_sub(1)),
            quotes,
            opener_rule: opener_rule_kind(kind),
            opener_start: if range.has_attrs {
                opener_start(self.source, range.start, quotes)
            } else {
                range.start
            },
            column: OnceCell::new(),
            mark_column: OnceCell::new(),
            parent: range.holder,
            owner,
            item_owner,
        }
    }
}

/// The start of a footnote's marker and its line (carve#7137): the first line of its range that
/// opens with `[^` after indentation and quote marks; an attribute or comment line never does.
fn footnote_marker(source: &Source<'_>, start: usize, end: usize, line: usize) -> (usize, usize) {
    let text = source.text();
    let mut at = (start, line);
    while at.0 < end && at.1 < source.line_count() {
        let rest = text.get(at.0..source.line_range(at.1).1).unwrap_or("");
        let skip = rest.len() - rest.trim_start_matches(['\t', ' ', '>']).len();
        if rest.get(skip..).is_some_and(|r| r.starts_with("[^")) {
            return (at.0 + skip, at.1);
        }
        at = (source.line_range(at.1 + 1).0, at.1 + 1);
    }
    (start, line)
}

/// The facts of an attribute part that its value and the later parts of its owner give.
fn attribute_fact(
    part: &super::data_attrs::Part,
    name: F,
    semantic: crate::api::extensions::KeyList,
) -> Val<'static> {
    let key = part.kind == "key";
    let entry = || {
        semantic
            .iter()
            .find(|(name, _)| *name == part.key)
            .filter(|_| key)
    };
    match name {
        F::LastKey => Val::Bool(part.last_key),
        F::Kept => Val::Bool(part.kept),
        F::Semantic => Val::Bool(entry().is_some()),
        F::SemanticValue => Val::Bool(
            entry().is_some_and(|(_, value)| value.is_some())
                || (part.cite_on_quote && semantic.iter().any(|(name, _)| *name == "q")),
        ),
        F::Entries => Val::num(if key {
            super::data_attrs::entries(&part.value).0
        } else {
            0
        }),
        F::EntryTotal => Val::Num(if key {
            super::data_attrs::entries(&part.value).1
        } else {
            0
        }),
        _ => Val::Null,
    }
}

/// Of the records of a key in document order, the first; with `side` -1 the last that starts before
/// `start`, with 1 the first that starts after it (C2-W-141).
pub(super) fn pick(found: &[(usize, u32)], start: usize, side: i8) -> Option<u32> {
    let at = match side {
        0 => 0,
        -1 => found
            .partition_point(|(from, _)| *from < start)
            .checked_sub(1)?,
        _ => found.partition_point(|(from, _)| *from <= start),
    };
    found.get(at).map(|(_, record)| *record)
}
