//! Mapping, table and mark helpers for saving editor documents.

use super::Error;
use super::IgnoredAttribute;
use super::Mapping;
use super::MappingEntry;
use super::kit::{
    self, array, attrs_of, carve_of, clean, str_of, tree_fields, type_of, typed, with,
};
use super::legacy::{self, Spelled};
use super::to_tree::Saver;
use super::to_tree::invalid;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

type Node = Map<String, Value>;
type Result<T> = std::result::Result<T, Error>;

/// The attributes each node and mark reads; any other attribute with a
/// value is reported as ignored.
pub(super) const READ: &[(&str, &[&str])] = &[
    ("heading", &["level"]),
    ("codeBlock", &["language"]),
    ("orderedList", &["start"]),
    ("taskItem", &["checked"]),
    ("tableCell", &["colspan", "rowspan"]),
    ("tableHeader", &["colspan", "rowspan"]),
    ("image", &["src", "alt", "title"]),
    ("link", &["href"]),
    ("carveAdmonition", &["kind"]),
    ("carveMath", &["value", "display"]),
    ("carveFootnoteRef", &["key"]),
    ("mention", &["mentionSuggestionChar"]),
    ("carveMention", &["mentionSuggestionChar"]),
    ("carveTag", &["mentionSuggestionChar"]),
    ("carveLiteral", &["content"]),
    ("carveCommentInline", &["content", "block", "delimited"]),
];

/// Values the kit's own extensions give every node or mark of a type, which
/// carry nothing to lose.
pub(super) const STOCK: &[(&str, &str, &str)] = &[
    ("link", "target", "_blank"),
    ("link", "rel", "noopener noreferrer nofollow"),
];

pub(super) const POINTER: &str = "$pointer";

pub(super) struct Row {
    pub(super) carve: Node,
    pub(super) cells: Vec<Node>,
    pub(super) pointer: String,
    pub(super) cell_pointers: Vec<String>,
    pub(super) section: usize,
}

pub(super) struct Leaf {
    pub(super) pm: Node,
    pub(super) pointer: String,
    pub(super) marks: Vec<Node>,
    pub(super) mark_pointers: Vec<String>,
    pub(super) keys: Vec<String>,
}

pub(super) struct Fresh {
    pub(super) order: usize,
    pub(super) key: String,
}

/// Marks a paragraph made of the inline nodes a 0.1 cell held directly.
pub(super) const RUN: &str = "$run";

/// The cell's children by content index. A run of inline nodes kept directly in a cell is one paragraph marked
/// [`RUN`], at the index of its first node.
pub(super) fn cell_content(content: Vec<Node>) -> Vec<(usize, Node)> {
    let mut out = Vec::new();
    let mut run: Option<(usize, Vec<Value>)> = None;
    for (at, child) in content.into_iter().enumerate() {
        if legacy::is_inline_leaf(child.get("type").and_then(Value::as_str).unwrap_or("")) {
            run.get_or_insert_with(|| (at, Vec::new()))
                .1
                .push(Value::Object(child));
            continue;
        }
        if let Some((first, nodes)) = run.take() {
            out.push((first, run_paragraph(nodes)));
        }
        out.push((at, child));
    }
    if let Some((first, nodes)) = run {
        out.push((first, run_paragraph(nodes)));
    }
    out
}

pub(super) fn run_paragraph(nodes: Vec<Value>) -> Node {
    let mut p = typed("paragraph");
    p.insert(RUN.into(), Value::Bool(true));
    p.insert("content".into(), Value::Array(nodes));
    p
}

pub(super) fn content(pm: &Node) -> Vec<Node> {
    kit::nodes(pm.get("content"))
}

pub(super) fn tag(mut node: Node, pointer: &str) -> Node {
    kit::or_insert(&mut node, POINTER, Value::String(pointer.into()));
    node
}

/// An empty paragraph with nothing carried is editor state (a placeholder, a
/// fresh line), not content.
pub(super) fn is_placeholder(pm: &Node) -> bool {
    if type_of(pm) != "paragraph" || !content(pm).is_empty() {
        return false;
    }
    carve_of(pm)
        .keys()
        .all(|k| matches!(k.as_str(), "$index" | "$literalCr"))
}

/// Whether `pm` holds anything but placeholders.
pub(super) fn filled(pm: &Node) -> bool {
    content(pm).iter().any(|c| !is_placeholder(c))
}

pub(super) fn text_of(pm: &Node) -> String {
    content(pm).iter().map(|c| str_of(c.get("text"))).collect()
}

