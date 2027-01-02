impl<'a> Records<'a> {
    /// The first item's content column when a quoted line belongs to a list item
    /// that also contains the following line.
    pub fn quote_item_column(&self, previous: usize, current: usize) -> Option<usize> {
        let line = self.lines.get(current)?;
        let mut holder = self.lines.get(previous)?.leaf.and_then(|leaf| {
            self.ranges
                .get(leaf as usize)
                .and_then(|range| range.holder)
        });
        while let Some(at) = holder {
            let entry = self.holders.get(at as usize)?;
            if let Some(range) = entry.range.and_then(|id| self.ranges.get(id as usize))
                && range.kind == "list_item"
                // A column inside the quote counts from its mark (C2-B-003), so the owner is the item around the quote.
                && self.quotes_at(entry.up) <= line.quote_depth()
            {
                return (range.start_line <= current + 1 && range.end_line > current)
                    .then(|| self.owner(Some(at)).content);
            }
            holder = entry.up;
        }
        None
    }

    /// The parsed key, after the parser's label folding, of a footnote definition.
    pub fn footnote_key(&self, range: u32) -> Option<String> {
        match self.node_key(&self.tree_node(range), "key") {
            Val::Str(key) => Some(key.into_owned()),
            _ => None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        source: &'a str,
        positions: &'a Source<'a>,
        ranges: &'a [Range<'a>],
        holders: &'a [Holder],
        nodes: &'a dyn NodeTree,
        model: &'a [Line],
        tree: TreeFacts<'a>,
        extensions: Vec<String>,
    ) -> Self {
        let mut holder_quotes = Vec::with_capacity(holders.len());
        let mut holder_inline = Vec::with_capacity(holders.len());
        for holder in holders {
            let (quote, inline) = holder
                .range
                .map_or((false, false), |at| holder_flags(ranges[at as usize].kind));
            let up = holder.up.map(|up| up as usize);
            holder_quotes.push(up.map_or(0, |up| holder_quotes[up]) + usize::from(quote));
            holder_inline.push(up.is_some_and(|up| holder_inline[up]) || inline || holder.title);
        }
        let mut records = Self {
            source,
            positions,
            ranges,
            holders,
            // The walk records a node before its children, so the document range, if any, comes first.
            root: ranges
                .first()
                .filter(|range| range.path.is_empty())
                .map(|_| 0),
            lines: Vec::new(),
            colons: Vec::new(),
            line_colons: Vec::new(),
            holder_quotes,
            holder_inline,
            owners: (0..=holders.len()).map(|_| OnceCell::new()).collect(),
            nodes,
            lookups: RefCell::new(Vec::new()),
            guarded: RefCell::new(HashMap::new()),
            attributes: super::data_attrs::Table::default(),
            tree,
            extensions,
            layout: OnceCell::new(),
            tables: OnceCell::new(),
            line_nodes: OnceCell::new(),
            bracket_ends: OnceCell::new(),
            attribute_masks: OnceCell::new(),
            template_masks: OnceCell::new(),
            glob_slashes: OnceCell::new(),
            lookup_kinds: [OnceCell::new(), OnceCell::new()],
            formats: RefCell::new(Vec::new()),
            columns: RefCell::new(Vec::new()),
            rows: RefCell::new(Vec::new()),
        };
        records.build_lines(model);
        records
    }

    pub fn positions(&self) -> &'a Source<'a> {
        self.positions
    }

    fn kind(&self, range: u32) -> &'a str {
        self.ranges[range as usize].kind
    }

    /// Block quotes at or above a holder.
    fn quotes_at(&self, holder: Option<u32>) -> usize {
        holder.map_or(0, |at| self.holder_quotes[at as usize])
    }

    fn inline_held(&self, range: &Range) -> bool {
        range
            .holder
            .is_some_and(|at| self.holder_inline[at as usize])
    }

    /// The range of a holder; the document's is the root range.
    fn holder_range(&self, holder: Option<u32>) -> Option<u32> {
        holder.map_or(self.root, |at| self.holders[at as usize].range)
    }

    fn holder_kind(&self, holder: Option<u32>) -> &'a str {
        self.holder_range(holder)
            .map_or("document", |at| self.kind(at))
    }

    fn up(&self, holder: Option<u32>) -> Option<u32> {
        holder.and_then(|at| self.holders[at as usize].up)
    }

    pub fn id_text(&self, id: Option<u32>) -> &'a str {
        id.map_or("", |at| self.ranges[at as usize].path.as_str())
    }

    pub fn path_of(&self, range: u32) -> String {
        self.ranges[range as usize].path.as_str().to_owned()
    }

    /// The path of the node whose children hold a range.
    pub fn run_holder_path(&self, range: u32) -> String {
        self.holder_range(self.ranges[range as usize].holder)
            .map_or_else(String::new, |at| self.path_of(at))
    }

    /// The types of the blocks that hold a leaf, innermost first, then the document.
    pub fn ancestors(&self, leaf: Option<u32>) -> impl Iterator<Item = &'a str> + '_ {
        let mut holder = leaf.and_then(|at| self.ranges[at as usize].holder);
        let mut done = leaf.is_none();
        // A caption holds its own text, so the caption is the first block of the line.
        let caption = leaf
            .filter(|&at| self.ranges[at as usize].kind == "caption")
            .map(|_| "caption");
        caption.into_iter().chain(std::iter::from_fn(move || {
            while let Some(at) = holder {
                let node = &self.holders[at as usize];
                holder = node.up;
                if let Some(range) = node.range {
                    return Some(self.kind(range));
                }
            }
            if done {
                return None;
            }
            done = true;
            Some("document")
        }))
    }

    /// The ranges of the blocks that hold a range, innermost first, the document left out.
    fn holder_chain(&self, at: u32) -> impl Iterator<Item = u32> + '_ {
        let mut holder = self.ranges[at as usize].holder;
        std::iter::from_fn(move || {
            while let Some(up) = holder {
                let node = &self.holders[up as usize];
                holder = node.up;
                if node.range.is_some() {
                    return node.range;
                }
            }
            None
        })
    }

    /// The content and marker columns and the start line of the node at a holder's path.
    fn owner(&self, holder: Option<u32>) -> OwnerColumns {
        let slot = holder.map_or(0, |at| at as usize + 1);
        *self.owners[slot].get_or_init(|| self.owner_columns(holder))
    }

    fn owner_columns(&self, holder: Option<u32>) -> OwnerColumns {
        let kind = self.holder_kind(holder);
        let Some(range) = self
            .holder_range(holder)
            .map(|at| &self.ranges[at as usize])
        else {
            return OwnerColumns {
                content: 0,
                marker: None,
                start_line: 1,
            };
        };
        let quotes = self.quotes_at(self.up(holder));
        let source = self.positions;
        // carve#7137: a footnote starts at its marker line; an attribute line above it does not count.
        let (start, first) = if kind == "footnote" {
            footnote_marker(
                source,
                range.start,
                range.end,
                range.start_line.saturating_sub(1),
            )
        } else {
            (range.start, range.start_line.saturating_sub(1))
        };
        let marker = Some(column_of(source, start, quotes));
        let owner = |content| OwnerColumns {
            content,
            marker,
            start_line: first + 1,
        };
        if matches!(kind, "block_quote" | "document") {
            return owner(0);
        }
        if !matches!(kind, "list_item" | "footnote" | "definition_description") {
            return owner(column_of(source, range.start, quotes));
        }
        let marker_at = start - source.line_range(first).0;
        let suffix = source.line(first).get(marker_at..).unwrap_or("");
        let marker_len = match kind {
            "definition_description" => 1,
            "footnote" => suffix.find(':').map_or(0, |i| i + 1),
            _ if suffix.starts_with(['-', '*', '.']) => 1,
            _ => suffix.find(['.', ')']).map_or(0, |i| i + 1),
        };
        let bytes = self.source.as_bytes();
        let mut at = start + marker_len;
        // C2-B-101: only brace blocks glued to an item marker are its attributes.
        if kind == "list_item" {
            while self.source.get(at..).is_some_and(|s| s.starts_with('{')) {
                let Some(close) = self.source[at..].find(['}', '\n']) else {
                    break;
                };
                if bytes[at + close] != b'}' {
                    break;
                }
                at += close + 1;
            }
        }
        while bytes.get(at).is_some_and(|b| matches!(b, b' ' | b'\t')) {
            at += 1;
        }
        owner(column_of(source, at, quotes))
    }

    fn lazy(&self, index: usize) -> bool {
        let line = &self.lines[index];
        let Some(leaf) = line.leaf else {
            return false;
        };
        let range = &self.ranges[leaf as usize];
        let can_be_lazy = text_leaf(line.leaf_kind) && range.start_line != index + 1;
        if !can_be_lazy {
            return false;
        }
        let carried = quote_marks_space(line.text);
        if carried < line.quote_depth {
            return true;
        }
        let mut holder = range.holder;
        while let Some(at) = holder {
            let node = &self.holders[at as usize];
            if node.range.is_some_and(|range| {
                matches!(
                    self.kind(range),
                    "list_item" | "footnote" | "definition_description"
                )
            }) {
                return column_of(self.positions, line.body_start, carried)
                    < self.owner(holder).content;
            }
            holder = node.up;
        }
        false
    }

    /// `leaf_first` of a line.
    pub fn leaf_first(&self, index: usize) -> bool {
        self.lines[index]
            .leaf
            .is_some_and(|leaf| self.ranges[leaf as usize].start_line == index + 1)
    }

    /// `prev.leaf_id == leaf_id` of a line.
    pub fn prev_same_leaf(&self, index: usize) -> bool {
        index
            .checked_sub(1)
            .is_some_and(|prev| self.lines[prev].leaf == self.lines[index].leaf)
    }

    fn neighbor(&self, index: usize, name: F) -> Option<usize> {
        let line = &self.lines[index];
        let other = match name {
            F::Prev => index.checked_sub(1)?,
            F::Prev2 => index.checked_sub(2)?,
            F::Next => index + 1,
            F::Next2 => index + 2,
            F::LeafHead => {
                let leaf = &self.ranges[line.leaf? as usize];
                leaf.start_line.checked_sub(1)?
            }
            F::LeafNext => match line.leaf.map(|at| self.ranges[at as usize].end_line) {
                Some(last) if last > 0 => last,
                _ => index + 1,
            },
            _ => return None,
        };
        (other < self.lines.len()).then_some(other)
    }

    fn line_field(&self, index: usize, name: F) -> Val<'a> {
        let line = &self.lines[index];
        match name {
            F::Prev | F::Prev2 | F::Next | F::Next2 | F::LeafHead | F::LeafNext => self
                .neighbor(index, name)
                .map_or(Val::Null, |at| Val::Line(at as u32)),
            F::Number => Val::num(index + 1),
            F::Start => Val::num(line.start),
            F::End => Val::num(line.end),
            F::Text => Val::Str(Cow::Borrowed(line.text)),
            F::AttributeScanText => Val::Str(self.attribute_scan_text(index)),
            F::UnformedBracketPairEnds => Val::List(
                self.bracket_ends
                    .get_or_init(|| self.scan_bracket_ends())
                    .get(index)
                    .into_iter()
                    .flatten()
                    .map(|&at| Val::num(at))
                    .collect(),
            ),
            F::Body => Val::Str(Cow::Borrowed(line.body)),
            F::BodyStart => Val::num(line.body_start),
            F::BodyEnd => Val::num(line.body_start + line.body.len()),
            F::Shape => Val::Str(Cow::Borrowed(shape(line.body))),
            F::RawBody => Val::Str(Cow::Borrowed(trim_end(text_at(
                self.source,
                line.body_start,
                line.end,
            )))),
            _ => self.line_context(index, name),
        }
    }

    /// Bracket pairs are carried across soft lines of one text leaf.
    fn scan_bracket_ends(&self) -> Vec<Vec<usize>> {
        let mut result = Vec::with_capacity(self.lines.len());
        let value_masks = self.bracket_value_masks();
        let mut opens = 0usize;
        let mut previous_leaf = None;
        for (index, line) in self.lines.iter().enumerate() {
            if line.leaf != previous_leaf {
                opens = 0;
                previous_leaf = line.leaf;
            }
            let mut ends = Vec::new();
            if matches!(
                line.leaf_kind,
                "paragraph" | "caption" | "definition_term" | "heading" | "line" | "table_cell"
            ) {
                let scan_text = self.attribute_scan_text(index);
                let bytes = scan_text.as_bytes();
                let ranges = &value_masks[index];
                let mut mask_index = 0;
                let mut mask_end = 0;
                let mut at = 0;
                // Only a backslash or a bracket moves the scan, so it jumps between them.
                while let Some(found) = bytes
                    .get(at..)
                    .and_then(|rest| memchr::memchr3(b'\\', b'[', b']', rest))
                {
                    at += found;
                    while ranges.get(mask_index).is_some_and(|&(from, _)| from <= at) {
                        mask_end = mask_end.max(ranges[mask_index].1);
                        mask_index += 1;
                    }
                    if at < mask_end {
                        at += 1;
                        continue;
                    }
                    match bytes[at] {
                        b'\\' => at += 1,
                        b'[' => opens += 1,
                        b']' if opens > 0 => {
                            opens -= 1;
                            if bytes.get(at + 1) == Some(&b'{') {
                                ends.push(line.start + at + 1);
                            }
                        }
                        _ => {}
                    }
                    at += 1;
                }
            }
            result.push(ends);
        }
        result
    }

    /// The fields of a line that read its leaf, its quotes or its containers.
    fn line_context(&self, index: usize, name: F) -> Val<'a> {
        let line = &self.lines[index];
        let leaf = line.leaf.map(|at| &self.ranges[at as usize]);
        match name {
            F::Blank => Val::Bool(leaf.is_none() && line.body.is_empty()),
            F::Leaf => Val::Str(Cow::Borrowed(line.leaf_kind)),
            F::LeafId => Val::Id(line.leaf),
            F::LeafFirst => Val::Bool(leaf.is_some_and(|range| range.start_line == index + 1)),
            F::LeafStart => leaf.map_or(Val::Null, |range| Val::num(range.start)),
            F::Ancestors => Val::Ancestors(line.leaf),
            F::QuotePrefix => {
                Val::Bool(text_at(self.source, line.start, line.body_start).contains('>'))
            }
            F::QuoteDepth => Val::num(line.quote_depth),
            F::QuoteMarks => Val::num(line.quote_marks),
            F::Lazy => Val::Bool(self.lazy(index)),
            F::AttachedHere => Val::Bool(line.attached),
            F::ClosesContainer => Val::Bool(line.closes),
            F::OpenColon => Val::Colons(index as u32),
            _ => self.line_fields_150(index, name),
        }
    }

    /// The line fields of C2-W-149 and C2-W-150.
    fn line_fields_150(&self, index: usize, name: F) -> Val<'a> {
        match name {
            F::AncestorIds => Val::LineAncestorIds(self.lines[index].leaf),
            F::TableAbove => self.table_lines().above[index].map_or(Val::Null, Val::Line),
            F::TableBelow => self.table_lines().below[index].map_or(Val::Null, Val::Line),
            F::OwnCloser => Val::Bool(self.lines[index].own_closer),
            _ => Val::Null,
        }
    }

    fn table_lines(&self) -> &TableLines {
        self.tables.get_or_init(|| {
            let count = self.lines.len();
            let mut lines = TableLines {
                above: vec![None; count],
                below: vec![None; count],
            };
            let open = |index: usize| {
                let line = &self.lines[index];
                !trim_end(text_at(self.source, line.body_start, line.end)).starts_with("%%")
            };
            for (at, range) in self.ranges.iter().enumerate() {
                if range.kind != "table"
                    || range.start_line == 0
                    || self.source_format(at as u32) != "pipe"
                {
                    continue;
                }
                let first = range.start_line - 1;
                let last = range.end_line.max(range.start_line).min(count);
                let mut seen = None;
                for index in first..last {
                    lines.above[index] = seen;
                    if open(index) {
                        seen = Some(index as u32);
                    }
                }
                seen = None;
                for index in (first..last).rev() {
                    lines.below[index] = seen;
                    if open(index) {
                        seen = Some(index as u32);
                    }
                }
            }
            lines
        })
    }

    /// C2-W-157: the path of a finding on a line. Its leaf block, where a table row stands for its
    /// cells and a caption for the paragraph inside it; else the innermost block that holds it.
    pub fn line_path(&self, index: usize) -> String {
        let nodes = self.line_nodes.get_or_init(|| {
            let count = self.lines.len();
            let mut candidates: Vec<(bool, usize, u32)> = Vec::new();
            for (at, range) in self.ranges.iter().enumerate() {
                // The paragraph of a caption is held as inline content of the caption (C2-A-081).
                if range.start_line == 0
                    || Some(at as u32) == self.root
                    || (self.inline_held(range) && range.kind != "paragraph")
                    || matches!(range.kind, "table_cell" | "cell_paragraph")
                {
                    continue;
                }
                let leaf = matches!(
                    range.kind,
                    "paragraph"
                        | "definition_term"
                        | "heading"
                        | "line"
                        | "table_row"
                        | "code_block"
                        | "raw_block"
                        | "frontmatter"
                ) || (range.kind == "comment" && range.form_block);
                // A joined row has no tree node, only its pointer text.
                let depth = if range.joined {
                    range.path.as_str().len()
                } else {
                    range.path.len()
                };
                candidates.push((leaf, depth, at as u32));
            }
            // The best range paints its lines first; a line once painted is skipped, so nested
            // containers cost one pass per line, not one per level.
            candidates.sort_unstable_by(|a, b| b.cmp(a));
            let mut nodes: Vec<Option<u32>> = vec![None; count];
            let mut next: Vec<usize> = (0..=count).collect();
            for (.., at) in candidates {
                let range = &self.ranges[at as usize];
                let last = range.end_line.max(range.start_line).min(count);
                let mut line = skip_painted(&mut next, range.start_line - 1);
                while line < last {
                    nodes[line] = Some(at);
                    next[line] = line + 1;
                    line = skip_painted(&mut next, line + 1);
                }
            }
            nodes
        });
        nodes
            .get(index)
            .copied()
            .flatten()
            .map_or_else(String::new, |at| self.path_of(at))
    }

    fn source_format(&self, table: u32) -> &'static str {
        *memo(&self.formats, table, self.ranges.len(), || {
            let range = &self.ranges[table as usize];
            crate::api::layout::table_source_format(self.source, range.start, range.end)
        })
    }

    /// The source format of a table, or of the table that holds a row or cell.
    fn table_format(&self, at: u32) -> Val<'a> {
        let table = match self.kind(at) {
            "table" => Some(at),
            "table_row" | "table_cell" => {
                self.holder_chain(at).find(|&up| self.kind(up) == "table")
            }
            _ => None,
        };
        table.map_or(Val::Null, |table| {
            Val::Str(Cow::Borrowed(self.source_format(table)))
        })
    }

    /// The row of a row or cell record.
    fn row_of(&self, at: u32) -> Option<u32> {
        match self.kind(at) {
            "table_row" => Some(at),
            "table_cell" => self.holder_range(self.ranges[at as usize].holder),
            _ => None,
        }
    }

    /// The group that holds the row of a row or cell record.
    fn group_of(&self, at: u32) -> Val<'a> {
        self.row_of(at)
            .map(|row| self.holder_kind(self.ranges[row as usize].holder))
            .filter(|kind| matches!(*kind, "table_head" | "table_body" | "table_foot"))
            .map_or(Val::Null, |kind| Val::Str(Cow::Borrowed(kind)))
    }

    /// The position of the row of a row or cell record among the rows of its group: a comment is no row.
    fn row_index(&self, at: u32) -> Val<'a> {
        let Some(row) = self.row_of(at) else {
            return Val::Null;
        };
        Val::num(self.rows_before(row))
    }

    /// The rows before a node among its siblings, counted once per node: the nodes back to the first
    /// one already counted are filled in from there.
    fn rows_before(&self, node: u32) -> usize {
        let mut rows = self.rows.borrow_mut();
        if rows.len() < self.ranges.len() {
            rows.resize(self.ranges.len(), None);
        }
        if let Some(known) = rows[node as usize] {
            return known;
        }
        // The uncounted nodes before `node`, last one first; empty when the rows are read in order.
        let mut chain = Vec::new();
        let mut before = 0;
        let mut at = node;
        while let Some(prev) = self.ranges[at as usize].prev {
            if let Some(known) = rows[prev as usize] {
                before = known + usize::from(self.kind(prev) == "table_row");
                break;
            }
            chain.push(prev);
            at = prev;
        }
        for &at in chain.iter().rev() {
            rows[at as usize] = Some(before);
            before += usize::from(self.kind(at) == "table_row");
        }
        rows[node as usize] = Some(before);
        before
    }


}
