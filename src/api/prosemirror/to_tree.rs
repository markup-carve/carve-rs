//! ProseMirror JSON to a tree.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::kit::{
    self, array, attrs_of, carve_of, clean, str_of, tree_fields, type_of, typed, with,
};
use super::legacy::Spelled;
use super::node::{ast_from_map, ast_to_map, pm_from_map, pm_to_map};
use super::pointer::{PointerOrigins, ast_children_with_paths_mut};
use super::to_tree_helpers::{
    Leaf, POINTER, READ, RUN, Row, assemble, body_after, cell_content, code_block, content,
    covered, destination, filled, find, fresh, image, is_placeholder, leading_head, leaf_node,
    mapped_attrs, mark_key, marker, place, section_type, source_block, spanned, table_sections,
    tag, task_checked, with_roles,
};
use super::{
    Callback, Context, Error, IgnoredAttribute, Mapping, MappingEntry, Placement,
    ProseMirrorOptions, sealed,
};

type Node = Map<String, Value>;
type Result<T> = std::result::Result<T, Error>;

pub(super) struct Saved {
    pub(super) tree: Value,
    pub(super) origins: Vec<Option<usize>>,
    pub(super) pointers: BTreeMap<String, String>,
    pub(super) ignored: Vec<IgnoredAttribute>,
}

pub(super) struct Saver {
    mapping: Arc<Mapping>,
    pointers: BTreeMap<String, String>,
    pub(super) ignored: Vec<IgnoredAttribute>,
    spelled: Spelled,
}

pub(super) fn invalid(pointer: &str, reason: String) -> Error {
    Error::prosemirror_document(pointer, reason)
}

impl Saver {
    pub(super) fn new(options: &ProseMirrorOptions) -> Self {
        Self {
            mapping: Arc::new(options.mapping.clone()),
            pointers: BTreeMap::new(),
            ignored: Vec::new(),
            spelled: Spelled::default(),
        }
    }

    pub(super) fn save(mut self, doc: &Value) -> Result<Saved> {
        let Some(doc) = doc.as_object().filter(|d| type_of(d) == "doc") else {
            return Err(invalid(
                "",
                "ProseMirrorToCarve expects a ProseMirror doc node".into(),
            ));
        };
        let mut children = Vec::new();
        let mut origins = Vec::new();
        for (at, pm) in content(doc).iter().enumerate() {
            if is_placeholder(pm) {
                continue;
            }
            let Some(node) = self.block(pm, &format!("/content/{at}"))? else {
                continue;
            };
            children.push(node);
            origins.push(
                carve_of(pm)
                    .get("$index")
                    .and_then(Value::as_u64)
                    .and_then(|i| usize::try_from(i).ok()),
            );
        }
        let mut tree = typed("document");
        tree.insert("astVersion".into(), Value::String("3.0".into()));
        for (k, v) in tree_fields(&carve_of(doc)) {
            tree.insert(k, v);
        }
        tree.insert("children".into(), array(children));
        tree.insert(POINTER.into(), Value::String(String::new()));
        self.pointers.clear();
        let mut tree = Value::Object(tree);
        // A loaded role stays in `carve` after an edit; the content decides it. Before the pointers, since it drops
        // blank text.
        with_roles(&mut tree);
        self.strip(&mut tree, "");
        self.ignored.clear();
        self.collect_ignored(doc, "");
        Ok(Saved {
            tree,
            origins,
            pointers: self.pointers,
            ignored: self.ignored,
        })
    }

    /// Moves each node's `$pointer` into the pointers under its tree path.
    fn strip(&mut self, node: &mut Value, path: &str) {
        let Value::Object(map) = node else { return };
        if let Some(pointer) = map.remove(POINTER) {
            self.pointers
                .insert(path.to_string(), str_of(Some(&pointer)));
        }
        ast_children_with_paths_mut(map, path, &mut |value, child_path| {
            self.strip_child(value, &child_path);
        });
    }

    fn strip_child(&mut self, value: &mut Value, path: &str) {
        if value.get("type").and_then(|kind| kind.as_str()).is_some() {
            self.strip(value, path);
        } else if let Some(children) = value.as_array_mut() {
            for (index, child) in children.iter_mut().enumerate() {
                if child.get("type").and_then(|kind| kind.as_str()).is_some() {
                    self.strip(child, &format!("{path}/{index}"));
                }
            }
        }
    }

