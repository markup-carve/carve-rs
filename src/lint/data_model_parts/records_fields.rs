impl<'a> Records<'a> {
    fn id_records(&self) -> &[IdRec<'a>] {
        &self.tree.ids
    }

    fn id_field(&self, at: u32, name: F) -> Val<'a> {
        let record = &self.id_records()[at as usize];
        match name {
            F::Id => Val::Str(record.id.clone()),
            F::Owner => Val::Str(Cow::Borrowed(record.owner)),
            F::HeadingText => record
                .heading_text
                .as_ref()
                .map_or(Val::Null, |text| Val::Str(Cow::Owned(text.clone()))),
            F::Rendered => Val::Bool(record.rendered),
            F::Xref => Val::Bool(record.xref),
            F::Index => Val::num(at as usize),
            F::Start => Val::num(record.start),
            F::Type => Val::Str(Cow::Borrowed("id")),
            _ => Val::Null,
        }
    }

    fn layout(&self) -> &Layout {
        self.layout.get_or_init(|| {
            let entries = self
                .tree
                .document
                .as_ref()
                .map(|document| crate::api::layout::entries(self.source, &document()))
                .unwrap_or_default();
            let mut by_path = HashMap::with_capacity(entries.len());
            for (at, entry) in entries.iter().enumerate() {
                if let Some(path) = entry.get("path").and_then(serde_json::Value::as_str) {
                    by_path.entry(path.to_owned()).or_insert(at as u32);
                }
            }
            Layout { entries, by_path }
        })
    }

    /// The layout entry of a block, by its range; its facts are read on demand.
    fn layout_entry(range: u32) -> Val<'a> {
        Val::Layout(range)
    }

    /// A fact of the layout entry of a block by name; absent where the entry does not have it (C2-L-014).
    /// The facts the rows read most are computed for the one block; any other comes from the whole layout.
    fn layout_key(&self, at: u32, key: &str) -> Val<'a> {
        let range = &self.ranges[at as usize];
        let item = matches!(
            range.kind,
            "list_item" | "footnote" | "definition_description"
        );
        let quotes = || self.quotes_at(range.holder);
        match key {
            "markerColumn" | "contentColumn" if item && !range.joined => {
                let (marker, content) = *memo(&self.columns, at, self.ranges.len(), || {
                    crate::api::layout::item_columns(
                        self.source,
                        range.kind,
                        range.start,
                        range.end,
                        quotes(),
                    )
                });
                let fact = if key == "markerColumn" {
                    marker
                } else {
                    content
                };
                return fact.map_or(Val::Null, Val::num);
            }
            "blankLinesAfter" if self.holder_kind(range.holder) == "list_item" && !range.joined => {
                let limit = self
                    .holder_range(range.holder)
                    .map_or(self.source.len(), |up| self.ranges[up as usize].end);
                return Val::num(crate::api::layout::blank_lines_after(
                    self.source,
                    range.end,
                    limit,
                    quotes(),
                ));
            }
            _ => {}
        }
        let path = range.path.as_str();
        let Some(&entry) = self.layout().by_path.get(path) else {
            return Val::Null;
        };
        match self.layout().entries[entry as usize].get(key) {
            Some(serde_json::Value::Number(n)) => Val::Num(n.as_i64().unwrap_or(0)),
            Some(serde_json::Value::String(text)) => Val::Str(Cow::Owned(text.clone())),
            Some(serde_json::Value::Bool(b)) => Val::Bool(*b),
            _ => Val::Null,
        }
    }

    /// `raw_ref` of a link or an image with a key, otherwise its text (C2-W-150).
    fn raw_ref(&self, at: u32) -> Val<'a> {
        let range = &self.ranges[at as usize];
        let keyed = self.tree.keyed.contains(&at);
        if !keyed || range.start >= range.end || range.end > self.source.len() {
            return Val::Str(Cow::Borrowed(text_at(self.source, range.start, range.end)));
        }
        Val::Str(Cow::Owned(crate::api::layout::raw_ref_text(
            self.source,
            range.kind,
            range.start,
            range.end,
            self.quotes_at(range.holder),
        )))
    }

    fn key_text(&self, at: u32) -> Val<'a> {
        let key = self.node_key(&self.tree_node(at), "key");
        let Val::Str(key) = key else { return Val::Null };
        if key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b' ')
        {
            return Val::Str(key);
        }
        let arena = crate::Arena::new();
        Val::Str(Cow::Owned(crate::resolve::heading_key_plain(&key, &arena)))
    }

    pub fn column_at(&self, at: usize, quotes: usize) -> usize {
        column_of(self.positions, at, quotes)
    }

    pub fn extensions(&self) -> Val<'a> {
        Val::List(
            self.extensions
                .iter()
                .map(|name| Val::Str(Cow::Owned(name.clone())))
                .collect(),
        )
    }

    /// C2-X-079: the registered extensions that generate ids; one outside the catalog counts.
    pub fn id_extensions(&self) -> Val<'a> {
        static NO_IDS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
        let no_ids = NO_IDS.get_or_init(|| {
            let catalog: serde_json::Value =
                serde_json::from_str(include_str!("../../../spec-data/extensions.json"))
                    .unwrap_or_default();
            catalog["extensions"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|row| row["ids"] != true)
                .filter_map(|row| row["name"].as_str().map(str::to_string))
                .collect()
        });
        Val::List(
            self.extensions
                .iter()
                .filter(|name| !no_ids.contains(name))
                .map(|name| Val::Str(Cow::Owned(name.clone())))
                .collect(),
        )
    }

    /// One step of a dotted path from a value.
    pub fn step(&self, found: &Val<'a>, seg: &Seg) -> Val<'a> {
        match seg {
            Seg::Field(name) => self.field(found, *name),
            Seg::At(index) => self.list_item(found, *index),
            Seg::AtEnd(back) => self
                .list_len(found)
                .checked_sub(*back)
                .map_or(Val::Null, |at| self.list_item(found, at)),
            Seg::Key(key) => self.node_key(found, key),
            Seg::Item => Val::Null,
        }
    }

    fn owner_field(&self, holder: Option<u32>, name: F) -> Val<'a> {
        match name {
            F::Type => Val::Str(Cow::Borrowed(self.holder_kind(holder))),
            F::ContentColumn => Val::num(self.owner(holder).content),
            F::MarkerColumn => self.owner(holder).marker.map_or(Val::Null, Val::num),
            F::StartLine => Val::num(self.owner(holder).start_line),
            _ => Val::Null,
        }
    }

    fn colon_field(&self, at: u32, name: F) -> Val<'a> {
        let colon = &self.colons[at as usize];
        match name {
            F::Width => Val::num(colon.width),
            F::Line => Val::num(colon.line),
            F::Column => Val::num(colon.column),
            F::Kind => Val::Str(Cow::Borrowed(colon.kind)),
            F::Start => Val::num(colon.from),
            _ => Val::Null,
        }
    }

    /// Builds the attribute records of the nodes that carry `attrs`.
    pub fn read_attributes(&mut self, values: &[crate::view::V<'_>]) {
        // The paragraph of a caption is a block: a brace block at its end belongs to its last inline node.
        let inline = |range: &Range| range.kind != "paragraph" && self.inline_held(range);
        let nodes = self
            .ranges
            .iter()
            .zip(values)
            .enumerate()
            // Consumed keys leave no `attrs` in the tree, so a block is read where its source opens
            // with a brace, an item or cell at its marker, and an inline node where it ends in one.
            .filter(|(_, (range, _))| {
                let bytes = self.source.as_bytes();
                // A text never takes a brace block; one it ends in is text.
                if matches!(range.kind, "document" | "text") || range.end <= range.start {
                    false
                } else if inline(range) {
                    bytes.get(range.end - 1) == Some(&b'}')
                } else {
                    matches!(range.kind, "list_item" | "table_cell")
                        || matches!(bytes.get(range.start), Some(b'{' | b':' | b'`'))
                }
            })
            .map(|(at, (range, value))| super::data_attrs::Node {
                range: at as u32,
                kind: range.kind,
                value: *value,
                start: range.start,
                end: range.end,
                inline: inline(range),
                lines: (range.start_line.saturating_sub(1)..range.end_line.max(range.start_line))
                    .map(|line| self.positions.line_range(line))
                    .collect(),
                quotes: self.quotes_at(range.holder),
            });
        self.attributes = super::data_attrs::build(self.source, nodes);
    }

    fn attribute_field(&self, at: u32, name: F) -> Val<'a> {
        let part = &self.attributes.parts[at as usize];
        let text = |value: &str| Val::Str(Cow::Owned(value.to_owned()));
        match name {
            F::Kind => Val::Str(Cow::Borrowed(part.kind)),
            F::Key => text(&part.key),
            F::Value => text(&part.value),
            F::Start => Val::num(part.start),
            F::End => Val::num(part.end),
            F::KeyEnd => Val::num(part.key_end),
            F::Text => Val::Str(Cow::Borrowed(text_at(self.source, part.start, part.end))),
            F::Index => Val::num(part.index),
            F::Owner => Val::AttrOwner(part.owner),
            _ => attribute_fact(part, name, self.semantic_keys()),
        }
    }

    /// C2-H-075 keys with those a registered `semanticSpan` adds.
    fn semantic_keys(&self) -> crate::api::extensions::KeyList {
        if self.extensions.iter().any(|e| e == "carve.semanticSpan") {
            crate::api::extensions::SEMANTIC_SPAN_KEYS.keys()
        } else {
            crate::html::CORE_SEMANTIC_KEYS
        }
    }

    fn owner_record_field(&self, at: u32, name: F) -> Val<'a> {
        let owner = &self.attributes.owners[at as usize];
        let range = &self.ranges[owner.range as usize];
        match name {
            F::Type => Val::Str(Cow::Borrowed(
                if range.kind == "comment" && range.form_block {
                    "comment_block"
                } else {
                    range.kind
                },
            )),
            F::Start => Val::num(owner.start),
            F::End => Val::num(owner.end),
            F::OpenerStart => Val::num(owner.opener_start),
            F::Node => self.tree_node(owner.range),
            F::Format => Val::Str(Cow::Borrowed(owner.format)),
            F::Columns => Val::num(owner.columns),
            F::HeadRows => Val::num(owner.rows[0]),
            F::BodyRows => Val::num(owner.rows[1]),
            F::FootRows => Val::num(owner.rows[2]),
            F::AlignOverlap => Val::Str(Cow::Owned(owner.align_overlap.clone())),
            F::ValignOverlap => Val::Str(Cow::Owned(owner.valign_overlap.clone())),
            _ => Val::Null,
        }
    }

    pub fn has_lookup(&self, id: usize) -> bool {
        self.lookups.borrow().get(id).is_some_and(Option::is_some)
    }

    pub fn store_lookup(&self, id: usize, index: LookupIndex) {
        let mut lookups = self.lookups.borrow_mut();
        if lookups.len() <= id {
            lookups.resize_with(id + 1, || None);
        }
        lookups[id] = Some(index);
    }

    pub fn guarded_found(&self, key: &GuardedKey) -> Option<GuardedMatches> {
        self.guarded.borrow().get(key).cloned()
    }

    pub fn store_guarded(&self, key: GuardedKey, found: GuardedMatches) {
        self.guarded.borrow_mut().insert(key, found);
    }

    pub fn lookup_list(&self, id: usize, key: &LookupKey) -> Vec<(usize, u32)> {
        self.lookups.borrow()[id]
            .as_ref()
            .and_then(|index| index.keys.get(key))
            .cloned()
            .unwrap_or_default()
    }

    /// Every record of a key, in document order (C2-W-150).
    pub fn lookup_all(&self, id: usize, key: &LookupKey) -> Vec<u32> {
        self.lookups.borrow()[id]
            .as_ref()
            .and_then(|index| index.keys.get(key))
            .map(|found| found.iter().map(|(_, record)| *record).collect())
            .unwrap_or_default()
    }

    /// The first record of a key, or the nearest one on the requested side (C2-W-141).
    pub fn lookup_at(&self, id: usize, key: &LookupKey, start: usize, side: i8) -> Option<u32> {
        let lookups = self.lookups.borrow();
        pick(lookups[id].as_ref()?.keys.get(key)?, start, side)
    }

    /// The records a lookup reads in document order, with their starts; a block or inline lookup that
    /// names no types reads every block or every inline node (C2-W-150).
    pub fn lookup_records(&self, over: LookupOver, types: &[&str]) -> Vec<(u32, usize)> {
        match over {
            LookupOver::Line => {
                return (0..self.lines.len())
                    .map(|at| (at as u32, self.lines[at].start))
                    .collect();
            }
            LookupOver::Id => {
                let mut found: Vec<_> = self
                    .id_records()
                    .iter()
                    .enumerate()
                    .map(|(at, record)| (at as u32, record.start))
                    .collect();
                found.sort_by(|a, b| {
                    a.1.cmp(&b.1).then_with(|| {
                        self.id_records()[a.0 as usize]
                            .id
                            .cmp(&self.id_records()[b.0 as usize].id)
                    })
                });
                return found;
            }
            LookupOver::Block | LookupOver::Inline => {}
        }
        let grouped = self.lookup_kinds(over == LookupOver::Inline);
        let mut found: Vec<(u32, usize, usize)> = Vec::new();
        for (first, records) in grouped.kinds.iter().zip(&grouped.records) {
            let kind = self.ranges[*first as usize].kind;
            let wanted = if types.is_empty() {
                kind != "document"
            } else {
                types.contains(&kind)
            };
            if wanted {
                found.extend(records.iter().map(|&at| {
                    let range = &self.ranges[at as usize];
                    (at, range.start, range.end)
                }));
            }
        }
        // Start, then outer before inner, then range order: the order of one pass over the ranges.
        found.sort_unstable_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)).then(a.0.cmp(&b.0)));
        found
            .into_iter()
            .map(|(at, start, _)| (at, start))
            .collect()
    }

    fn lookup_kinds(&self, inline: bool) -> &LookupKinds {
        self.lookup_kinds[usize::from(inline)].get_or_init(|| {
            let mut grouped = LookupKinds::default();
            let mut last: Option<(&str, usize)> = None;
            for (at, range) in self.ranges.iter().enumerate() {
                if range.start_line.saturating_sub(1) >= self.lines.len()
                    || self.inline_held(range) != inline
                {
                    continue;
                }
                let slot = match last {
                    Some((kind, slot)) if kind == range.kind => slot,
                    _ => {
                        let known = |first: &u32| self.ranges[*first as usize].kind == range.kind;
                        let slot = grouped.kinds.iter().position(known).unwrap_or_else(|| {
                            grouped.kinds.push(at as u32);
                            grouped.records.push(Vec::new());
                            grouped.kinds.len() - 1
                        });
                        last = Some((range.kind, slot));
                        slot
                    }
                };
                grouped.records[slot].push(at as u32);
            }
            grouped
        })
    }

    fn record_field(&self, at: u32, name: F) -> Val<'a> {
        let range = &self.ranges[at as usize];
        if self.inline_held(range) {
            return match name {
                F::Type => Val::Str(Cow::Borrowed(range.kind)),
                F::HasAttrs => Val::Bool(range.has_attrs),
                F::Start => Val::num(range.start),
                F::End => Val::num(range.end),
                F::Text => Val::Str(Cow::Borrowed(text_at(self.source, range.start, range.end))),
                F::Node => self.tree_node(at),
                F::RawRef => self.raw_ref(at),
                F::KeyText => self.key_text(at),
                F::Parent => Val::Str(Cow::Borrowed(self.holder_kind(range.holder))),
                F::Leaf => self
                    .inline_leaf(range)
                    .map_or(Val::Null, |leaf| Val::Str(Cow::Borrowed(leaf))),
                _ => Val::Null,
            };
        }
        let line_index = range.start_line.saturating_sub(1);
        let block = self.block_record(at as usize, line_index);
        self.block_field(&block, name)
    }

    pub fn field(&self, value: &Val<'a>, name: F) -> Val<'a> {
        match value {
            Val::Rec(at) => self.record_field(*at, name),
            Val::AttrOwner(at) => self.owner_record_field(*at, name),
            Val::Node(..) => self.node_key(value, super::data_runtime::field_name(name)),
            Val::Line(at) => self.line_field(*at as usize, name),
            Val::Owner(holder) => self.owner_field(*holder, name),
            Val::Colon(at) => self.colon_field(*at, name),
            Val::IdRec(at) => self.id_field(*at, name),
            Val::Layout(at) => self.layout_key(*at, super::data_runtime::field_name(name)),
            _ => Val::Null,
        }
    }

    pub fn subject_field(&self, subject: &Subject<'_, 'a>, name: F) -> Val<'a> {
        match subject {
            Subject::Line(at) => self.line_field(*at, name),
            Subject::Block(block) => self.block_field(block, name),
            Subject::Attribute(at) => self.attribute_field(*at, name),
            Subject::Inline(inline) => self.inline_field(inline, name),
        }
    }

    fn inline_field(&self, inline: &InlineRec<'a>, name: F) -> Val<'a> {
        match name {
            F::Node if inline.kind != "text_run" => self.tree_node(inline.range),
            F::Type => Val::Str(Cow::Borrowed(inline.kind)),
            F::Start => Val::num(inline.start),
            F::End => Val::num(inline.end),
            F::Text => Val::Str(Cow::Borrowed(inline.text)),
            F::TemplateText => Val::Str(self.template_text(inline)),
            F::GlobSlash => Val::Bool(self.glob_slash(inline)),
            F::Leaf => Val::Str(Cow::Borrowed(inline.leaf)),
            F::Parent => Val::Str(Cow::Borrowed(inline.parent)),
            F::RawRef if inline.kind != "text_run" => self.raw_ref(inline.range),
            F::KeyText if inline.kind != "text_run" => self.key_text(inline.range),
            _ => Val::Null,
        }
    }

    /// A key of an AST node: a scalar as a value, anything else as a node; absent is null.
    pub fn node_key(&self, value: &Val<'a>, key: &'static str) -> Val<'a> {
        if let Val::Layout(at) = value {
            return self.layout_key(*at, key);
        }
        self.node_step(value, Step::Key(key))
    }

    fn node_step(&self, value: &Val<'a>, step: Step) -> Val<'a> {
        let Val::Node(node) = value else {
            return Val::Null;
        };
        match self.nodes.step(*node, step) {
            Leaf::Absent => Val::Null,
            Leaf::Str(text) => Val::Str(Cow::Borrowed(text)),
            Leaf::Num(n) => Val::Num(n),
            Leaf::Bool(b) => Val::Bool(b),
            Leaf::Node(child) => Val::Node(child),
        }
    }

    fn tree_node(&self, range: u32) -> Val<'a> {
        self.nodes.root(range).map_or(Val::Null, Val::Node)
    }

    fn colon_ids(&self, line: u32) -> &[u32] {
        let (from, to) = self.lines[line as usize].colons;
        &self.line_colons[from as usize..to as usize]
    }

    pub fn list_len(&self, list: &Val<'a>) -> usize {
        match list {
            Val::Colons(line) => self.colon_ids(*line).len(),
            Val::Ancestors(leaf) | Val::LineAncestorIds(leaf) => self.ancestors(*leaf).count(),
            Val::Node(node) => self.nodes.len(*node).unwrap_or(0),
            Val::BlockAncestors(at) | Val::AncestorIds(at) => self.holder_chain(*at).count() + 1,
            Val::List(items) => items.len(),
            _ => 0,
        }
    }

    pub fn is_list(&self, value: &Val<'a>) -> bool {
        match value {
            Val::Node(node) => self.nodes.len(*node).is_some(),
            Val::Colons(_)
            | Val::Ancestors(_)
            | Val::BlockAncestors(_)
            | Val::AncestorIds(_)
            | Val::LineAncestorIds(_)
            | Val::List(_) => true,
            _ => false,
        }
    }

    /// The identities of the blocks of a line's `ancestors`, item by item (C2-W-150).
    fn line_ancestor_ids(&self, leaf: Option<u32>) -> impl Iterator<Item = i64> + '_ {
        let caption = leaf.filter(|&at| self.ranges[at as usize].kind == "caption");
        let chain = leaf.into_iter().flat_map(|at| self.holder_chain(at));
        caption
            .into_iter()
            .chain(chain)
            .map(i64::from)
            .chain(leaf.map(|_| -1))
    }

    pub fn list_item(&self, list: &Val<'a>, index: usize) -> Val<'a> {
        match list {
            Val::Colons(line) => self
                .colon_ids(*line)
                .get(index)
                .map_or(Val::Null, |at| Val::Colon(*at)),
            Val::Ancestors(leaf) => self
                .ancestors(*leaf)
                .nth(index)
                .map_or(Val::Null, |kind| Val::Str(Cow::Borrowed(kind))),
            Val::BlockAncestors(at) => self
                .holder_chain(*at)
                .map(|range| self.kind(range))
                .chain(["document"])
                .nth(index)
                .map_or(Val::Null, |kind| Val::Str(Cow::Borrowed(kind))),
            Val::AncestorIds(at) => self
                .holder_chain(*at)
                .map(i64::from)
                .chain([-1])
                .nth(index)
                .map_or(Val::Null, Val::Num),
            Val::LineAncestorIds(leaf) => self
                .line_ancestor_ids(*leaf)
                .nth(index)
                .map_or(Val::Null, Val::Num),
            Val::List(items) => items.get(index).cloned().unwrap_or(Val::Null),
            node @ Val::Node(..) => self.node_step(node, Step::Index(index)),
            _ => Val::Null,
        }
    }
}