/// A comment, raw block or frontmatter as it can be written after an edit: raw blocks and frontmatter end with a line
/// feed, and a comment of more than one line is a block comment.
pub(super) fn source_block(pm: &Node, ty: &str) -> Node {
    let carve = carve_of(pm);
    let mut node = with(typed(ty), tree_fields(&carve));
    // The text is the `value` attribute, or the content in JSON that keeps it editable in place.
    let attrs = attrs_of(pm);
    let mut value = match kit::text(&attrs, "value") {
        Some(value) => value.to_string(),
        None if content(pm).is_empty() && node.contains_key("value") => return node,
        None => text_of(pm),
    };
    if ty != "comment" {
        let cut = value.is_empty() || value.ends_with('\n');
        if !cut && kit::flag(&carve, "$newline") != Some(false) {
            value.push('\n');
        }
    } else if kit::flag(&carve, "$loose") != Some(true) {
        if value.contains('\n') {
            node.insert("form".into(), "block".into());
        } else if !kit::isset(&node, "form") {
            node.insert("form".into(), "line".into());
        }
        if kit::text(&node, "form") == Some("line") {
            value.truncate(value.trim_end_matches([' ', '\t']).len());
        }
    }
    node.insert("value".into(), value.into());
    node
}

pub(super) fn code_block(pm: &Node) -> Node {
    let carve = carve_of(pm);
    let mut node = with(typed("code_block"), tree_fields(&carve));
    let text = text_of(pm);
    let keep = kit::flag(&carve, "$newline") == Some(false) || text.ends_with('\n');
    let value = if keep { text } else { format!("{text}\n") };
    node.insert("value".into(), value.into());
    if let Some(Value::String(language)) = attrs_of(pm).get("language")
        && !language.is_empty()
    {
        node.insert("syntax".into(), Value::String(language.clone()));
    }
    node
}

pub(super) fn task_checked(task: Option<&Value>) -> bool {
    matches!(
        task.and_then(|t| t.get("mark")).and_then(Value::as_str),
        Some("x" | "X")
    )
}

pub(super) fn marker(pm: &Node, marker: Option<&Value>) -> Map<String, Value> {
    let ty = type_of(pm);
    let wanted = match ty.as_str() {
        "orderedList" => Some("ordered"),
        "bulletList" => Some("bullet"),
        _ => None,
    };
    let mut marker = kit::map(marker);
    if marker.is_empty()
        || wanted.is_some_and(|w| marker.get("kind").and_then(Value::as_str) != Some(w))
    {
        marker = default_marker(&ty);
    }
    let start = attrs_of(pm).get("start").cloned();
    if ty == "orderedList"
        && let Some(start) = start.filter(|s| s.is_i64() || s.is_u64())
        && Some(&start)
            != Some(
                marker
                    .get("start")
                    .filter(|v| !v.is_null())
                    .unwrap_or(&Value::from(1)),
            )
    {
        marker.insert("start".into(), start);
    }
    marker
}

pub(super) fn default_marker(ty: &str) -> Map<String, Value> {
    let pairs: &[(&str, &str)] = if ty == "orderedList" {
        &[("kind", "ordered"), ("style", "1"), ("delimiter", ".")]
    } else {
        &[("kind", "bullet"), ("char", "-")]
    };
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_string(), Value::String((*v).to_string())))
        .collect()
}

pub(super) fn section_type(section: &Node) -> Option<&str> {
    section.get("type").and_then(Value::as_str)
}

/// The index of the first entry `test` accepts, or -1.
pub(super) fn find(list: &[Node], test: impl Fn(&Node, i64) -> bool) -> i64 {
    list.iter()
        .enumerate()
        .find(|(i, s)| test(s, i64::try_from(*i).unwrap_or(i64::MAX)))
        .map_or(-1, |(i, _)| i64::try_from(i).unwrap_or(-1))
}

pub(super) fn body_after(sections: &[Node], index: i64) -> i64 {
    find(sections, |s, i| {
        i > index && section_type(s) == Some("table_body")
    })
}

pub(super) fn header_row(cells: &[Node]) -> bool {
    !cells.is_empty() && cells.iter().all(|c| type_of(c) == "tableHeader")
}