    /// The attributes a node or mark reads: a declared mapping its own, a
    /// callback all of them.
    pub(super) fn reads(&mut self, ty: &str, attrs: &Node, path: &str) -> Vec<String> {
        let is_mark = path
            .rsplit_once("/marks/")
            .is_some_and(|(_, tail)| !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()));
        let host = if is_mark {
            self.mapping.mark(ty)
        } else {
            self.mapping.node(ty)
        };
        match host {
            Some(MappingEntry::Declared(d)) => d.attributes.clone(),
            Some(MappingEntry::Callback(c)) => attrs
                .keys()
                .filter(|key| !c.ignored_attributes.contains(*key))
                .cloned()
                .collect(),
            None if kit::CODE_BLOCKS.iter().any(|(_, name)| *name == ty) => {
                let text = kit::text(attrs, "value").map(|_| "value".to_string());
                text.into_iter().collect()
            }
            None => {
                let mut read: Vec<String> = READ
                    .iter()
                    .find(|(t, _)| *t == ty)
                    .map(|(_, r)| r.iter().map(|s| (*s).to_string()).collect())
                    .unwrap_or_default();
                read.extend(self.spelled.carried(ty, attrs));
                read
            }
        }
    }

    fn blocks(&mut self, content: &[Node], base: &str, offset: usize) -> Result<Vec<Node>> {
        let mut out = Vec::new();
        for (index, pm) in content.iter().enumerate() {
            if is_placeholder(pm) {
                continue;
            }
            if let Some(node) = self.block(pm, &format!("{base}/content/{}", index + offset))? {
                out.push(node);
            }
        }
        Ok(out)
    }

    fn block(&mut self, pm: &Node, pointer: &str) -> Result<Option<Node>> {
        let mapping = Arc::clone(&self.mapping);
        let node = match mapping.node(&type_of(pm)) {
            Some(host) => Some(self.save_mapped(pm, host, Placement::Block, pointer)?),
            None => self.block_of(pm, pointer)?,
        };
        Ok(node.map(|n| tag(n, pointer)))
    }

    fn block_of(&mut self, pm: &Node, pointer: &str) -> Result<Option<Node>> {
        let ty = type_of(pm);
        let carve = carve_of(pm);
        if ty == kit::MEDIA || kit::by_name(kit::TEXTBLOCKS, &ty).is_some() {
            return self.textblock(pm, pointer).map(Some);
        }
        if kit::by_name(kit::CONTAINERS, &ty).is_some() {
            return self.container(pm, pointer).map(Some);
        }
        if let Some((code, _)) = kit::CODE_BLOCKS.iter().find(|(_, n)| *n == ty) {
            return Ok(Some(source_block(pm, code)));
        }
        self.other_block(pm, &ty, carve, pointer)
    }

    fn other_block(
        &mut self,
        pm: &Node,
        ty: &str,
        carve: Node,
        pointer: &str,
    ) -> Result<Option<Node>> {
        Ok(Some(match ty {
            "carveCaptioned" => return self.captioned(pm, pointer),
            "carveBlock" => {
                let mut carve = carve;
                carve.remove("$index");
                kit::map(Some(&clean(&Value::Object(carve))))
            }
            "codeBlock" => code_block(pm),
            "horizontalRule" => with(typed("thematic_break"), tree_fields(&carve)),
            "bulletList" | "orderedList" | "taskList" => return self.list_node(pm, pointer),
            "carveDefinitionList" => self.mixed(pm, "definition_list", pointer)?,
            "carveLineBlock" => self.mixed(pm, "line_block", pointer)?,
            "table" => self.table(pm, pointer)?,
            // A block image, as Tiptap's Image extension makes by default, is an image paragraph (C2-A-136, C2-H-020).
            "image" => {
                let mut node = typed("paragraph");
                node.insert("role".into(), "image".into());
                node.insert("children".into(), array(vec![tag(image(pm), pointer)]));
                node
            }
            _ => {
                return Err(invalid(
                    pointer,
                    format!("ProseMirrorToCarve: no Carve node for the ProseMirror node \"{ty}\""),
                ));
            }
        }))
    }

    /// The tree node of a host node.
    fn save_mapped(
        &mut self,
        pm: &Node,
        entry: &MappingEntry,
        position: Placement,
        pointer: &str,
    ) -> Result<Node> {
        let ty = type_of(pm);
        let content = content(pm);
        let entry = match entry {
            MappingEntry::Callback(Callback { to_tree, .. }) => {
                let Some(to_tree) = to_tree else {
                    return Err(invalid(
                        pointer,
                        format!(
                            "ProseMirrorToCarve: the mapping of the ProseMirror node \"{ty}\" has no toTree"
                        ),
                    ));
                };
                let mut ctx = Ctx {
                    saver: self,
                    position,
                    pointer: pointer.to_string(),
                    origins: PointerOrigins::default(),
                };
                let editor = pm_from_map(pm).map_err(|e| e.at_prosemirror_pointer(pointer))?;
                let node =
                    to_tree(&editor, &mut ctx).map_err(|e| e.at_prosemirror_pointer(pointer))?;
                let mut mapped =
                    ast_to_map(&node).map_err(|e| e.at_prosemirror_pointer(pointer))?;
                ctx.origins.restore(&mut mapped);
                return Ok(mapped);
            }
            MappingEntry::Declared(entry) => entry,
        };
        if entry.position != position {
            return Err(invalid(
                pointer,
                format!(
                    "ProseMirrorToCarve: the ProseMirror node \"{ty}\" is mapped to a {} and cannot stand as {}",
                    entry.position.tree_type(),
                    if position == Placement::Block {
                        "a block"
                    } else {
                        "an inline"
                    }
                ),
            ));
        }
        if !entry.content && !content.is_empty() {
            return Err(invalid(
                pointer,
                format!(
                    "ProseMirrorToCarve: the ProseMirror node \"{ty}\" has content; map it with content: true"
                ),
            ));
        }
        let mut node = typed(position.tree_type());
        node.insert(
            "attrs".into(),
            Value::Object(mapped_attrs(&entry.class, &entry.attributes, &attrs_of(pm))),
        );
        let children = if position == Placement::Block {
            self.blocks(&content, pointer, 0)?
        } else {
            self.inlines(&content, pointer)?
        };
        node.insert("children".into(), array(children));
        Ok(node)
    }

    /// Definition lists and line blocks.
    fn mixed(&mut self, pm: &Node, ty: &str, pointer: &str) -> Result<Node> {
        let mut node = with(typed(ty), tree_fields(&carve_of(pm)));
        let children = self.blocks(&content(pm), pointer, 0)?;
        kit::or_insert(&mut node, "children", array(children));
        Ok(node)
    }

    fn captioned(&mut self, pm: &Node, pointer: &str) -> Result<Option<Node>> {
        let content = content(pm);
        let mut node = match content.first() {
            Some(first) => self.block(first, &format!("{pointer}/content/0"))?,
            None => None,
        };
        let caption = content.get(1);
        // An empty caption the editor made (to fill the wrapper) is no caption.
        let empty = caption
            .is_none_or(|c| carve_of(c).get("$empty") != Some(&Value::Bool(true)) && !filled(c));
        if let (Some(node), Some(caption), false) = (node.as_mut(), caption, empty)
            && let Some(caption) = self.block(caption, &format!("{pointer}/content/1"))?
        {
            node.insert("caption".into(), Value::Object(caption));
        }
        Ok(node)
    }

    fn textblock(&mut self, pm: &Node, pointer: &str) -> Result<Node> {
        // `carveMedia` is the one textblock outside the table, since a paragraph renders as `paragraph`.
        let (tree, owned) =
            kit::by_name(kit::TEXTBLOCKS, &type_of(pm)).unwrap_or(("paragraph", &[]));
        let carve = carve_of(pm);
        let ty = carve
            .get("$type")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or(Value::String(tree.into()));
        let mut node = Map::new();
        node.insert("type".into(), ty);
        let mut node = with(node, tree_fields(&carve));
        let attrs = attrs_of(pm);
        for key in owned {
            if kit::isset(&attrs, key) {
                node.insert(
                    (*key).into(),
                    attrs.get(*key).cloned().unwrap_or(Value::Null),
                );
            }
        }
        let children = self.inlines(&content(pm), pointer)?;
        node.insert("children".into(), array(children));
        Ok(node)
    }

    fn container(&mut self, pm: &Node, pointer: &str) -> Result<Node> {
        let Some((tree, owned)) = kit::by_name(kit::CONTAINERS, &type_of(pm)) else {
            return Ok(typed("div"));
        };
        let mut node = with(typed(tree), tree_fields(&carve_of(pm)));
        let attrs = attrs_of(pm);
        for key in owned {
            if kit::isset(&attrs, key) {
                node.insert(
                    (*key).into(),
                    attrs.get(*key).cloned().unwrap_or(Value::Null),
                );
            }
        }
        let mut content = content(pm);
        let mut offset = 0;
        if content.first().is_some_and(|c| type_of(c) == "carveTitle") {
            let title_node = content.remove(0);
            let title =
                self.inlines(&self::content(&title_node), &format!("{pointer}/content/0"))?;
            if !title.is_empty() {
                node.insert("title".into(), array(title));
            }
            offset = 1;
        }
        let children = self.blocks(&content, pointer, offset)?;
        node.insert("children".into(), array(children));
        Ok(node)
    }

    fn list_node(&mut self, pm: &Node, pointer: &str) -> Result<Option<Node>> {
        let fields = tree_fields(&carve_of(pm));
        // An item with nothing in it is what Enter or a toggle leaves behind, unless it was loaded empty.
        let items: Vec<(usize, Node)> = content(pm)
            .into_iter()
            .enumerate()
            .filter(|(_, item)| {
                carve_of(item).get("$empty") == Some(&Value::Bool(true)) || filled(item)
            })
            .collect();
        if items.is_empty() {
            return Ok(None);
        }
        let mut node = typed("list");
        node.insert("spacing".into(), Value::String("tight".into()));
        let mut node = with(node, fields.clone());
        node.insert(
            "marker".into(),
            Value::Object(marker(pm, fields.get("marker"))),
        );
        let mut children = Vec::with_capacity(items.len());
        for (at, item) in &items {
            let at_pointer = format!("{pointer}/content/{at}");
            let child = self.list_item(item, &at_pointer)?;
            children.push(tag(child, &at_pointer));
        }
        node.insert("children".into(), array(children));
        Ok(Some(node))
    }

    fn list_item(&mut self, item: &Node, pointer: &str) -> Result<Node> {
        let item_fields = tree_fields(&carve_of(item));
        let mut child = with(typed("list_item"), item_fields.clone());
        if type_of(item) == "taskItem" {
            let checked = attrs_of(item).get("checked") == Some(&Value::Bool(true));
            if !item_fields.contains_key("task") || task_checked(item_fields.get("task")) != checked
            {
                let mut task = Map::new();
                task.insert(
                    "mark".into(),
                    Value::String(if checked { "x" } else { " " }.into()),
                );
                child.insert("task".into(), Value::Object(task));
            }
        }
        let children = self.blocks(&content(item), pointer, 0)?;
        child.insert("children".into(), array(children));
        Ok(child)
    }

    fn table(&mut self, pm: &Node, pointer: &str) -> Result<Node> {
        let carve = carve_of(pm);
        let mut sections = kit::nodes(carve.get("$sections"));
        if sections.is_empty() {
            sections.push(typed("table_body"));
        }
        let mut rows = Vec::new();
        for (at, row) in content(pm).iter().enumerate() {
            let mut cells = Vec::new();
            let mut cell_pointers = Vec::new();
            for (index, cell) in content(row).into_iter().enumerate() {
                if carve_of(&cell).get("$pad") != Some(&Value::Bool(true)) || filled(&cell) {
                    cell_pointers.push(format!("{pointer}/content/{at}/content/{index}"));
                    cells.push(cell);
                }
            }
            rows.push(Row {
                carve: carve_of(row),
                cells,
                pointer: format!("{pointer}/content/{at}"),
                cell_pointers,
                section: 0,
            });
        }
        let lead = leading_head(&sections, &rows);
        let mut shift = 0;
        if lead > 0 {
            shift = find(&sections, |s, _| !s.contains_key("$node")).max(0);
            sections.insert(usize::try_from(shift).unwrap_or(0), typed("table_head"));
        }
        // A body row added after a head that has no body behind it needs one; loaded rows keep their sections.
        let head = find(&sections, |s, _| section_type(s) == Some("table_head"));
        let mut added = -1;
        if head >= 0 && body_after(&sections, head) < 0 {
            sections.insert(usize::try_from(head + 1).unwrap_or(0), typed("table_body"));
            added = head + 1;
        }
        place(
            &mut rows,
            &sections,
            lead,
            if lead > 0 { shift } else { -1 },
            added,
            head,
        );
        let mut rows_of: Vec<Vec<Node>> = vec![Vec::new(); sections.len()];
        let bare = carve.get("$bareSpans") == Some(&Value::Bool(true));
        let width = self.span_rows(&rows, bare, &mut rows_of)?;
        let mut node = with(typed("table"), tree_fields(&carve));
        node.insert("children".into(), array(table_sections(&sections, rows_of)));
        let mut columns: Vec<Value> = match node.get("columns") {
            Some(Value::Array(c)) => c.iter().take(width).cloned().collect(),
            Some(Value::Object(c)) => c.values().take(width).cloned().collect(),
            _ => Vec::new(),
        };
        while columns.len() < width {
            columns.push(Value::Object(typed("table_column")));
        }
        node.insert("columns".into(), Value::Array(columns));
        Ok(node)
    }

    /// Saves the rows into `rows_of`; returns the width of the widest row. A
    /// span becomes the cell's counts and the mark cells it covers (C2-B-172
    /// to C2-B-174).
    fn span_rows(
        &mut self,
        placed: &[Row],
        bare: bool,
        rows_of: &mut [Vec<Node>],
    ) -> Result<usize> {
        let mut below: BTreeMap<usize, i64> = BTreeMap::new();
        let mut width = 0;
        for (index, row) in placed.iter().enumerate() {
            if index > 0
                && placed
                    .get(index - 1)
                    .is_some_and(|p| p.section != row.section)
            {
                below.clear();
            }
            let left = placed
                .iter()
                .skip(index)
                .take_while(|p| p.section == row.section)
                .count();
            let left = i64::try_from(left).unwrap_or(i64::MAX);
            let mut cells: Vec<Node> = Vec::new();
            let mut column = 0usize;
            for (at, pm_cell) in row.cells.iter().enumerate() {
                covered(&below, &mut column, &mut cells, bare);
                let cell_pointer = row.cell_pointers.get(at).cloned().unwrap_or_default();
                let cell = self.cell(pm_cell, &cell_pointer)?;
                let (colspan, rowspan) = spanned(cell, pm_cell, left, bare, &mut cells);
                if rowspan > 1 {
                    for offset in 0..colspan {
                        below.insert(column + offset, rowspan);
                    }
                }
                column += colspan;
            }
            covered(&below, &mut column, &mut cells, bare);
            width = width.max(column);
            for v in below.values_mut() {
                *v = (*v - 1).max(0);
            }
            let Some(out) = rows_of.get_mut(row.section) else {
                continue;
            };
            for comment in kit::nodes(row.carve.get("$before")) {
                out.push(comment);
            }
            let mut table_row = with(typed("table_row"), tree_fields(&row.carve));
            kit::or_insert(&mut table_row, "children", array(cells));
            kit::or_insert(&mut table_row, POINTER, Value::String(row.pointer.clone()));
            out.push(table_row);
        }
        Ok(width)
    }

    fn cell(&mut self, pm: &Node, pointer: &str) -> Result<Node> {
        let content = cell_content(content(pm));
        let single = content.iter().filter(|(_, c)| !is_placeholder(c)).count() == 1;
        let mut children = Vec::new();
        for (at, child) in &content {
            if is_placeholder(child) {
                continue;
            }
            let node = if child.contains_key(RUN) {
                let mut p = typed("paragraph");
                let inlines = self.inlines_at(&self::content(child), pointer, *at)?;
                p.insert("children".into(), array(inlines));
                Some(tag(p, pointer))
            } else {
                self.block(child, &format!("{pointer}/content/{at}"))?
            };
            let Some(mut node) = node else {
                continue;
            };
            let inline = matches!(type_of(child).as_str(), "paragraph" | "image");
            if inline && !carve_of(child).contains_key("$type") && single {
                node.insert("type".into(), Value::String("cell_paragraph".into()));
                node.remove("role");
            }
            children.push(node);
        }
        // A cell the editor created empty still needs content; an empty cell reads as one empty cell paragraph.
        if children.is_empty() && carve_of(pm).get("$empty") != Some(&Value::Bool(true)) {
            let mut p = typed("cell_paragraph");
            p.insert("children".into(), Value::Array(Vec::new()));
            children.push(p);
        }
        let mut fields = tree_fields(&carve_of(pm));
        fields.remove("colspan");
        fields.remove("rowspan");
        let mut node = with(typed("table_cell"), fields);
        node.insert("header".into(), Value::Bool(type_of(pm) == "tableHeader"));
        node.insert("children".into(), array(children));
        node.insert(POINTER.into(), Value::String(pointer.into()));
        Ok(node)
    }

    /// Rebuilds the nested inline containers from the marks of each leaf: a
    /// longer run opens outside a shorter one.
    fn inlines(&mut self, content: &[Node], base: &str) -> Result<Vec<Node>> {
        self.inlines_at(content, base, 0)
    }

    /// [`Self::inlines`] of content that starts at `offset` in the node at `base`.
    fn inlines_at(&mut self, content: &[Node], base: &str, offset: usize) -> Result<Vec<Node>> {
        let leaves = self.leaves(content, base, offset);
        let mut runs: Vec<BTreeMap<String, usize>> = vec![BTreeMap::new(); leaves.len()];
        for index in (0..leaves.len()).rev() {
            let next = runs.get(index + 1).cloned().unwrap_or_default();
            if let (Some(leaf), Some(run)) = (leaves.get(index), runs.get_mut(index)) {
                for key in &leaf.keys {
                    run.insert(key.clone(), 1 + next.get(key).copied().unwrap_or(0));
                }
            }
        }
        // The nodes in order of creation; a container's children are the ids under it in kids, None is the root.
        let mut built: Vec<Node> = Vec::new();
        let mut kids: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
        kids.insert(None, Vec::new());
        let mut stack: Vec<(String, usize)> = Vec::new();
        let mapping = Arc::clone(&self.mapping);
        for (index, leaf) in leaves.iter().enumerate() {
            let keep = stack
                .iter()
                .take_while(|(key, _)| leaf.keys.contains(key))
                .count();
            stack.truncate(keep);
            let opened: Vec<String> = stack.iter().map(|(k, _)| k.clone()).collect();
            let run = runs.get(index).cloned().unwrap_or_default();
            for entry in fresh(leaf, &opened, &run, &mapping) {
                let id = built.len();
                let mark = leaf.marks.get(entry.order).cloned().unwrap_or_default();
                let pointer = leaf
                    .mark_pointers
                    .get(entry.order)
                    .cloned()
                    .unwrap_or_default();
                let node = self.mark_node(&mark, &pointer)?;
                built.push(tag(node, &pointer));
                kids.entry(stack.last().map(|(_, id)| *id))
                    .or_default()
                    .push(id);
                kids.insert(Some(id), Vec::new());
                stack.push((entry.key, id));
            }
            let id = built.len();
            let node = match mapping.node(&type_of(&leaf.pm)) {
                Some(host) => self.save_mapped(&leaf.pm, host, Placement::Inline, &leaf.pointer)?,
                None => leaf_node(&leaf.pm, &leaf.pointer, &mut self.spelled)?,
            };
            built.push(tag(node, &leaf.pointer));
            kids.entry(stack.last().map(|(_, id)| *id))
                .or_default()
                .push(id);
        }
        Ok(assemble(&built, &kids, None))
    }

    /// Each inline node with its pointer and the marks that wrap it.
    fn leaves(&self, content: &[Node], base: &str, offset: usize) -> Vec<Leaf> {
        let mut leaves = Vec::with_capacity(content.len());
        for (at, pm) in content.iter().enumerate() {
            let pointer = format!("{base}/content/{}", at + offset);
            if Spelled::is_nameless(pm) && self.mapping.node(&type_of(pm)).is_none() {
                continue;
            }
            let mut marks = Vec::new();
            let mut mark_pointers = Vec::new();
            for (index, mark) in kit::nodes(pm.get("marks")).into_iter().enumerate() {
                if type_of(&mark) != "code" {
                    mark_pointers.push(format!("{pointer}/marks/{index}"));
                    marks.push(mark);
                }
            }
            let keys = marks
                .iter()
                .map(|mark| mark_key(mark, &self.mapping))
                .collect();
            leaves.push(Leaf {
                pm: pm.clone(),
                pointer,
                marks,
                mark_pointers,
                keys,
            });
        }
        leaves
    }

    fn mark_node(&mut self, mark: &Node, pointer: &str) -> Result<Node> {
        let ty = type_of(mark);
        let mapping = Arc::clone(&self.mapping);
        if let Some(host) = mapping.mark(&ty) {
            return self.save_mapped_mark(mark, host, pointer);
        }
        let Some((tree, owned)) = kit::by_name(kit::MARKS, &ty) else {
            return Err(invalid(
                pointer,
                format!("ProseMirrorToCarve: no Carve node for the ProseMirror mark \"{ty}\""),
            ));
        };
        let mut node = with(typed(tree), tree_fields(&carve_of(mark)));
        let attrs = attrs_of(mark);
        for key in owned {
            if kit::isset(&attrs, key) {
                let mut value = attrs.get(*key).cloned().unwrap_or(Value::Null);
                if *key == "href"
                    && let Some(url) = value.as_str()
                {
                    value = destination(url, node.contains_key("key")).into();
                }
                node.insert((*key).into(), value);
            }
        }
        node.insert("children".into(), Value::Array(Vec::new()));
        Ok(node)
    }

    fn save_mapped_mark(
        &mut self,
        mark: &Node,
        entry: &MappingEntry,
        pointer: &str,
    ) -> Result<Node> {
        let mut node = match entry {
            MappingEntry::Declared(d) => {
                let mut node = typed("span");
                node.insert(
                    "attrs".into(),
                    Value::Object(mapped_attrs(&d.class, &d.attributes, &attrs_of(mark))),
                );
                node
            }
            MappingEntry::Callback(Callback { to_tree, .. }) => {
                let Some(to_tree) = to_tree else {
                    return Err(invalid(
                        pointer,
                        format!(
                            "ProseMirrorToCarve: the mapping of the ProseMirror mark \"{}\" has no toTree",
                            type_of(mark)
                        ),
                    ));
                };
                let mut ctx = Ctx {
                    saver: self,
                    position: Placement::Inline,
                    pointer: String::new(),
                    origins: PointerOrigins::default(),
                };
                let editor = pm_from_map(mark).map_err(|e| e.at_prosemirror_pointer(pointer))?;
                let node =
                    to_tree(&editor, &mut ctx).map_err(|e| e.at_prosemirror_pointer(pointer))?;
                let mut mapped =
                    ast_to_map(&node).map_err(|e| e.at_prosemirror_pointer(pointer))?;
                ctx.origins.restore(&mut mapped);
                mapped
            }
        };
        node.insert("children".into(), Value::Array(Vec::new()));
        Ok(node)
    }
}

/// The callback context of the saver: `blocks` and `inlines` save
/// ProseMirror content.
struct Ctx<'s> {
    saver: &'s mut Saver,
    position: Placement,
    pointer: String,
    origins: PointerOrigins,
}

impl sealed::Sealed for Ctx<'_> {}

impl Context for Ctx<'_> {
    type Input = super::PmNode;
    type Output = crate::api::ast::Node;

    fn position(&self) -> Placement {
        self.position
    }

    fn blocks(&mut self, children: &[Self::Input]) -> Result<Vec<Self::Output>> {
        let nodes = children.iter().map(pm_to_map).collect::<Result<Vec<_>>>()?;
        let saved = self.saver.blocks(&nodes, &self.pointer, 0)?;
        self.typed_children(saved)
    }

    fn inlines(&mut self, children: &[Self::Input]) -> Result<Vec<Self::Output>> {
        let nodes = children.iter().map(pm_to_map).collect::<Result<Vec<_>>>()?;
        let saved = self.saver.inlines(&nodes, &self.pointer)?;
        self.typed_children(saved)
    }
}

impl Ctx<'_> {
    fn typed_children(&mut self, saved: Vec<Node>) -> Result<Vec<crate::api::ast::Node>> {
        saved
            .into_iter()
            .map(|raw| {
                let typed = ast_from_map(&raw)?;
                self.origins.remember(ast_to_map(&typed)?, raw);
                Ok(typed)
            })
            .collect()
    }
}