/// C2-B-178: in a table without a head, the number of leading rows of header
/// cells, which are the head. A row loaded so from a body stays there.
pub(super) fn leading_head(sections: &[Node], rows: &[Row]) -> usize {
    if find(sections, |s, _| section_type(s) == Some("table_head")) >= 0 {
        return 0;
    }
    rows.iter()
        .take_while(|row| {
            row.carve.get("$th") != Some(&Value::Bool(true)) && header_row(&row.cells)
        })
        .count()
}

/// The section each row goes to: a loaded row its own, a new row that of
/// the row before it.
pub(super) fn place(
    rows: &mut [Row],
    sections: &[Node],
    lead: usize,
    shift: i64,
    added: i64,
    head: i64,
) {
    let mut current = find(sections, |s, _| section_type(s) == Some("table_body"));
    if current < 0 {
        current = find(sections, |s, _| !s.contains_key("$node"));
    }
    let count = i64::try_from(sections.len()).unwrap_or(i64::MAX);
    for (index, row) in rows.iter_mut().enumerate() {
        let mut from = row
            .carve
            .get("$section")
            .filter(|v| v.is_i64() || v.is_u64())
            .and_then(Value::as_i64);
        if let Some(f) = from.as_mut() {
            if shift >= 0 && *f >= shift {
                *f += 1;
            }
            if added >= 0 && *f >= added {
                *f += 1;
            }
        }
        if index < lead {
            current = head;
        } else if let Some(f) = from.filter(|f| *f >= 0 && *f < count) {
            current = f;
        } else if usize::try_from(current)
            .ok()
            .and_then(|c| sections.get(c))
            .is_some_and(|s| section_type(s) == Some("table_head"))
            && !header_row(&row.cells)
        {
            current = body_after(sections, current);
        }
        // A row whose section is -1 has no place; PHP appends it under key -1, which no section reads.
        row.section = usize::try_from(current).unwrap_or(usize::MAX);
    }
}

/// Steps `column` past the columns a row span from above covers, with a `^`
/// mark cell for each.
pub(super) fn covered(
    below: &BTreeMap<usize, i64>,
    column: &mut usize,
    cells: &mut Vec<Node>,
    bare: bool,
) {
    while below.get(column).copied().unwrap_or(0) > 0 {
        if !bare {
            cells.push(mark_cell("rowspan"));
        }
        *column += 1;
    }
}

/// Pushes `cell` with its counts and, unless the spans are bare, the `<`
/// mark cells it covers; returns its columns and the rows it spans.
pub(super) fn spanned(
    mut cell: Node,
    pm_cell: &Node,
    left: i64,
    bare: bool,
    cells: &mut Vec<Node>,
) -> (usize, i64) {
    let attrs = attrs_of(pm_cell);
    let colspan = kit::span_count(attrs.get("colspan"));
    let mut rowspan = kit::span_count(attrs.get("rowspan")).min(left);
    if colspan > 1 && rowspan > 1 && !bare {
        rowspan = 1;
    }
    if colspan > 1 {
        cell.insert("colspan".into(), Value::from(colspan));
    }
    if rowspan > 1 {
        cell.insert("rowspan".into(), Value::from(rowspan));
    }
    cells.push(cell);
    let colspan = usize::try_from(colspan).unwrap_or(1);
    if !bare {
        for _ in 1..colspan {
            cells.push(mark_cell("colspan"));
        }
    }
    (colspan, rowspan)
}

pub(super) fn mark_cell(span: &str) -> Node {
    let mut cell = typed("table_cell");
    cell.insert("header".into(), Value::Bool(false));
    cell.insert("span".into(), Value::String(span.into()));
    cell.insert("children".into(), Value::Array(Vec::new()));
    cell
}

pub(super) fn table_sections(sections: &[Node], rows_of: Vec<Vec<Node>>) -> Vec<Node> {
    let mut children = Vec::new();
    for (section, mut rows) in sections.iter().zip(rows_of) {
        if let Some(node) = section.get("$node") {
            children.push(kit::map(Some(node)));
            continue;
        }
        let has_row = rows.iter().any(|r| type_of(r) == "table_row");
        if !has_row && section.get("$empty") != Some(&Value::Bool(true)) {
            continue;
        }
        rows.extend(kit::nodes(section.get("$after")));
        let mut node = tree_fields(section);
        node.insert(
            "type".into(),
            section
                .get("type")
                .filter(|v| !v.is_null())
                .cloned()
                .unwrap_or(Value::String("table_body".into())),
        );
        node.insert("children".into(), array(rows));
        children.push(node);
    }
    children
}

/// A mark's identity: the loaded node it came from, or for a mark the editor
/// added, its type and attributes.
pub(super) fn mark_key(mark: &Node, mapping: &Mapping) -> String {
    let attrs = mark.get("attrs").and_then(|value| value.as_object());
    let id = attrs
        .and_then(|attrs| attrs.get("carve"))
        .and_then(|value| value.as_object())
        .and_then(|carve| carve.get("$id"));
    match id {
        Some(Value::Null) | None => {
            let mut attrs = attrs_of(mark);
            if mapping.mark(&type_of(mark)).is_none()
                && let Some(url) = attrs.get("href").and_then(|href| href.as_str())
            {
                let url = destination(url, carve_of(mark).contains_key("key"));
                attrs.insert("href".into(), url.into());
            }
            format!("{}:{}", type_of(mark), Value::Object(attrs))
        }
        Some(id) => loaded_mark_key(&type_of(mark), id, attrs, mapping),
    }
}

fn append_key_attr(key: &mut String, name: &str, value: &str) {
    use std::fmt::Write;
    let _ = write!(key, ":{}:{name}:{}:{value}", name.len(), value.len());
}

fn loaded_mark_key(
    ty: &str,
    id: &impl std::fmt::Display,
    attrs: Option<&Node>,
    mapping: &Mapping,
) -> String {
    let mut key = format!("#{id}:{ty}");
    let Some(attrs) = attrs else { return key };
    match mapping.mark(ty) {
        Some(MappingEntry::Declared(declared)) => {
            for name in &declared.attributes {
                if let Some(value) = attrs.get(name).filter(|value| !value.is_null()) {
                    append_key_attr(&mut key, name, &kit::attribute_text(value));
                }
            }
        }
        Some(MappingEntry::Callback(callback)) => {
            for (name, value) in attrs {
                if name != "carve"
                    && !callback.ignored_attributes.contains(name)
                    && !value.is_null()
                {
                    append_key_attr(&mut key, name, &value.to_string());
                }
            }
        }
        None => {
            if let Some((_, owned)) = kit::by_name(kit::MARKS, ty) {
                for name in owned {
                    let Some(value) = attrs.get(*name).filter(|value| !value.is_null()) else {
                        continue;
                    };
                    let mut text = kit::attribute_text(value);
                    if *name == "href" && value.is_string() {
                        let carve = attrs.get("carve");
                        let reference = carve.is_some_and(|carve| carve.get("key").is_some());
                        text = destination(&text, reference);
                    }
                    append_key_attr(&mut key, name, &text);
                }
            }
        }
    }
    key
}

struct OpeningDepths<'a> {
    leaf: &'a Leaf,
    opened: &'a [String],
    used: Option<Vec<f64>>,
    next: usize,
}

impl<'a> OpeningDepths<'a> {
    fn new(leaf: &'a Leaf, opened: &'a [String]) -> Self {
        Self {
            leaf,
            opened,
            used: None,
            next: opened.len(),
        }
    }

    fn recorded(mark: &Node) -> Option<f64> {
        let value = mark.get("attrs")?.get("carve")?.get("$depth")?;
        value.as_f64().filter(|depth| depth.fract() == 0.0)
    }

    fn depth(&mut self, mark: &Node, mapping: &Mapping) -> f64 {
        if let Some(depth) = Self::recorded(mark) {
            return depth;
        }
        if mapping.mark(&type_of(mark)).is_none() {
            return f64::INFINITY;
        }
        self.host()
    }

    fn host(&mut self) -> f64 {
        let leaf = self.leaf;
        let opened = self.opened;
        let occupied = self.used.get_or_insert_with(|| {
            leaf.marks
                .iter()
                .zip(&leaf.keys)
                .filter(|(_, key)| !opened.contains(key))
                .filter_map(|(mark, _)| Self::recorded(mark))
                .collect()
        });
        while occupied.contains(
            &u32::try_from(self.next)
                .map(f64::from)
                .unwrap_or(f64::INFINITY),
        ) {
            self.next += 1;
        }
        let depth = self.next;
        self.next += 1;
        u32::try_from(depth).map(f64::from).unwrap_or(f64::INFINITY)
    }
}

/// The marks of `leaf` not open yet, in the order they open: the longest run
/// first, then the loaded depth.
pub(super) fn fresh(
    leaf: &Leaf,
    opened: &[String],
    run: &BTreeMap<String, usize>,
    mapping: &Mapping,
) -> Vec<Fresh> {
    let mut out: Vec<(Fresh, f64)> = Vec::new();
    let mut depths = OpeningDepths::new(leaf, opened);
    for (order, mark) in leaf.marks.iter().enumerate() {
        let Some(key) = leaf.keys.get(order) else {
            continue;
        };
        if opened.contains(key) {
            continue;
        }
        out.push((
            Fresh {
                order,
                key: key.clone(),
            },
            depths.depth(mark, mapping),
        ));
    }
    out.sort_by(|(a, da), (b, db)| {
        let ra = run.get(&a.key).copied().unwrap_or(0);
        let rb = run.get(&b.key).copied().unwrap_or(0);
        rb.cmp(&ra)
            .then(da.total_cmp(db))
            .then(a.order.cmp(&b.order))
    });
    out.into_iter().map(|(f, _)| f).collect()
}

pub(super) fn assemble(
    nodes: &[Node],
    kids: &BTreeMap<Option<usize>, Vec<usize>>,
    parent: Option<usize>,
) -> Vec<Node> {
    let mut out = Vec::new();
    for &id in kids.get(&parent).map_or(&[][..], Vec::as_slice) {
        let Some(node) = nodes.get(id) else { continue };
        let mut node = node.clone();
        if kids.contains_key(&Some(id)) {
            node.insert("children".into(), array(assemble(nodes, kids, Some(id))));
        }
        out.push(node);
    }
    out
}

pub(super) fn leaf_node(pm: &Node, pointer: &str, spelled: &mut Spelled) -> Result<Node> {
    let carve = carve_of(pm);
    let attrs = attrs_of(pm);
    let ty = type_of(pm);
    Ok(match ty.as_str() {
        "text" => text(pm),
        "hardBreak" => with(typed("hard_break"), tree_fields(&carve)),
        "carveSoftBreak" => with(typed("soft_break"), tree_fields(&carve)),
        "image" => image(pm),
        "carveMath" => {
            let mut node = with(typed("math"), tree_fields(&carve));
            kit::or_insert(
                &mut node,
                "display",
                Value::Bool(attrs.get("display") == Some(&Value::Bool(true))),
            );
            kit::or_insert(
                &mut node,
                "value",
                Value::String(str_of(attrs.get("value"))),
            );
            node
        }
        "carveFootnoteRef" => {
            let mut node = with(typed("footnote_ref"), tree_fields(&carve));
            kit::or_insert(&mut node, "key", Value::String(str_of(attrs.get("key"))));
            kit::or_insert(&mut node, "namespace", Value::String("footnote".into()));
            node
        }
        "carveInline" => kit::map(Some(&clean(&Value::Object(carve)))),
        _ => {
            if let Some(node) = spelled.leaf(pm) {
                return Ok(node);
            }
            return Err(invalid(
                pointer,
                format!("ProseMirrorToCarve: no Carve node for the ProseMirror inline \"{ty}\""),
            ));
        }
    })
}

pub(super) fn text(pm: &Node) -> Node {
    let value = Value::String(str_of(pm.get("text")));
    for mark in kit::nodes(pm.get("marks")) {
        if type_of(&mark) == "code" {
            let mut node = with(typed("code"), tree_fields(&carve_of(&mark)));
            kit::or_insert(&mut node, "value", value);
            return node;
        }
    }
    let mut node = typed("text");
    node.insert("value".into(), value);
    node
}

/// C2-I-067: a destination holds no whitespace, so it is spelled as an import spells it (C2-M-050). A lone CR is
/// no line ending (C2-B-010): a parsed destination can hold one and keeps it.
/// A reference keeps the address it resolved to, as a heading id can hold a space.
pub(super) fn destination(url: &str, reference: bool) -> String {
    if !reference && url.contains([' ', '\t', '\n']) {
        crate::import::spelled_url(url)
    } else {
        url.to_string()
    }
}

pub(super) fn image(pm: &Node) -> Node {
    let attrs = attrs_of(pm);
    let mut node = with(typed("image"), tree_fields(&carve_of(pm)));
    for (attr, key) in [("src", "src"), ("alt", "alt"), ("title", "tooltip")] {
        if let Some(Value::String(s)) = attrs.get(attr) {
            let text = if key == "src" {
                destination(s, node.contains_key("key"))
            } else {
                s.clone()
            };
            node.insert(key.into(), Value::String(text));
        }
    }
    // An editor image with no alt text is what `![](src)` parses to; the tree
    // schema wants `alt` unless the image is decorative.
    if !node.contains_key("alt") && node.get("decorative") != Some(&Value::Bool(true)) {
        node.insert("alt".into(), Value::String(String::new()));
    }
    node
}

/// The Carve attributes of a declared node or mark: its class, and each
/// declared attribute with a value as a key/value pair.
pub(super) fn mapped_attrs(class: &str, attributes: &[String], attrs: &Node) -> Map<String, Value> {
    let mut key_values = Vec::new();
    for name in attributes {
        if let Some(value) = attrs.get(name).filter(|v| !v.is_null()) {
            key_values.push(Value::Array(vec![
                Value::String(name.clone()),
                Value::String(kit::attribute_text(value)),
            ]));
        }
    }
    let mut out = Map::new();
    out.insert(
        "classes".into(),
        Value::Array(vec![Value::String(class.into())]),
    );
    if !key_values.is_empty() {
        out.insert("keyValues".into(), Value::Array(key_values));
    }
    out
}

/// The tree with the role on every paragraph that its content gives on
/// read-back (C2-B-157, C2-B-158). The saved tree leaves `role` as the kit
/// does; the source must not lose it.
pub(super) fn with_roles(node: &mut Value) {
    match node {
        Value::Object(map) => {
            for value in map.values_mut() {
                with_roles(value);
            }
            if kit::text(map, "type") == Some("paragraph") {
                with_role(map);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(with_roles),
        _ => {}
    }
}

/// A paragraph that holds one image or one display math, and no other node
/// but blank text and comment lines, reads as an image or math paragraph.
pub(super) fn with_role(node: &mut Node) {
    node.remove("role");
    let Some(Value::Array(children)) = node.get_mut("children") else {
        return;
    };
    let blank = |child: &Value| {
        child.get("type").and_then(Value::as_str) == Some("text")
            && child
                .get("value")
                .and_then(Value::as_str)
                .is_some_and(|v| v.trim_matches([' ', '\t']).is_empty())
    };
    let kept: Vec<&Value> = children.iter().filter(|c| !blank(c)).collect();
    // A figure's image or formula may have comment lines behind it, each after a soft break.
    let field = |node: &Value, key: &str, value: &str| node.get(key).is_some_and(|v| v == value);
    let comments = |rest: &[&Value]| {
        rest.chunks(2).all(|pair| match pair {
            [soft, comment] => {
                field(soft, "type", "soft_break")
                    && field(comment, "type", "comment")
                    && field(comment, "form", "line")
            }
            _ => false,
        })
    };
    let role = match kept.as_slice() {
        [only, rest @ ..] if comments(rest) => match only.get("type").and_then(Value::as_str) {
            Some("image") => Some("image"),
            Some("math") if only.get("display") == Some(&Value::Bool(true)) => Some("math"),
            _ => None,
        },
        _ => None,
    };
    if let Some(role) = role {
        // The blank text around the one image or math is not part of the
        // role paragraph's source.
        children.retain(|c| !blank(c));
        node.insert("role".into(), role.into());
    }
}

impl Saver {
    pub(super) fn collect_ignored(&mut self, pm: &Node, path: &str) {
        let ty = type_of(pm);
        let attrs = attrs_of(pm);
        let read = self.reads(&ty, &attrs, path);
        for (attribute, value) in &attrs {
            if attribute == "carve" || value.is_null() || read.contains(attribute) {
                continue;
            }
            if STOCK
                .iter()
                .any(|(t, a, v)| *t == ty && a == attribute && value.as_str() == Some(*v))
            {
                continue;
            }
            self.ignored.push(IgnoredAttribute {
                path: path.to_string(),
                node_type: ty.clone(),
                attribute: attribute.clone(),
                value: value.clone(),
            });
        }
        // A `^` below a cell of more than one column joins nothing (C2-B-172), so such a cell keeps only its columns.
        if (ty == "tableCell" || ty == "tableHeader")
            && kit::span_count(attrs.get("colspan")) > 1
            && kit::span_count(attrs.get("rowspan")) > 1
        {
            self.ignored.push(IgnoredAttribute {
                path: path.to_string(),
                node_type: ty.clone(),
                attribute: "rowspan".into(),
                value: attrs.get("rowspan").cloned().unwrap_or(Value::Null),
            });
        }
        for (index, mark) in kit::nodes(pm.get("marks")).iter().enumerate() {
            self.collect_ignored(mark, &format!("{path}/marks/{index}"));
        }
        for (index, child) in content(pm).iter().enumerate() {
            self.collect_ignored(child, &format!("{path}/content/{index}"));
        }
    }
}
