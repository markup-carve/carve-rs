//! Blocks of HTML to block nodes (C2-M-011 to C2-M-043, C2-M-059 to C2-M-064).

use super::alt::{is_block_image, is_wrapped_image, join_alt_lines};
use super::attrs::{
    self, Attrs, Mapped, Treatment, class_list, dropped_attribute, is_carrier, is_raw_span,
};
use super::dom::{Id, Kind};
use super::figure_repair::FIGURE_ORIGIN;
use super::inline::{
    coalesce, footnote_key, node, paragraph, parent, soft_text, ty, with, with_role,
};
use super::line_ends::{LineEnds, Part, parts_at_breaks};
use super::notes::{has_footnote_marker, is_footnote_section};
use super::value::{Map, Value, arr, obj};
use super::{Code, Cx};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reader {
    Block,
    DocumentChild,
}

fn html_integer(value: Option<&str>) -> Option<i64> {
    let v = value?;
    let rest = v.trim_start_matches([' ', '\t', '\n', '\r']);
    let (sign, digits) = match rest.as_bytes().first() {
        Some(b'-') => (-1, rest.get(1..).unwrap_or("")),
        Some(b'+') => (1, rest.get(1..).unwrap_or("")),
        _ => (1, rest),
    };
    let end = digits.bytes().take_while(u8::is_ascii_digit).count();
    let number: i64 = digits.get(..end).filter(|d| !d.is_empty())?.parse().ok()?;
    // Number.isSafeInteger
    (number < (1 << 53)).then_some(sign * number)
}

pub(super) fn html_span(value: Option<&str>, maximum: i64) -> Option<i64> {
    html_integer(value)
        .filter(|&n| n > 1)
        .map(|n| n.min(maximum))
}

/// C2-H-020: a bare image is a block image; C2-H-102: a paragraph of one
/// display formula has the role `math`.
fn run_paragraph(children: Vec<Value>) -> Value {
    if is_block_image(&children) {
        return with_role("paragraph", "image", children);
    }
    if let [only] = children.as_slice()
        && ty(only) == "math"
        && only["display"] == true
        // C2-B-198: a math block is one display math line, so a formula with a line break stays a plain paragraph.
        && !only["value"].as_str().is_some_and(|v| v.contains(['\n', '\r']))
    {
        return with_role("paragraph", "math", children);
    }
    paragraph(children)
}

const ADMONITION_KINDS: &[&str] = &[
    "note", "tip", "warning", "danger", "info", "success", "example", "quote",
];
const DIRECTIVE_KINDS: &[&str] = &[
    "bibliography",
    "footnotes",
    "glossary",
    "index",
    "references",
    "toc",
];
const SCOPES: &[&str] = &["col", "row", "colgroup", "rowgroup"];
const VALIGNS: &[&str] = &["top", "middle", "bottom", "baseline"];
const ALIGNS: &[&str] = &["left", "right", "center"];
// C2-M-031, C2-B-219: a start lies between 0 and 999999999.
const MAX_START: i64 = 999_999_999;

struct Titled {
    title: Option<Vec<Value>>,
    label: Option<String>,
    rest: Vec<Id>,
}

impl Titled {
    fn apply(&self, m: &mut Map) {
        if let Some(t) = &self.title {
            m.insert("title".into(), Value::Array(t.clone()));
        }
        if let Some(l) = &self.label {
            m.insert("groupLabel".into(), l.clone().into());
        }
    }
}

fn is_kind(kinds: &[&str], value: Option<&str>) -> bool {
    value.is_some_and(|v| kinds.contains(&v))
}

/// The heading id a section or heading carries (C2-H-114).
#[derive(Default)]
struct HeadingId {
    authored: Option<String>,
}

impl Cx {
    fn is_phrasing(&self, id: Id) -> bool {
        self.dom.is_text(id)
            || (self.dom.is_element(id)
                && !attrs::is_block_element(&self.dom, id)
                && !self.dom.is(id, "img"))
    }

    /// C2-M-065: a comment and a raw element.
    fn is_raw(&self, id: Id) -> bool {
        self.dom.is_comment(id)
            || (self.dom.is_element(id)
                && (attrs::treatment(&self.dom, id) == Treatment::Raw
                    || is_raw_span(&self.dom, id)))
    }

    /// Exception C2-M-013: a run of only images, whitespace and comments,
    /// holding at least one image. An `unwrap` element stands for its
    /// children and a `drop` element counts as nothing (C2-M-056), so a
    /// `<picture>` is its `<img>`.
    fn is_image_run(&self, nodes: &[Id]) -> bool {
        self.run_images(nodes).is_some_and(|n| n > 0)
    }

    fn run_images(&self, nodes: &[Id]) -> Option<usize> {
        let mut images = 0;
        for &n in nodes {
            if self.dom.is_blank(n) || self.dom.is_comment(n) {
                continue;
            }
            if !self.dom.is_element(n) {
                return None;
            }
            if self.dom.is(n, "img") {
                images += 1;
                continue;
            }
            match attrs::treatment(&self.dom, n) {
                Treatment::Unwrap => images += self.run_images(self.dom.children(n))?,
                Treatment::Drop => {}
                _ => return None,
            }
        }
        Some(images)
    }

    fn read(&mut self, id: Id, reader: Reader) -> Vec<Value> {
        match reader {
            Reader::Block => self.block(id),
            Reader::DocumentChild => self.document_child(id),
        }
    }

    fn flush(&mut self, run: &[Id], host: Id, reader: Reader, out: &mut Vec<Value>) {
        let solid: Vec<Id> = run
            .iter()
            .copied()
            .filter(|&n| !self.dom.is_blank(n))
            .collect();
        if solid.is_empty() {
            return;
        }
        // C2-M-013: a run of images and comments is one image paragraph per
        // image; C2-M-065: raw nodes alone are blocks.
        let all_raw = solid.iter().all(|&n| self.is_raw(n));
        if all_raw || self.is_image_run(&solid) {
            for n in solid {
                out.extend(self.read(n, reader));
            }
            return;
        }
        let mut all = Vec::new();
        for &n in run {
            all.extend(self.inline(n));
        }
        let children = self.coalesce_sourced(all);
        let children = self.normalize_breaks(children, host);
        let children = self.trim_inline_edges_from(children, host, run);
        if !children.is_empty() {
            if self.dom.is(host, "li") {
                self.bare_items.insert(host);
            }
            out.push(run_paragraph(children));
        }
    }

    /// The blocks of a flow: a run of text and inline elements is one paragraph (C2-M-012).
    pub(crate) fn flow_of(&mut self, nodes: &[Id], host: Id, reader: Reader) -> Vec<Value> {
        let mut out = Vec::new();
        let mut run: Vec<Id> = Vec::new();
        for &n in nodes {
            if self.is_phrasing(n) || self.dom.is(n, "img") || self.dom.is_comment(n) {
                run.push(n);
            } else {
                self.flush(&run, host, reader, &mut out);
                run.clear();
                out.extend(self.read(n, reader));
            }
        }
        self.flush(&run, host, reader, &mut out);
        out
    }

    fn block_children(&mut self, id: Id) -> Vec<Value> {
        let nodes = self.kids(id);
        self.flow_of(&nodes, id, Reader::Block)
    }

    fn document_child(&mut self, id: Id) -> Vec<Value> {
        if !self.dom.is_element(id) {
            return self.block(id);
        }
        if self.dom.is(id, "template")
            && let Some(t) = self.abbreviation_template(id)
        {
            return t;
        }
        if self.dom.is(id, "section") {
            return self.section(id, Reader::DocumentChild);
        }
        if matches!(self.dom.tag(id), Some("html" | "body")) {
            self.wrapper_attributes(id);
            let nodes = self.kids(id);
            return self.flow_of(&nodes, id, Reader::DocumentChild);
        }
        self.block(id)
    }

    /// C2-M-004: of `<html>` and `<body>` only `lang` and `dir` reach the document.
    fn wrapper_attributes(&mut self, id: Id) {
        let tag = self.dom.tag_name(id);
        for (name, value) in self.dom.attrs(id).to_vec() {
            if name != "lang" && name != "dir" && dropped_attribute(&name, &value).is_none() {
                self.report(
                    id,
                    Code::AttributeDropped,
                    format!("Attribute {name} of {tag} dropped"),
                );
            }
        }
    }

    fn block(&mut self, id: Id) -> Vec<Value> {
        if self.dom.is_text(id) {
            if self.dom.is_blank(id) {
                return Vec::new();
            }
            let children = soft_text(self.dom.text(id));
            let children = self.normalize_breaks(children, id);
            let children = self.trim_inline_edges(children, id);
            return vec![paragraph(children)];
        }
        if self.dom.is_comment(id) {
            return if self.keeps_raw(id) {
                vec![self.raw_block(id)]
            } else {
                Vec::new()
            };
        }
        if self.dom.is_element(id) {
            return self.block_element(id);
        }
        self.report(id, Code::ElementDropped, "Doctype dropped");
        Vec::new()
    }

    /// C2-M-065: a raw block value ends with a line feed (C2-A-045).
    fn raw_block(&self, id: Id) -> Value {
        let mut value = self.raw_value(id);
        if !value.ends_with('\n') {
            value.push('\n');
        }
        obj! { "type" => "raw_block", "format" => "html", "value" => value }
    }

    fn treated_block(&mut self, id: Id) -> Option<Vec<Value>> {
        let kind = attrs::treatment(&self.dom, id);
        let tag = self.dom.tag_name(id);
        if kind == Treatment::Drop {
            if &*tag == "head" {
                return Some(self.head(id));
            }
            self.drop_element(id);
            return Some(Vec::new());
        }
        if kind == Treatment::Raw || is_raw_span(&self.dom, id) {
            return Some(self.raw_element(id));
        }
        if kind == Treatment::Unwrap || attrs::is_orphan(&self.dom, id) {
            if &*tag != "html" && &*tag != "body" {
                self.report(id, Code::ElementMapped, format!("HTML {tag} unwrapped"));
            }
            return Some(self.block_children(id));
        }
        if kind != Treatment::Div {
            return None;
        }
        self.report(id, Code::ElementMapped, format!("HTML {tag} read as a div"));
        let children = self.div_children(id);
        let mapped = self.plain_attrs(id);
        Some(vec![with("div", children, &mapped)])
    }

    /// C2-M-059: the first `<summary>` of a `<details>` and the `<legend>` of a
    /// `<fieldset>` are its first paragraph.
    fn div_children(&mut self, id: Id) -> Vec<Value> {
        let lead = match self.dom.tag(id) {
            Some("details") => Some("summary"),
            Some("fieldset") => Some("legend"),
            _ => None,
        };
        let first = lead.and_then(|l| {
            self.dom
                .elements(id)
                .into_iter()
                .find(|&c| self.dom.is(c, l))
        });
        let Some(first) = first else {
            return self.block_children(id);
        };
        let rest: Vec<Id> = self.kids(id).into_iter().filter(|&c| c != first).collect();
        let title = self.inline_children(first);
        let title = self.trim_inline_edges(title, first);
        let mut out = Vec::new();
        if !title.is_empty() {
            out.push(paragraph(title));
        }
        out.extend(self.flow_of(&rest, id, Reader::Block));
        out
    }

    /// C2-M-005: the head is dropped and reported once; an implied empty head is no fact.
    fn head(&mut self, id: Id) -> Vec<Value> {
        if self.dom.node(id).span.is_none() && self.dom.children(id).is_empty() {
            return Vec::new();
        }
        self.drop_element(id);
        Vec::new()
    }

    fn raw_element(&mut self, id: Id) -> Vec<Value> {
        if self.dom.has(id, "data-carve-abbreviations") {
            self.ignored_carrier(
                id,
                "data-carve-abbreviations",
                "a template is read only at the top level of the flow",
            );
        }
        if self.keeps_raw(id) {
            vec![self.raw_block(id)]
        } else {
            Vec::new()
        }
    }

    fn block_element(&mut self, id: Id) -> Vec<Value> {
        if let Some(u) = self.block_snippet(id) {
            return u;
        }
        if let Some(t) = self.treated_block(id) {
            return t;
        }
        if let Some(s) = self.simple_block_element(id) {
            return s;
        }
        if let Some(c) = self.container_element(id) {
            return c;
        }
        match self.dom.tag(id).unwrap_or("") {
            "ul" | "ol" | "menu" => self.html_list(id),
            "pre" => vec![self.html_pre(id)],
            "table" => vec![self.table(id)],
            "dl" => self.definition_list(id),
            "figure" => vec![self.figure(id, &[])],
            _ => self.fallback_block(id),
        }
    }

    /// C2-H-047, C2-H-048: the title of the opener on `<pre>`, and its label.
    fn html_pre(&mut self, id: Id) -> Value {
        let code = self
            .dom
            .elements(id)
            .into_iter()
            .find(|&c| self.dom.is(c, "code"));
        let classes = code.map(|c| class_list(&self.dom, c)).unwrap_or_default();
        let language = classes
            .iter()
            .find_map(|c| c.strip_prefix("language-"))
            .map(str::to_string);
        if let Some(c) = code
            && (self.dom.attrs(c).iter().any(|(n, _)| n != "class")
                || classes.iter().any(|n| !n.starts_with("language-")))
        {
            self.report(
                c,
                Code::AttributeDropped,
                "Code element attributes other than language dropped",
            );
        }
        let mut value = String::new();
        for child in self.dom.children(id).to_vec() {
            let text = self.code_value(child);
            if code.is_none() || code == Some(child) {
                value.push_str(&text);
            }
        }
        if !value.is_empty() && !value.ends_with('\n') {
            value.push('\n');
        }
        let titled = self.dom.has(id, "title");
        let label = self.code_label(id, code);
        let mut m = node("code_block");
        m.insert("value".into(), value.into());
        if let Some(l) = language.filter(|l| !l.is_empty()) {
            m.insert("syntax".into(), l.into());
        }
        if let Some(t) = self.link_title(id) {
            m.insert(
                "title".into(),
                arr![obj! { "type" => "text", "value" => t }],
            );
        }
        if let Some(l) = label {
            m.insert("groupLabel".into(), l.into());
        }
        let omit: &[&str] = if titled { &["title"] } else { &[] };
        self.attrs(id, omit, false).apply(&mut m);
        Value::Object(m)
    }

    /// C2-H-186, C2-B-117: a fence label holds no `]` and no line break.
    fn code_label(&mut self, id: Id, code: Option<Id>) -> Option<String> {
        let label = self.dom.attr(id, "data-carve-label")?.to_string();
        let only = code.is_some_and(|c| self.dom.children(id).iter().all(|&n| n == c));
        if only && !label.contains([']', '\n', '\r']) {
            return Some(label);
        }
        let reason = if only {
            "the value is no fence label"
        } else {
            "the element holds more than its code"
        };
        self.ignored_carrier(id, "data-carve-label", reason);
        None
    }

    fn simple_block_element(&mut self, id: Id) -> Option<Vec<Value>> {
        let tag = self.dom.is_element(id).then(|| self.dom.tag_name(id))?;
        Some(match &*tag {
            "p" => {
                let p = self.paragraph_element(id);
                self.with_content(p, id)
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = u64::from(tag.as_bytes().get(1).copied().unwrap_or(b'1') - b'0');
                let h = self.heading(id, level, None);
                self.with_content(h, id)
            }
            "hr" => {
                let mut m = node("thematic_break");
                self.plain_attrs(id).apply(&mut m);
                vec![Value::Object(m)]
            }
            "blockquote" => {
                let children = self.block_children(id);
                let mapped = self.plain_attrs(id);
                vec![with("block_quote", children, &mapped)]
            }
            "section" => self.section(id, Reader::Block),
            "aside" => match self.admonition(id) {
                Some(a) => a,
                None => vec![self.div_element(id)],
            },
            _ => return None,
        })
    }

    /// C2-M-069: a paragraph, heading or term with no content is dropped.
    fn with_content(&mut self, v: Value, element: Id) -> Vec<Value> {
        if v.get("children")
            .and_then(Value::as_array)
            .is_none_or(|c| !c.is_empty())
        {
            return vec![v];
        }
        if v.get("attrs").is_some() || v.get("lang").is_some() || v.get("dir").is_some() {
            let tag = self.dom.tag_name(element);
            self.report(
                element,
                Code::StructureRepaired,
                format!("Empty HTML {tag} with attributes dropped"),
            );
        }
        Vec::new()
    }

    fn paragraph_element(&mut self, id: Id) -> Value {
        let children = self.inline_children(id);
        // A transparent inline carrier can leave a single block image (C2-M-050).
        let mut base = run_paragraph(children);
        let mapped = self.attrs(id, &[], true);
        if let Some(m) = base.as_object_mut() {
            mapped.apply(m);
        }
        base
    }

    /// C2-H-021, C2-A-134: a heading, its level, and whether its id was authored.
    fn heading(&mut self, id: Id, level: u64, chosen: Option<HeadingId>) -> Value {
        let own = self.heading_id(id);
        let chosen = chosen.unwrap_or(own);
        let omit: &[&str] = if level > 6 {
            &["id", "role", "aria-level"]
        } else {
            &["id"]
        };
        let mut mapped = self.attrs(id, omit, true);
        if let Some(a) = chosen.authored {
            mapped.attrs.id = Some(a);
        }
        let level = self.source_level(id, level);
        let children = self.inline_children(id);
        let mut m = node("heading");
        m.insert("level".into(), level.into());
        m.insert("children".into(), Value::Array(children));
        mapped.apply(&mut m);
        Value::Object(m)
    }

    /// C2-H-186: `data-carve-source-level` gives the level before `headingShift`
    /// when it is a decimal integer from 1 without a leading zero below `level`.
    fn source_level(&mut self, id: Id, level: u64) -> u64 {
        let name = super::attrs::SOURCE_LEVEL;
        let Some(value) = self.dom.attr(id, name) else {
            return level;
        };
        let read = (!value.starts_with('0') && value.bytes().all(|b| b.is_ascii_digit()))
            .then(|| value.parse::<u64>().ok())
            .flatten()
            .filter(|&n| n >= 1 && n < level);
        if let Some(n) = read {
            return n;
        }
        self.ignored_carrier(id, name, "the value is no level below the element's");
        level
    }

    fn heading_id(&mut self, id: Id) -> HeadingId {
        let own = self.dom.attr(id, "id").map(str::to_string);
        let explicit = self.dom.has(id, "data-carve-explicit-id");
        let generated = self.dom.has(id, "data-carve-generated-id");
        if explicit && generated {
            self.ignored_carrier(
                id,
                "data-carve-explicit-id",
                "an id is authored or generated, not both",
            );
            return self.authored_id(id, own);
        }
        if (explicit || generated) && own.as_deref().is_none_or(str::is_empty) {
            let name = if explicit {
                "data-carve-explicit-id"
            } else {
                "data-carve-generated-id"
            };
            self.ignored_carrier(id, name, "the element has no id");
            return HeadingId::default();
        }
        if generated {
            return HeadingId::default();
        }
        self.authored_id(id, own)
    }

    fn authored_id(&mut self, id: Id, own: Option<String>) -> HeadingId {
        HeadingId {
            authored: own.map(|own| self.one_line(id, "id", own)),
        }
    }

    pub(super) fn heading_level(&self, id: Id) -> Option<u64> {
        let tag = self.dom.tag(id)?;
        if let Some(d) = tag.strip_prefix('h')
            && d.len() == 1
            && let Some(n) = d.bytes().next().filter(|b| (b'1'..=b'6').contains(b))
        {
            return Some(u64::from(n - b'0'));
        }
        if tag != "div" || self.dom.attr(id, "role") != Some("heading") {
            return None;
        }
        html_integer(self.dom.attr(id, "aria-level"))
            .filter(|&l| l > 6)
            .and_then(|l| u64::try_from(l).ok())
    }

    /// C2-M-027: a render writes no attribute but the id on the section it opens.
    fn section_attributes(&mut self, id: Id) {
        for (name, value) in self.dom.attrs(id).to_vec() {
            self.section_carrier(id, &name);
            if name == "id" || is_carrier(&name) || dropped_attribute(&name, &value).is_some() {
                continue;
            }
            self.report(
                id,
                Code::AttributeDropped,
                format!("Attribute {name} of a section dropped"),
            );
        }
    }

    /// C2-H-026, C2-H-027: a section a render opens at a heading.
    fn section(&mut self, id: Id, reader: Reader) -> Vec<Value> {
        if is_footnote_section(&self.dom, id) {
            return self.footnote_section(id);
        }
        let marked = has_footnote_marker(&self.dom, id);
        let kids = self.kids(id);
        let Some((first, level, index)) = self.section_heading(id) else {
            for name in ["data-carve-explicit-id", "data-carve-generated-id"] {
                if self.dom.has(id, name) {
                    self.ignored_carrier(id, name, "the section opens with no heading");
                }
            }
            if marked {
                return self.ordinary_marked_section(id, reader);
            }
            // C2-M-028: a section that does not open with a heading is a div.
            self.report(
                id,
                Code::ElementMapped,
                "HTML section without a heading read as a div",
            );
            let children = self.block_children(id);
            let mapped = self.plain_attrs(id);
            return vec![with("div", children, &mapped)];
        };
        self.section_attributes(id);
        let rest = kids.get(index + 1..).unwrap_or(&[]).to_vec();
        let chosen = self.section_id(id, first);
        let mut out = vec![self.heading(first, level, chosen)];
        out.extend(self.flow_of(&rest, id, reader));
        out
    }

    /// The heading a section opens at, its level and index, so it reads back as the heading and its blocks.
    fn section_heading(&self, id: Id) -> Option<(Id, u64, usize)> {
        let kids = self.dom.children(id);
        let first = self.dom.elements(id).first().copied()?;
        let level = self.heading_level(first)?;
        let index = kids.iter().position(|&k| k == first)?;
        kids.get(..index)
            .unwrap_or(&[])
            .iter()
            .all(|&k| self.dom.is_blank(k))
            .then_some((first, level, index))
    }

    /// A marked section without a list has ordinary blocks, not footnotes.
    fn ordinary_marked_section(&mut self, id: Id, reader: Reader) -> Vec<Value> {
        let omit = if self.dom.attr(id, "role") == Some("doc-endnotes") {
            &["role"][..]
        } else {
            &[][..]
        };
        let mapped = self.attrs(id, omit, false).without_classes(&["footnotes"]);
        if mapped.attrs.is_empty() && mapped.lang.is_none() && mapped.dir.is_none() {
            let children = self.kids(id);
            return self.flow_of(&children, id, reader);
        }
        let children = self.block_children(id);
        vec![with("div", children, &mapped)]
    }

    /// C2-M-026: the id of the section is the heading's, unless the heading
    /// carries an id of its own that differs.
    fn section_id(&mut self, id: Id, first: Id) -> Option<HeadingId> {
        let own = self.dom.attr(first, "id").map(str::to_string);
        let outer = self.dom.attr(id, "id").map(str::to_string);
        let Some(own) = own.filter(|o| !o.is_empty()) else {
            return Some(self.heading_id(id));
        };
        if outer.is_some_and(|o| o != own) {
            self.report(
                id,
                Code::AttributeDropped,
                format!("Attribute id of a section dropped: its heading carries the id {own}"),
            );
        }
        None
    }

    /// C2-H-089: the notes stand at the section; an inline footnote reads back
    /// at its reference.
    fn footnote_section(&mut self, id: Id) -> Vec<Value> {
        let Some(ordered) = self
            .dom
            .elements(id)
            .into_iter()
            .find(|&c| self.dom.is(c, "ol"))
        else {
            return Vec::new();
        };
        for item in self.dom.elements(ordered) {
            if !self.dom.is(item, "li") {
                continue;
            }
            let Some(note_id) = self
                .dom
                .attr(item, "id")
                .filter(|i| !i.is_empty())
                .map(str::to_string)
            else {
                self.report(item, Code::StructureRepaired, "Footnote has no id");
                continue;
            };
            let note = self.notes.get(&note_id).cloned();
            if note.as_ref().is_some_and(|n| n.inline) {
                continue;
            }
            let key = note
                .and_then(|n| n.label)
                .unwrap_or_else(|| footnote_key(&note_id));
            // C2-M-061: an item whose key would be empty is dropped.
            if key.is_empty() {
                self.report(item, Code::StructureRepaired, "Footnote key is empty");
                continue;
            }
            let children = self.block_children(item);
            self.footnotes.push(obj! { "type" => "footnote", "key" => key, "namespace" => "footnote", "children" => children });
        }
        let parts = self.titled(id);
        let index = parts
            .rest
            .iter()
            .position(|&c| c == ordered)
            .unwrap_or(parts.rest.len());
        let mut before: Vec<Id> = parts.rest.get(..index).unwrap_or(&[]).to_vec();
        // The renderer's bare rule immediately before the list is structural. Check the original order before
        // discarding pre-list headings, so a break separated from the list by a heading stays ordinary content.
        if let Some(last) = before.iter().rposition(|&c| !self.dom.is_blank(c))
            && before
                .get(last)
                .is_some_and(|&c| self.dom.is(c, "hr") && self.dom.attrs(c).is_empty())
        {
            before.remove(last);
        }
        before.retain(|&c| self.heading_level(c).is_none());
        let after = parts.rest.get(index + 1..).unwrap_or(&[]).to_vec();
        let mut out = self.flow_of(&before, id, Reader::Block);
        out.extend(self.notes_directive(id, &parts));
        out.extend(self.flow_of(&after, id, Reader::Block));
        out
    }

    /// C2-H-093, C2-H-158: a top-level `::: footnotes` directive places the section.
    fn notes_directive(&mut self, id: Id, parts: &Titled) -> Vec<Value> {
        // C2-H-158, C2-M-082: only a top-level directive places the section, so a nested one moves to the end, reported.
        let Some(behind) = self.placement(id) else {
            self.report(
                id,
                Code::StructureRepaired,
                "Nested footnote section moved to the end of the document",
            );
            return Vec::new();
        };
        if parts.title.is_none() && parts.label.is_none() && !behind {
            return Vec::new();
        }
        let mut m = node("directive");
        m.insert("kind".into(), "footnotes".into());
        m.insert("children".into(), Value::Array(Vec::new()));
        if let Some(t) = &parts.title {
            m.insert("title".into(), Value::Array(t.clone()));
        }
        if let Some(l) = &parts.label {
            m.insert("groupLabel".into(), l.clone().into());
        }
        vec![Value::Object(m)]
    }

    /// Whether blocks stand behind a top-level section, or `None` when it is nested. A section opened at a
    /// heading reads back as top-level blocks (C2-H-026), so a footnote section in one is top-level too.
    fn placement(&self, id: Id) -> Option<bool> {
        let mut current = id;
        let mut behind = false;
        loop {
            let Some(parent) = self.dom.parent(current) else {
                return Some(behind);
            };
            let siblings = self.dom.children(parent);
            behind = behind
                || siblings
                    .iter()
                    .position(|&s| s == current)
                    .is_some_and(|i| {
                        siblings
                            .iter()
                            .skip(i + 1)
                            .any(|&s| !self.dom.is_blank(s) && !is_footnote_section(&self.dom, s))
                    });
            if matches!(self.dom.node(parent).kind, Kind::Fragment) || self.dom.is(parent, "body") {
                return Some(behind);
            }
            if !self.dom.is(parent, "section")
                || is_footnote_section(&self.dom, parent)
                || self.section_heading(parent).is_none()
            {
                return None;
            }
            current = parent;
        }
    }

    /// C2-H-154: `<p class="admonition-title">` and `<p class="div-label">`
    /// lead the body of a div or admonition.
    fn titled(&mut self, id: Id) -> Titled {
        let nodes = self.kids(id);
        let mut index = 0;
        let mut next = |cx: &Cx, name: &str| -> Option<Id> {
            while nodes.get(index).is_some_and(|&n| cx.dom.is_blank(n)) {
                index += 1;
            }
            let candidate = *nodes.get(index)?;
            if !cx.dom.is(candidate, "p") || cx.dom.attr(candidate, "class") != Some(name) {
                return None;
            }
            index += 1;
            Some(candidate)
        };
        let title = next(self, "admonition-title");
        let label = next(self, "div-label");
        let rest = nodes.get(index..).unwrap_or(&[]).to_vec();
        Titled {
            title: title.map(|t| self.inline_children(t)),
            label: label.map(|l| normalize_div_label(&self.dom.plain(l))),
            rest,
        }
    }

    fn admonition(&mut self, id: Id) -> Option<Vec<Value>> {
        let classes = class_list(&self.dom, id);
        let kind = classes.get(1).cloned();
        if classes.first().map(String::as_str) != Some("admonition")
            || !is_kind(ADMONITION_KINDS, kind.as_deref())
        {
            return None;
        }
        let kind = kind.unwrap_or_default();
        let parts = self.titled(id);
        // C2-M-101 (carve#1500): only the names the renderer derives are dropped.
        let mut capitalized = kind.clone();
        capitalized[..1].make_ascii_uppercase();
        let generated = self.label(&format!("admonition{capitalized}"));
        let mut omit = Vec::new();
        if parts.title.is_some() && self.dom.has(id, "aria-labelledby") {
            omit.push("aria-labelledby");
        }
        if self.dom.attr(id, "aria-label") == Some(generated.as_str()) {
            omit.push("aria-label");
        }
        let mapped = self
            .plain_attrs(id)
            .without_classes(&["admonition", &kind])
            .without_keys(&omit);
        let children = self.flow_of(&parts.rest, id, Reader::Block);
        let mut m = node("admonition");
        m.insert("kind".into(), kind.into());
        parts.apply(&mut m);
        m.insert("children".into(), Value::Array(children));
        mapped.apply(&mut m);
        Some(vec![Value::Object(m)])
    }

    fn container_element(&mut self, id: Id) -> Option<Vec<Value>> {
        if !self.dom.is(id, "div") {
            return None;
        }
        if let Some(level) = self.heading_level(id) {
            return Some(vec![self.heading(id, level, None)]);
        }
        let fault = self.line_block_fault(id);
        let carried = self.dom.has(id, "data-carve-line-block");
        if carried && fault.is_none() {
            return Some(vec![self.line_block(id)]);
        }
        if let Some(f) = fault
            && carried
        {
            self.ignored_carrier(id, "data-carve-line-block", f);
        }
        if let Some(leaf) = self.leaf_extension(id) {
            return Some(vec![leaf]);
        }
        if self.dom.has(id, "data-carve-div") && self.dom.attrs(id).len() > 1 {
            self.ignored_carrier(id, "data-carve-div", "the div carries other attributes");
        }
        Some(vec![self.div_element(id)])
    }

    /// C2-B-238: a div whose first class is `ext-` and a leaf name, holding inline content only.
    fn leaf_extension(&mut self, id: Id) -> Option<Value> {
        let first = class_list(&self.dom, id).into_iter().next()?;
        let name = first.strip_prefix("ext-")?;
        if !crate::syntax::is_claimable_name("leaf", name, false) || !self.only_inline_content(id) {
            return None;
        }
        let mut m = node("leaf_extension");
        m.insert("name".into(), name.into());
        m.insert("children".into(), Value::Array(self.inline_children(id)));
        self.plain_attrs(id)
            .without_classes(&[first.as_str()])
            .apply(&mut m);
        Some(Value::Object(m))
    }

    fn only_inline_content(&self, id: Id) -> bool {
        self.dom.children(id).iter().all(|&c| {
            !self.dom.is_element(c)
                || (!attrs::is_block_element(&self.dom, c) && self.only_inline_content(c))
        })
    }

    fn line_block_fault(&self, id: Id) -> Option<&'static str> {
        if self.dom.has(id, "data-carve-div") {
            return Some("the element is also a div");
        }
        if !class_list(&self.dom, id).iter().any(|c| c == "line-block") {
            return Some("the element lacks the class line-block");
        }
        let ok = self
            .dom
            .children(id)
            .iter()
            .all(|&c| self.dom.is_blank(c) || self.dom.is(c, "p"));
        (!ok).then_some("the element holds more than paragraphs")
    }

    fn div_element(&mut self, id: Id) -> Value {
        let parts = self.titled(id);
        let authored = self.attrs(id, &[], true);
        let mapped = self.without_generated_name(authored);
        let kind = mapped.attrs.classes.first().cloned();
        let children = self.flow_of(&parts.rest, id, Reader::Block);
        // C2-H-157: a directive that places nothing is a div with its kind as the first class.
        if is_kind(DIRECTIVE_KINDS, kind.as_deref()) {
            let kind = kind.unwrap_or_default();
            let mut m = node("directive");
            m.insert("kind".into(), kind.clone().into());
            parts.apply(&mut m);
            m.insert("children".into(), Value::Array(children));
            mapped.without_classes(&[&kind]).apply(&mut m);
            return Value::Object(m);
        }
        let mut m = node("div");
        parts.apply(&mut m);
        m.insert("children".into(), Value::Array(children));
        mapped.apply(&mut m);
        Value::Object(m)
    }

    /// C2-M-101: an `aria-label` equal to the `tabsGroup` or `codeGroup`
    /// label the HTML was rendered with is generated, not authored.
    fn without_generated_name(&self, mapped: Mapped) -> Mapped {
        let [tabs, code_group] = &self.group_labels;
        let generated = match mapped.attrs.classes.first().map(String::as_str) {
            Some("tabs") => tabs,
            Some("code-group") => code_group,
            _ => return mapped,
        };
        let named = mapped
            .attrs
            .key_values
            .iter()
            .any(|(k, v)| k == "aria-label" && v == generated);
        if named {
            mapped.without_keys(&["aria-label"])
        } else {
            mapped
        }
    }

    /// C2-H-043: one paragraph per stanza, a line per `<br>`, verse whitespace read back as spaces.
    fn line_block(&mut self, id: Id) -> Value {
        let mut lines: Vec<Value> = Vec::new();
        self.line_ends = LineEnds::Split;
        for stanza in self.dom.elements(id) {
            if !self.dom.is(stanza, "p") {
                continue;
            }
            if !lines.is_empty() {
                lines.push(obj! { "type" => "line", "children" => Vec::<Value>::new() });
            }
            let stanza_lines = self.stanza_lines(stanza);
            lines.extend(stanza_lines);
        }
        self.line_ends = LineEnds::Keep;
        let mut m = node("line_block");
        m.insert("children".into(), Value::Array(lines));
        self.plain_attrs(id)
            .without_classes(&["line-block"])
            .apply(&mut m);
        Value::Object(m)
    }

    fn stanza_lines(&mut self, stanza: Id) -> Vec<Value> {
        let kids = self.kids(stanza);
        let mut lines = Vec::new();
        let mut current = Vec::new();
        for (i, &child) in kids.iter().enumerate() {
            if !self.dom.is(child, "br") {
                current.push(child);
                continue;
            }
            let before = edge_before(&lines);
            let parts = self.line_parts(&current, stanza, before, Edge::Break);
            // carve#6785, carve#7412: a `<br>` followed only by what imports to nothing is the stanza's last hard break.
            let last = kids.iter().skip(i + 1).all(|&k| self.leaves_nothing(k));
            lines.extend(self.break_lines(parts, child, last));
            current.clear();
            if last {
                // What follows still reports its drop (C2-M-066).
                for &rest in kids.iter().skip(i + 1) {
                    self.inline(rest);
                }
                return lines;
            }
        }
        let before = edge_before(&lines);
        let parts = self.line_parts(&current, stanza, before, Edge::Stanza);
        lines.extend(parts.into_iter().map(|children| parent("line", children)));
        lines
    }

    fn break_lines(&mut self, mut parts: Vec<Vec<Value>>, br: Id, last: bool) -> Vec<Value> {
        if let Some(children) = parts.last_mut() {
            // carve#6786: keep the break where the line cannot be written without it.
            if last || needs_hard_break(children) {
                let mut hard = node("hard_break");
                self.plain_attrs(br).apply(&mut hard);
                children.push(Value::Object(hard));
            } else {
                self.report_break_attributes(br);
            }
        }
        parts
            .into_iter()
            .map(|children| parent("line", children))
            .collect()
    }

    /// carve#7250: a `<br>` the import leaves no hard break for drops what C2-M-052 would have kept on it.
    fn report_break_attributes(&mut self, id: Id) {
        let names: Vec<String> = self
            .dom
            .attrs(id)
            .iter()
            .filter(|(name, value)| {
                !super::attrs::is_carrier(name)
                    && super::attrs::dropped_attribute(name, value).is_none()
            })
            .map(|(name, _)| name.clone())
            .collect();
        for name in names {
            self.report(
                id,
                Code::AttributeDropped,
                format!("Attribute {name} of br dropped"),
            );
        }
    }

    /// Whitespace, and a comment or raw or dropped element that the import drops (C2-M-066).
    fn leaves_nothing(&self, id: Id) -> bool {
        if self.dom.is_text(id) {
            return self.html_blank(id);
        }
        if self.carries_inline_snippet(id) {
            return false;
        }
        if (self.dom.is_element(id) && attrs::treatment(&self.dom, id) == Treatment::Drop)
            || (!self.raw_html && self.is_raw(id))
        {
            return true;
        }
        if !self.dom.is_element(id) {
            return false;
        }
        self.empty_inline_element(id)
    }

    fn empty_inline_element(&self, id: Id) -> bool {
        if !self.dom.plain(id).is_empty() {
            return false;
        }
        // HTML code imports its text value, not its child elements.
        if self.dom.is(id, "code") {
            return true;
        }
        if self.is_reference_sup(id) {
            return false;
        }
        if super::notes::is_backlink(&self.dom, id) {
            return true;
        }
        if self.dom.is(id, "span") {
            return self.empty_span(id);
        }
        if self.dom.is(id, "a") && !self.dom.attrs(id).is_empty() {
            return false;
        }
        let tag = self.dom.tag(id).unwrap_or("");
        if super::inline::format_kind(tag).is_some()
            || matches!(tag, "a" | "span")
            || (attrs::treatment(&self.dom, id) == Treatment::Span
                && self.dom.attrs(id).is_empty()
                && !matches!(tag, "abbr" | "time" | "kbd"))
        {
            return self
                .dom
                .children(id)
                .iter()
                .all(|&child| self.leaves_nothing(child));
        }
        false
    }

    fn is_reference_sup(&self, id: Id) -> bool {
        self.dom.is(id, "sup")
            && (class_list(&self.dom, id).first().map(String::as_str) == Some("footnote-ref")
                || self
                    .dom
                    .children(id)
                    .iter()
                    .any(|&child| super::notes::is_note_ref(&self.dom, child)))
    }

    fn empty_span(&self, id: Id) -> bool {
        if matches!(
            self.ranged.get(&id),
            Some(super::inline::Ranged::End | super::inline::Ranged::Empty)
        ) {
            return true;
        }
        self.dom.attrs(id).is_empty()
            && self
                .dom
                .children(id)
                .iter()
                .all(|&child| self.leaves_nothing(child))
    }

    /// A line block keeps U+000C as line content, so it does not end a stanza.
    fn html_blank(&self, id: Id) -> bool {
        self.dom.is_text(id)
            && self
                .dom
                .text(id)
                .chars()
                .all(|c| matches!(c, ' ' | '\t' | '\n' | '\r'))
    }

    /// The lines of the content between two edges of a stanza. A line feed is read by C2-M-015 and C2-M-017 first: at
    /// the stanza's edges it is C2-M-018, after a `<br>` it is the layout of a render, and inside the content it ends a
    /// line, as the canonical source spells it (CC-2797, carve#7411).
    fn line_parts(&mut self, nodes: &[Id], host: Id, before: Edge, after: Edge) -> Vec<Vec<Value>> {
        let mut children = self.line_children(nodes);
        if before == Edge::Break {
            self.drop_render_break(&mut children, host);
        }
        // C2-M-017: a line feed directly before a `<br>` is removed with the break, in the same report.
        let sentinel = after == Edge::Break
            && children
                .last()
                .is_some_and(|c| ty(c) == "soft_break" || str_value(c).ends_with([' ', '\t']));
        if sentinel {
            children.push(Value::Object(node("hard_break")));
        }
        let mut content = self.normalize_breaks(children, host);
        if sentinel {
            content.pop();
        }
        if before == Edge::Stanza {
            self.drop_edge_break(&mut content, false, host);
        }
        if after == Edge::Stanza {
            self.drop_edge_break(&mut content, true, host);
        }
        // C2-M-018, C2-M-020: counted after the line endings, which own the whitespace around them, and before C2-M-111
        // reads no-break spaces as spaces (carve#7384).
        let tail = match content.last() {
            Some(c) if after == Edge::Stanza && ty(c) == "text" => {
                trailing_horizontal(c["value"].as_str().unwrap_or(""))
            }
            _ => 0,
        };
        // carve#6785: a `<br>` at the end of an inline element that ends the stanza is the hard break of the last line.
        let at_end = after == Edge::Stanza && content.last().is_some_and(|c| ty(c) == "hard_break");
        let mut lines = self.lines_at_breaks(content, at_end, host);
        if tail > 0
            && let Some(line) = lines.last_mut()
        {
            self.trim_stanza_end(line, tail, nodes.last().copied().unwrap_or(host));
        }
        lines
    }

    fn lines_at_breaks(&mut self, content: Vec<Value>, at_end: bool, host: Id) -> Vec<Vec<Value>> {
        let mut parts = parts_at_breaks(content);
        if at_end {
            parts.pop();
        }
        let last = parts.len().saturating_sub(1);
        let mut lines = Vec::with_capacity(parts.len());
        for (index, Part { mut children, end }) in parts.into_iter().enumerate() {
            leading_spaces(&mut children);
            let mut line = self.coalesce_sourced(children);
            // C2-H-043 runs are restored after the line endings, so C2-M-017 never sees them as spaces.
            verse_spaces(&mut line);
            if let Some(end) = end {
                self.end_line(&mut line, end, at_end && index == last, host);
            }
            lines.push(line);
        }
        lines
    }

    /// carve#7424, C2-H-195 row 17: a line that ends in spaces keeps the break of its line feed or `<br>`, and an
    /// empty line keeps that of its `<br>`.
    fn end_line(&mut self, line: &mut Vec<Value>, end: Value, last: bool, host: Id) {
        if ty(&end) == "hard_break" {
            if last || needs_hard_break(line) {
                line.push(end);
            } else {
                self.report_dropped_break(&end, host);
            }
        } else if !line.is_empty() && needs_hard_break(line) {
            line.push(Value::Object(node("hard_break")));
        }
    }

    /// C2-M-018, C2-M-020: a soft break at the start or the end of a line-block stanza, reported at the text node of
    /// its line feed.
    fn drop_edge_break(&mut self, children: &mut Vec<Value>, end: bool, fallback: Id) {
        let edge = if end {
            children.last()
        } else {
            children.first()
        };
        if edge.is_none_or(|c| ty(c) != "soft_break") {
            return;
        }
        let edge = if end {
            children.pop()
        } else {
            Some(children.remove(0))
        };
        let at = edge
            .and_then(|e| self.text_trailing_source(&e))
            .unwrap_or(fallback);
        self.report(
            at,
            Code::WhitespaceNormalized,
            "Whitespace at the edge of a block removed",
        );
    }

    /// C2-H-043: a render writes `<br>` and one line feed, which is removed silently. Further line feeds and the
    /// spaces and tabs around them are removed by C2-M-017 and reported once.
    fn drop_render_break(&mut self, children: &mut Vec<Value>, fallback: Id) {
        // The line feed of a render, with content right after it.
        if let [first, next, ..] = children.as_slice()
            && ty(first) == "soft_break"
            && ty(next) == "text"
            && !str_value(next).starts_with([' ', '\t'])
        {
            children.remove(0);
            return;
        }
        let blank = |c: &Value| {
            ty(c) == "soft_break"
                || (ty(c) == "text" && trailing_horizontal(str_value(c)) == str_value(c).len())
        };
        let lead = children.iter().take_while(|c| blank(c)).count();
        let Some(last) = children
            .iter()
            .take(lead)
            .rposition(|c| ty(c) == "soft_break")
        else {
            return;
        };
        let mut at = (last > 0)
            .then(|| children.first().and_then(|c| self.text_leading_source(c)))
            .flatten();
        let mut changed = last > 0;
        children.drain(..=last);
        if let Some(first) = children.first_mut().filter(|c| ty(c) == "text")
            && str_value(first).starts_with([' ', '\t'])
        {
            let trimmed = str_value(first).trim_start_matches([' ', '\t']).to_string();
            changed = true;
            at = at.or_else(|| self.text_leading_source(first));
            if trimmed.is_empty() {
                children.remove(0);
            } else if let Some(m) = first.as_object_mut() {
                m.insert("value".into(), trimmed.into());
            }
        }
        if changed {
            self.report(
                at.unwrap_or(fallback),
                Code::WhitespaceNormalized,
                "HTML whitespace around a line ending removed",
            );
        }
    }

    fn trim_stanza_end(&mut self, line: &mut Vec<Value>, tail: usize, fallback: Id) {
        let Some(end) = line.last_mut().filter(|c| ty(c) == "text") else {
            return;
        };
        let value = end["value"].as_str().unwrap_or("").to_string();
        let count = tail.min(trailing_horizontal(&value));
        if count == 0 {
            return;
        }
        let at = self.text_trailing_source(end).unwrap_or(fallback);
        if count == value.len() {
            line.pop();
        } else if let Some(m) = end.as_object_mut() {
            m.insert("value".into(), value[..value.len() - count].into());
        }
        self.report(
            at,
            Code::WhitespaceNormalized,
            "Whitespace at the edge of a block removed",
        );
    }

    fn line_children(&mut self, nodes: &[Id]) -> Vec<Value> {
        let mut all = Vec::new();
        for &n in nodes {
            all.extend(self.inline(n));
        }
        self.coalesce_sourced(all)
    }

    /// C2-H-030, C2-H-031, C2-H-037: the marker of a list.
    fn list_marker(&mut self, id: Id) -> Value {
        let carried = self.dom.attr(id, "data-marker").map(str::to_string);
        if !self.dom.is(id, "ol") {
            return match carried.as_deref() {
                None => obj! { "kind" => "bullet", "char" => "-" },
                Some(c @ ("-" | "*")) => obj! { "kind" => "bullet", "char" => c },
                Some(_) => {
                    self.ignored_carrier(id, "data-marker", "the bullet is not a list marker");
                    obj! { "kind" => "bullet", "char" => "-" }
                }
            };
        }
        if carried.is_some() {
            self.ignored_carrier(id, "data-marker", "an ordered list has no bullet");
        }
        let style = match self.dom.attr(id, "type") {
            Some(t @ ("a" | "A" | "i" | "I")) => t.to_string(),
            _ => "1".to_string(),
        };
        let least = i64::from(style != "1");
        let start = self.list_start(id, least);
        let delimiter = if self.dom.attr(id, "data-delim") == Some(")") {
            ")"
        } else {
            "."
        };
        let mut m = Map::new();
        m.insert("kind".into(), "ordered".into());
        m.insert("style".into(), style.into());
        m.insert("delimiter".into(), delimiter.into());
        if let Some(s) = start.filter(|&s| s != 1) {
            m.insert("start".into(), s.into());
        }
        Value::Object(m)
    }

    /// C2-M-031, C2-B-045: the `start` of `<ol>` as an HTML integer.
    fn list_start(&mut self, id: Id, least: i64) -> Option<i64> {
        let start = html_integer(self.dom.attr(id, "start"))?;
        if start >= least && start <= MAX_START {
            return Some(start);
        }
        self.report(
            id,
            Code::AttributeDropped,
            format!("Attribute start of ol dropped: {start} lies outside {least} to 999999999"),
        );
        None
    }

    /// C2-H-034: a loose list writes the first paragraph of an item as `<p>`.
    /// Under `data-carve-tight` (`carrier`), a `<p>` C2-H-018 keeps for its run
    /// is no loose sign (C2-H-186).
    fn has_loose_item(&self, id: Id, carrier: bool) -> bool {
        self.dom.elements(id).into_iter().any(|item| {
            self.dom.is(item, "li")
                && self.dom.elements(item).into_iter().any(|child| {
                    if !self.dom.is(child, "p") || !self.dom.attrs(child).is_empty() {
                        return false;
                    }
                    let kids = self.dom.children(item);
                    let at = kids.iter().position(|&k| k == child).unwrap_or(0);
                    kids.get(..at)
                        .unwrap_or(&[])
                        .iter()
                        .all(|&e| self.dom.is_blank(e) || self.dom.is(e, "input"))
                        && !(carrier && self.kept_for_run(child, kids.get(at + 1..).unwrap_or(&[])))
                })
        })
    }

    /// C2-H-018: a tight item keeps its first `<p>` when its content is only
    /// `<img>` elements, whitespace and comments (C2-M-013), or a bare `<img>`
    /// follows it (C2-M-012).
    fn kept_for_run(&self, p: Id, after: &[Id]) -> bool {
        let next = after
            .iter()
            .find(|&&e| !self.dom.is_blank(e) && !self.dom.is_comment(e));
        if next.is_some_and(|&e| self.dom.is(e, "img")) {
            return true;
        }
        self.is_image_run(self.dom.children(p))
    }

    /// C2-M-012, C2-M-013: an item holds a run that was read as a paragraph
    /// without `<p>`.
    fn has_bare_run(&self, id: Id) -> bool {
        self.dom
            .elements(id)
            .into_iter()
            .any(|item| self.bare_items.contains(&item))
    }

    /// C2-H-138, C2-H-185, C2-H-186, C2-M-033: tight or loose.
    fn list_spacing(&mut self, id: Id, items: &[Value]) -> &'static str {
        let tight = self.dom.has(id, "data-carve-tight");
        let loose = self.dom.has(id, "data-carve-loose");
        if tight && loose {
            self.ignored_carrier(
                id,
                "data-carve-tight and data-carve-loose",
                "the two spacing carriers contradict each other",
            );
        } else if tight {
            if !self.has_loose_item(id, true) {
                return "tight";
            }
            self.ignored_carrier(
                id,
                "data-carve-tight",
                "an item writes its first paragraph as an element",
            );
        } else if loose {
            if items.len() <= 1 {
                self.ignored_carrier(id, "data-carve-loose", "the list has one item");
            } else if self.has_bare_run(id) {
                self.ignored_carrier(
                    id,
                    "data-carve-loose",
                    "an item writes a paragraph without an element",
                );
            } else {
                return "loose";
            }
        }
        if items.len() <= 1 {
            return "tight";
        }
        if self.has_loose_item(id, false) {
            return "loose";
        }
        let many = items.iter().any(|item| {
            item["children"]
                .as_array()
                .is_some_and(|c| c.iter().filter(|b| ty(b) != "list").count() > 1)
        });
        if many { "loose" } else { "tight" }
    }

    /// C2-M-034, C2-M-070: a child of a list that is no item is dropped.
    fn html_list(&mut self, id: Id) -> Vec<Value> {
        for child in self.kids(id) {
            if self.dom.is_blank(child) || self.dom.is_comment(child) || self.dom.is(child, "li") {
                continue;
            }
            self.report(
                child,
                Code::StructureRepaired,
                "Non-item child of an HTML list dropped",
            );
        }
        let mut items = Vec::new();
        for child in self.dom.elements(id) {
            if self.dom.is(child, "li") {
                items.push(self.list_item(child));
            }
        }
        if items.is_empty() {
            self.report(
                id,
                Code::StructureRepaired,
                "HTML list with no item dropped",
            );
            return Vec::new();
        }
        let tasks = items.iter().any(|i| i.get("task").is_some());
        let editor = tasks && self.dom.attr(id, "data-type") == Some("taskList");
        let dropped: &[&str] = if editor {
            &["start", "type", "data-delim", "data-type"]
        } else {
            &["start", "type", "data-delim"]
        };
        let mapped = self.attrs(id, dropped, false);
        let marker = self.list_marker(id);
        let spacing = self.list_spacing(id, &items);
        let mut m = node("list");
        m.insert("children".into(), Value::Array(items));
        m.insert("marker".into(), marker);
        m.insert("spacing".into(), spacing.into());
        let mapped = if tasks {
            mapped.without_classes(&["task-list"])
        } else {
            mapped
        };
        mapped.apply(&mut m);
        vec![Value::Object(m)]
    }

    /// C2-M-032: the mark of a task item.
    fn task_mark(&mut self, id: Id, checkbox: Id) -> String {
        let state = self.dom.attr(id, "data-task-state").map(str::to_string);
        if let Some(s) = &state {
            if matches!(s.as_str(), "!" | "-" | "/" | ">" | "?" | "_" | "x") {
                return s.clone();
            }
            self.report(
                id,
                Code::AttributeDropped,
                format!("Unknown task state {s} dropped"),
            );
        }
        if self.dom.attr(checkbox, "checked").is_some()
            || self.dom.attr(id, "data-checked") == Some("true")
        {
            "x".into()
        } else {
            " ".into()
        }
    }

    fn is_checkbox(&self, id: Id) -> bool {
        self.dom.is(id, "input")
            && self
                .dom
                .attr(id, "type")
                .is_some_and(|t| t.eq_ignore_ascii_case("checkbox"))
    }

    /// The label and box of an attribute-free `<label>` leading the item and
    /// holding only the box, as Tiptap writes a task item.
    fn labeled_box(&self, id: Id) -> Option<(Id, Id)> {
        let label = self
            .dom
            .children(id)
            .iter()
            .copied()
            .find(|&c| !self.dom.is_blank(c))?;
        if !self.dom.is(label, "label") || !self.dom.attrs(label).is_empty() {
            return None;
        }
        let empty_span = |c: Id| {
            self.dom.is(c, "span")
                && self.dom.attrs(c).is_empty()
                && self.dom.children(c).iter().all(|&k| self.dom.is_blank(k))
        };
        let mut solid = self
            .dom
            .children(label)
            .iter()
            .copied()
            .filter(|&c| !self.dom.is_blank(c) && !empty_span(c));
        let tick = solid.next().filter(|&b| self.is_checkbox(b))?;
        solid.next().is_none().then_some((label, tick))
    }

    /// The item's nodes without its box; after a labeled box, an
    /// attribute-free `<div>` is the item body, returned too.
    fn item_nodes(&self, id: Id, checkbox: Option<Id>, label: Option<Id>) -> (Vec<Id>, Option<Id>) {
        let mut nodes: Vec<Id> = self
            .kids(id)
            .into_iter()
            .filter(|&c| Some(c) != checkbox && Some(c) != label)
            .collect();
        if label.is_none() {
            return (nodes, None);
        }
        if let Some(at) = nodes.iter().position(|&c| !self.dom.is_blank(c))
            && let Some(&div) = nodes.get(at)
            && self.dom.is(div, "div")
            && self.dom.attrs(div).is_empty()
        {
            let body = self.kids(div);
            nodes.splice(at..=at, body);
            return (nodes, Some(div));
        }
        (nodes, None)
    }

    /// C2-M-012: whether the item's own children, beside `skip`, hold a run
    /// read as a paragraph; a body `<div>` is no run of the item (C2-M-033).
    fn own_run(&self, id: Id, skip: &[Option<Id>]) -> bool {
        self.dom.children(id).iter().any(|&c| {
            !skip.contains(&Some(c))
                && !self.dom.is_blank(c)
                && !self.is_raw(c)
                && self.is_phrasing(c)
        })
    }

    /// C2-M-032: the attributes a task item reads: its state and Tiptap's
    /// `data-checked` and `data-type` markers.
    fn task_markers(&self, id: Id) -> Vec<&'static str> {
        let mut dropped = vec!["data-task-state"];
        if matches!(self.dom.attr(id, "data-checked"), Some("true" | "false")) {
            dropped.push("data-checked");
        }
        if self.dom.attr(id, "data-type") == Some("taskItem") {
            dropped.push("data-type");
        }
        dropped
    }

    /// C2-H-032, C2-H-033: the box of a task item and its state.
    fn list_item(&mut self, id: Id) -> Value {
        let labeled = self.labeled_box(id);
        let boxes: Vec<Id> = labeled
            .map(|(_, b)| b)
            .into_iter()
            .chain(
                self.dom
                    .elements(id)
                    .into_iter()
                    .filter(|&c| self.is_checkbox(c)),
            )
            .collect();
        let checkbox = boxes.first().copied();
        let further = boxes.get(1..).unwrap_or(&[]).to_vec();
        // C2-M-032: each box after the first is dropped, also with rawHtml on.
        for &b in &further {
            self.report(
                b,
                Code::ElementDropped,
                "A further checkbox of a task item dropped",
            );
        }
        if let Some(c) = checkbox
            && self
                .dom
                .attrs(c)
                .iter()
                .any(|(n, _)| !matches!(n.as_str(), "type" | "checked" | "disabled" | "aria-label"))
        {
            self.report(
                c,
                Code::AttributeDropped,
                "Checkbox attributes outside task state dropped",
            );
        }
        let label = labeled.map(|(l, _)| l);
        let (nodes, body) = self.item_nodes(id, checkbox, label);
        if checkbox.is_some()
            && let Some(&lead) = nodes.first()
            && self.dom.is_text(lead)
            && let Some(rest) = self.dom.text(lead).strip_prefix(' ')
        {
            let rest = rest.to_string();
            self.dom.set_text(lead, rest);
        }
        let nodes: Vec<Id> = nodes.into_iter().filter(|c| !further.contains(c)).collect();
        // C2-M-032, C2-M-053: only a task item reads `data-task-state` into its mark; any other item keeps it as a key.
        let dropped = if checkbox.is_some() {
            self.task_markers(id)
        } else {
            Vec::new()
        };
        let mapped = self.attrs(id, &dropped, false);
        let own = if checkbox.is_some() {
            without_style(mapped.without_classes(&["task"]))
        } else {
            mapped
        };
        let task = checkbox.map(|c| self.task_mark(id, c));
        let children = body_blocks(self.flow_of(&nodes, id, Reader::Block));
        if body.is_some() && !self.own_run(id, &[label, checkbox, body]) {
            self.bare_items.remove(&id);
        }
        let mut m = node("list_item");
        m.insert("children".into(), Value::Array(children));
        if let Some(t) = task {
            m.insert("task".into(), obj! { "mark" => t });
        }
        own.apply(&mut m);
        Value::Object(m)
    }

    fn figure_caption(&mut self, id: Id) -> Value {
        let mut children = self.block_children(id);
        // A caption line reads a direct paragraph without a block presentation role.
        // A paragraph with its own caption keeps the role needed by that nested caption.
        for child in &mut children {
            if ty(child) == "paragraph"
                && child.get("caption").is_none()
                && let Some(map) = child.as_object_mut()
            {
                map.remove("role");
            }
        }
        let mapped = self.plain_attrs(id);
        with("caption", children, &mapped)
    }

    /// C2-H-199, C2-H-063, C2-H-064, C2-M-042, C2-M-043: a figure, a figure
    /// group and its panels.
    fn figure(&mut self, id: Id, drop: &[&str]) -> Value {
        let classes = class_list(&self.dom, id);
        let group = classes.first().map(String::as_str) == Some("carve-figure-group");
        let caption = self
            .dom
            .elements(id)
            .into_iter()
            .find(|&c| self.dom.is(c, "figcaption"));
        let nodes: Vec<Id> = self
            .kids(id)
            .into_iter()
            .filter(|&c| Some(c) != caption)
            .collect();
        let mut children = if group {
            let mut out = Vec::new();
            for n in nodes {
                if self.dom.is(n, "figure") {
                    out.push(self.panel(n));
                } else {
                    out.extend(self.block(n));
                }
            }
            out
        } else {
            self.flow_of(&nodes, id, Reader::Block)
        };
        let caption_node = caption.map(|c| self.figure_caption(c));
        let put_caption = |m: &mut Map| {
            if let Some(c) = &caption_node {
                m.insert("caption".into(), c.clone());
            }
        };
        if group {
            let mut m = node("figure_group");
            m.insert("children".into(), Value::Array(children));
            put_caption(&mut m);
            self.plain_attrs(id)
                .without_classes(&["carve-figure-group"])
                .apply(&mut m);
            return self.figure_group(id, m);
        }
        let own = self.plain_attrs(id).without_classes(drop);
        if caption.is_some() {
            self.join_captioned_alt(&mut children, id);
        }
        if let [only] = children.as_slice()
            && takes_caption(only, caption.is_some())
        {
            let mut m = only.as_object().cloned().unwrap_or_default();
            put_caption(&mut m);
            let merged = self.merged(id, &own, only);
            m.remove("attrs");
            m.remove("lang");
            m.remove("dir");
            merged.apply(&mut m);
            if ty(only) == "figure_group" {
                return self.figure_group(id, m);
            }
            return Value::Object(m);
        }
        let mut m = node("figure_group");
        m.insert("children".into(), Value::Array(children));
        put_caption(&mut m);
        own.apply(&mut m);
        self.figure_group(id, m)
    }

    /// C2-M-118: marks a figure group with its `<figure>` for the nested-group repair.
    fn figure_group(&mut self, id: Id, mut m: Map) -> Value {
        m.insert(FIGURE_ORIGIN.into(), Value::from(id));
        self.figure_groups = true;
        Value::Object(m)
    }

    /// C2-M-043: the attributes of a figure and of its block, the figure's first.
    fn merged(&mut self, id: Id, figure: &Mapped, block: &Value) -> Mapped {
        let inner = Mapped {
            attrs: Attrs::from_value(block.get("attrs")),
            lang: block["lang"].as_str().map(str::to_string),
            dir: block["dir"].as_str().map(str::to_string),
        };
        for _ in 0..replaced_figure_attributes(figure, &inner) {
            self.report(
                id,
                Code::AttributeDropped,
                "A figure attribute that the captioned block replaces dropped",
            );
        }
        let replaced = inner.has_language();
        let mut attrs = Attrs {
            id: inner.attrs.id.clone().or_else(|| figure.attrs.id.clone()),
            classes: figure.attrs.classes.clone(),
            key_values: Vec::new(),
        };
        attrs.classes.extend(inner.attrs.classes.iter().cloned());
        for (k, v) in figure
            .attrs
            .key_values
            .iter()
            .filter(|(k, _)| !replaced || k != "lang")
            .chain(&inner.attrs.key_values)
        {
            match attrs.key_values.iter_mut().find(|(key, _)| key == k) {
                Some(slot) => slot.1.clone_from(v),
                None => attrs.key_values.push((k.clone(), v.clone())),
            }
        }
        Mapped {
            attrs,
            lang: if replaced {
                inner.lang
            } else {
                figure.lang.clone()
            },
            dir: inner.dir.or_else(|| figure.dir.clone()),
        }
    }

    fn panel(&mut self, id: Id) -> Value {
        let inner = self.dom.elements(id);
        let panel_class =
            class_list(&self.dom, id).first().map(String::as_str) == Some("carve-figure-panel");
        if let [only] = inner.as_slice()
            && panel_class
            && self.dom.is(*only, "table")
            && self.dom.attrs(id).len() == 1
        {
            return self.table(*only);
        }
        let drop: &[&str] = if panel_class {
            &["carve-figure-panel"]
        } else {
            &[]
        };
        self.figure(id, drop)
    }

    fn table_cell(
        &mut self,
        id: Id,
        in_head: bool,
        rows_left: usize,
        html_rows_left: usize,
    ) -> Value {
        let has_blocks = self.dom.elements(id).into_iter().any(|c| {
            attrs::is_block_element(&self.dom, c)
                || attrs::treatment(&self.dom, c) == Treatment::Div
        });
        let header = self.dom.is(id, "th");
        let mut children = if has_blocks {
            self.block_children(id)
        } else {
            let inline = self.cell_inline(id);
            vec![parent("cell_paragraph", coalesce(inline))]
        };
        // C2-M-038, C2-A-091: a cell whose blocks were all dropped keeps one empty paragraph.
        if children.is_empty() {
            children.push(obj! { "type" => "cell_paragraph", "children" => Vec::<Value>::new() });
            self.report(
                id,
                Code::StructureRepaired,
                "A table cell whose blocks were all dropped holds an empty paragraph",
            );
        }
        let mut m = node("table_cell");
        m.insert("header".into(), header.into());
        m.insert("children".into(), Value::Array(children));
        if let Some(c) = html_span(self.dom.attr(id, "colspan"), 1_000) {
            m.insert("colspan".into(), c.into());
        }
        let raw = self.dom.attr(id, "rowspan");
        let rowspan = if html_integer(raw) == Some(0) {
            if html_rows_left > rows_left {
                self.report(
                    id,
                    Code::StructureRepaired,
                    "HTML rowspan=0 clamped at the inferred head",
                );
            }
            (rows_left > 1).then(|| i64::try_from(rows_left).unwrap_or(i64::MAX))
        } else {
            html_span(raw, 65_534)
        };
        if let Some(r) = rowspan {
            m.insert("rowspan".into(), r.into());
        }
        let styled = self.cell_marks(id, &mut m, in_head);
        let mut omit = vec!["colspan", "rowspan", "scope", "align", "valign"];
        if styled {
            omit.push("style");
        }
        self.attrs(id, &omit, false).apply(&mut m);
        Value::Object(m)
    }

    fn cell_value(&mut self, id: Id, name: &str, set: &[&'static str]) -> Option<&'static str> {
        let raw = self.dom.attr(id, name)?.to_ascii_lowercase();
        if let Some(v) = set.iter().copied().find(|v| *v == raw) {
            return Some(v);
        }
        self.report(
            id,
            Code::AttributeDropped,
            format!("A {name} value outside its set dropped"),
        );
        None
    }

    /// C2-M-040: an axis that a declaration gives drops the attribute of that axis.
    fn cell_axis(
        &mut self,
        id: Id,
        name: &str,
        set: &[&'static str],
        declared: Option<&'static str>,
    ) -> Option<&'static str> {
        let Some(d) = declared else {
            return self.cell_value(id, name, set);
        };
        if self.dom.has(id, name) {
            self.report(
                id,
                Code::AttributeDropped,
                format!("A {name} attribute beside a declaration of its axis dropped"),
            );
        }
        Some(d)
    }

    /// C2-H-056 to C2-H-058, C2-M-040: the scope and the alignments.
    fn cell_marks(&mut self, id: Id, m: &mut Map, in_head: bool) -> bool {
        let scope = self.cell_value(id, "scope", SCOPES);
        let implied = self.dom.is(id, "th") && scope == Some(if in_head { "col" } else { "row" });
        if let Some(s) = scope.filter(|_| !implied) {
            m.insert("scope".into(), s.into());
        }
        let declared = cell_style(self.dom.attr(id, "style"));
        let (da, dv) = declared.unwrap_or((None, None));
        let align = self.cell_axis(id, "align", ALIGNS, da);
        let valign = self.cell_axis(id, "valign", VALIGNS, dv);
        if let Some(a) = align {
            m.insert("align".into(), a.into());
        }
        if let Some(v) = valign {
            m.insert("valign".into(), v.into());
        }
        declared.is_some()
    }

    fn cell_inline(&mut self, id: Id) -> Vec<Value> {
        let mut children = self.inline_children(id);
        let mut dropped = Vec::new();
        let changed = flatten_breaks(&mut children, &mut dropped);
        if changed {
            self.report(
                id,
                Code::WhitespaceNormalized,
                "HTML table cell line break read as a space",
            );
            for br in &dropped {
                self.report_dropped_break(br, id);
            }
        }
        coalesce(children)
    }

    fn group_rows(&mut self, id: Id) -> Vec<Id> {
        if !self.dom.is(id, "table") {
            for child in self.dom.elements(id) {
                if !self.dom.is(child, "tr") {
                    self.report(
                        child,
                        Code::StructureRepaired,
                        "Non-row child in table group",
                    );
                }
            }
        }
        self.dom
            .elements(id)
            .into_iter()
            .filter(|&c| self.dom.is(c, "tr"))
            .collect()
    }

    fn rows(&mut self, id: Id, in_head: bool) -> Vec<Value> {
        let group_rows = self.group_rows(id);
        self.rows_of(&group_rows, in_head, group_rows.len())
    }

    fn rows_of(&mut self, group_rows: &[Id], in_head: bool, html_rows_left: usize) -> Vec<Value> {
        let mut out = Vec::new();
        let mut spanned = false;
        for (index, &r) in group_rows.iter().enumerate() {
            let mut cells = Vec::new();
            for entry in self.dom.elements(r) {
                if self.dom.is(entry, "th") || self.dom.is(entry, "td") {
                    let cell = self.table_cell(
                        entry,
                        in_head,
                        group_rows.len() - index,
                        html_rows_left - index,
                    );
                    spanned |= cell.get("rowspan").is_some();
                    cells.push(cell);
                } else {
                    self.report(entry, Code::StructureRepaired, "Non-cell child in HTML row");
                }
            }
            let mapped = self.plain_attrs(r);
            out.push(with("table_row", cells, &mapped));
        }
        // The clamp reads every cell again; a group without a row span skips it.
        if spanned {
            self.clamp_rowspans(&mut out, group_rows);
        }
        out
    }

    /// C2-M-037: a row heads the columns when it has cells and each is a `<th>` with no `scope` or with `scope` `col`.
    fn heads_columns(&self, tr: Id) -> bool {
        let mut cells = self
            .dom
            .elements(tr)
            .into_iter()
            .filter(|&c| self.dom.is(c, "th") || self.dom.is(c, "td"))
            .peekable();
        cells.peek().is_some()
            && cells.all(|c| {
                self.dom.is(c, "th")
                    && self
                        .dom
                        .attr(c, "scope")
                        .is_none_or(|s| s.eq_ignore_ascii_case("col"))
            })
    }

    /// C2-A-093, C2-B-174: a row span ends at the last row of its group.
    fn clamp_rowspans(&mut self, rows: &mut [Value], group_rows: &[Id]) {
        let count = rows.len();
        for (index, row) in rows.iter_mut().enumerate() {
            let room = count - index;
            for cell in row
                .get_mut("children")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten()
            {
                let Some(span) = cell["rowspan"].as_u64() else {
                    continue;
                };
                if usize::try_from(span).unwrap_or(usize::MAX) <= room {
                    continue;
                }
                if let Some(&owner) = group_rows.get(index) {
                    self.report(
                        owner,
                        Code::StructureRepaired,
                        "HTML rowspan past the end of its row group clamped",
                    );
                }
                if let Some(m) = cell.as_object_mut() {
                    if room > 1 {
                        m.insert("rowspan".into(), room.into());
                    } else {
                        m.remove("rowspan");
                    }
                }
            }
        }
    }

    /// C2-M-037, C2-A-086: the first `<thead>` first and the first `<tfoot>` last. With no `<thead>`,
    /// the leading column-heading rows of the first body are the head, and a body they leave empty is dropped.
    fn table_groups(&mut self, id: Id) -> Vec<Value> {
        let groups: Vec<Id> = self
            .dom
            .elements(id)
            .into_iter()
            .filter(|&c| matches!(self.dom.tag(c), Some("thead" | "tbody" | "tfoot")))
            .collect();
        let head = groups.iter().copied().find(|&g| self.dom.is(g, "thead"));
        let foot = groups.iter().copied().find(|&g| self.dom.is(g, "tfoot"));
        let bodies: Vec<Id> = groups
            .iter()
            .copied()
            .filter(|&g| Some(g) != head && Some(g) != foot)
            .collect();
        let direct_rows = self.group_rows(id);
        let first_body = if direct_rows.is_empty() {
            bodies.first().copied()
        } else {
            Some(id)
        };
        let mut head_rows = Vec::new();
        let direct = if direct_rows.is_empty() {
            Vec::new()
        } else {
            self.body_rows(&direct_rows, head.is_none(), &mut head_rows)
        };
        let mut children = Vec::new();
        for &g in &bodies {
            if !self.dom.is(g, "tbody") {
                let tag = self.dom.tag_name(g);
                self.report(
                    g,
                    Code::StructureRepaired,
                    format!("A further {tag} read as a body"),
                );
            }
            let all = self.group_rows(g);
            let rows = self.body_rows(
                &all,
                head.is_none() && Some(g) == first_body,
                &mut head_rows,
            );
            let emptied = rows.is_empty() && Some(g) == first_body && !head_rows.is_empty();
            let mapped = self.plain_attrs(g);
            let body = with("table_body", rows, &mapped);
            if !emptied {
                children.push(body);
            } else if body.as_object().is_some_and(|m| m.len() > 2) {
                self.report(
                    g,
                    Code::AttributeDropped,
                    "The attributes of a body its head rows left empty dropped",
                );
            }
        }
        if !direct.is_empty() {
            children.insert(0, parent("table_body", direct));
        }
        if let Some(h) = head {
            let rows = self.rows(h, true);
            let mapped = self.plain_attrs(h);
            children.insert(0, with("table_head", rows, &mapped));
        } else if !head_rows.is_empty() {
            children.insert(0, parent("table_head", head_rows));
        }
        if let Some(f) = foot {
            let rows = self.rows(f, false);
            let mapped = self.plain_attrs(f);
            children.push(with("table_foot", rows, &mapped));
        }
        children
    }

    /// The rows of a body; `lead` splits its leading column-heading rows off into `head_rows`.
    fn body_rows(&mut self, all: &[Id], lead: bool, head_rows: &mut Vec<Value>) -> Vec<Value> {
        if !lead {
            return self.rows_of(all, false, all.len());
        }
        let split = all.iter().take_while(|&&r| self.heads_columns(r)).count();
        let (lead_rows, rest) = all.split_at(split);
        *head_rows = self.rows_of(lead_rows, true, all.len());
        let mut rows = self.rows_of(rest, false, rest.len());
        // C2-M-037: an unscoped `<th>` of a leading all-`<th>` row that stays in the body heads
        // its column.
        for (&tr, row) in rest.iter().zip(&mut rows) {
            let cells = self.cell_elements(tr);
            if cells.is_empty() || !cells.iter().all(|&c| self.dom.is(c, "th")) {
                break;
            }
            let values = row
                .get_mut("children")
                .and_then(Value::as_array_mut)
                .into_iter()
                .flatten();
            for (&c, cell) in cells.iter().zip(values) {
                if !self.dom.has(c, "scope")
                    && let Some(map) = cell.as_object_mut()
                {
                    map.insert("scope".into(), "col".into());
                }
            }
        }
        rows
    }

    fn cell_elements(&self, tr: Id) -> Vec<Id> {
        self.dom
            .elements(tr)
            .into_iter()
            .filter(|&c| self.dom.is(c, "th") || self.dom.is(c, "td"))
            .collect()
    }

    /// C2-H-152: the widths of a column group, a fraction each.
    fn column_widths(&mut self, id: Id) -> Vec<Option<f64>> {
        let Some(group) = self
            .dom
            .elements(id)
            .into_iter()
            .find(|&c| self.dom.is(c, "colgroup"))
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for col in self.dom.elements(group) {
            if !self.dom.is(col, "col") {
                continue;
            }
            let style = self.dom.attr(col, "style").map(str::to_string);
            let (width, only) = style.as_deref().map_or((None, true), col_style_width);
            // C2-M-041: a col style is no key; one that gives no width, holds
            // another declaration or marks its width important is reported.
            if style.is_some() && (width.is_none() || !only) {
                self.report(
                    col,
                    Code::AttributeDropped,
                    "A col style that gives no width, holds another declaration or marks its width important dropped",
                );
            }
            out.push(width);
        }
        out
    }

    fn table_columns(&mut self, width: usize, id: Id) -> Vec<Value> {
        let widths = self.column_widths(id);
        (0..width)
            .map(|i| {
                let mut column = Map::new();
                column.insert("type".into(), "table_column".into());
                if let Some(w) = widths.get(i).copied().flatten() {
                    column.insert("width".into(), w.into());
                }
                Value::Object(column)
            })
            .collect()
    }

    fn table(&mut self, id: Id) -> Value {
        let children = self.table_groups(id);
        let captions: Vec<Id> = self
            .dom
            .elements(id)
            .into_iter()
            .filter(|&c| self.dom.is(c, "caption"))
            .collect();
        // C2-M-041: each caption after the first is dropped with its content.
        for &extra in captions.iter().skip(1) {
            self.report(
                extra,
                Code::ElementDropped,
                "A second caption of a table dropped",
            );
        }
        for child in self.dom.elements(id) {
            let tag = self.dom.tag_name(child);
            if !matches!(
                &*tag,
                "caption" | "thead" | "tbody" | "tfoot" | "tr" | "colgroup"
            ) {
                self.report(
                    child,
                    Code::StructureRepaired,
                    format!("Unsupported table child {tag}"),
                );
            }
        }
        let caption = captions.first().map(|&c| self.figure_caption(c));
        let cells = super::align::placed(&children);
        let columns = self.table_columns(super::align::grid_width(&cells), id);
        let mut m = node("table");
        m.insert("children".into(), Value::Array(children));
        m.insert("columns".into(), Value::Array(columns));
        if let Some(c) = caption {
            m.insert("caption".into(), c);
        }
        self.plain_attrs(id).apply(&mut m);
        let mut v = Value::Object(m);
        if self.list_table && super::list_table::wants_list_table(&v) {
            return self.list_table(&v, id);
        }
        super::align::resolve(&mut v, &cells);
        v
    }

    fn definition_entries(&mut self, nodes: &[Id], in_group: bool) -> Vec<Value> {
        let mut out = Vec::new();
        for &child in nodes {
            match self.dom.tag(child) {
                Some("dt") => {
                    let mut children = self.inline_children(child);
                    if children.is_empty() && self.edges != super::Edges::Html {
                        children
                            .push(obj! { "type" => "comment", "form" => "line", "value" => "" });
                    }
                    let mapped = self.plain_attrs(child);
                    let term = with("definition_term", children, &mapped);
                    out.extend(self.with_content(term, child));
                }
                Some("dd") => {
                    let children = body_blocks(self.block_children(child));
                    let mapped = self.plain_attrs(child);
                    out.push(with("definition_description", children, &mapped));
                }
                // C2-M-036: the HTML Standard allows a div around a group.
                Some("div") if !in_group => {
                    // C2-M-082: the group has no attribute-bearing destination.
                    // The document audit already reports invalid attributes.
                    for (name, value) in self.dom.attrs(child).to_vec() {
                        if !super::attrs::is_carrier(&name)
                            && super::attrs::dropped_attribute(&name, &value).is_none()
                        {
                            self.report(
                                child,
                                Code::AttributeDropped,
                                format!("Attribute {name} of a description list group dropped"),
                            );
                        }
                    }
                    let kids = self.kids(child);
                    out.extend(self.definition_entries(&kids, true));
                }
                _ => {
                    if !self.dom.is_blank(child) && !self.dom.is_comment(child) {
                        self.report(
                            child,
                            Code::StructureRepaired,
                            "Non-entry child of a description list dropped",
                        );
                    }
                }
            }
        }
        out
    }

    /// Locate the leading descriptions after permitted div groups were flattened.
    fn leading_descriptions(
        &self,
        nodes: &[Id],
        count: usize,
        found: &mut Vec<Id>,
        in_group: bool,
    ) {
        for &child in nodes {
            if found.len() == count {
                return;
            }
            match self.dom.tag(child) {
                Some("dd") => found.push(child),
                Some("div") if !in_group => {
                    self.leading_descriptions(self.dom.children(child), count, found, true);
                }
                _ => {}
            }
        }
    }

    /// An orphan has no native description-list entry. Its body precedes the remaining list.
    fn repair_leading_descriptions(&mut self, id: Id, children: Vec<Value>) -> Vec<Value> {
        let first_term = children
            .iter()
            .position(|entry| ty(entry) == "definition_term");
        let count = first_term.unwrap_or(children.len());
        let mut origins = Vec::with_capacity(count);
        self.leading_descriptions(self.dom.children(id), count, &mut origins, false);

        let mut blocks = Vec::new();
        let mut remaining = Vec::new();
        for (index, mut entry) in children.into_iter().enumerate() {
            if index >= count {
                remaining.push(entry);
                continue;
            }
            self.report(
                origins.get(index).copied().unwrap_or(id),
                Code::StructureRepaired,
                "Leading description without a term unwrapped",
            );
            if ty(&entry) != "definition_description" {
                continue;
            }
            let Some(mapped) = entry.as_object_mut() else {
                continue;
            };
            if mapped.contains_key("attrs")
                || mapped.contains_key("lang")
                || mapped.contains_key("dir")
            {
                mapped.insert("type".into(), "div".into());
                blocks.push(entry);
            } else if let Some(Value::Array(body)) = mapped.remove("children") {
                blocks.extend(body);
            }
        }
        if first_term.is_some() {
            blocks.push(parent("definition_list", remaining));
        }
        let mapped = self.plain_attrs(id);
        if mapped.attrs.is_empty() && mapped.lang.is_none() && mapped.dir.is_none() {
            blocks
        } else {
            vec![with("div", blocks, &mapped)]
        }
    }

    /// C2-M-036, C2-M-070: a description list with no entry is dropped.
    fn definition_list(&mut self, id: Id) -> Vec<Value> {
        let kids = self.kids(id);
        let children = self.definition_entries(&kids, false);
        if children.is_empty() {
            self.report(
                id,
                Code::StructureRepaired,
                "Description list with no entry dropped",
            );
            return Vec::new();
        }
        if children
            .first()
            .is_some_and(|entry| ty(entry) == "definition_description")
        {
            return self.repair_leading_descriptions(id, children);
        }
        let mapped = self.plain_attrs(id);
        vec![with("definition_list", children, &mapped)]
    }

    fn fallback_block(&mut self, id: Id) -> Vec<Value> {
        if self.dom.is(id, "img") {
            // A denied `src` leaves the alt text or nothing, no image (C2-M-069).
            let children = self.html_image(id);
            let children = if let [only] = children.as_slice()
                && ty(only) == "image"
            {
                children
            } else {
                let children = self.coalesce_sourced(children);
                let children = self.normalize_breaks(children, id);
                self.trim_inline_edges(children, id)
            };
            return if children.is_empty() {
                Vec::new()
            } else {
                vec![run_paragraph(children)]
            };
        }
        let children = self.inline(id);
        let children = self.trim_inline_edges(children, id);
        if children.is_empty() {
            Vec::new()
        } else {
            vec![paragraph(children)]
        }
    }
}

/// Fold HTML line breaks and adjacent spaces in a label, retaining authored tabs.
fn normalize_div_label(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut after_break = false;
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            while out.ends_with([' ', '\t']) {
                out.pop();
            }
            after_break = true;
            continue;
        }
        if after_break {
            if c == ' ' || c == '\t' {
                continue;
            }
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            after_break = false;
        }
        if c != ' ' || !out.ends_with(' ') {
            out.push(c);
        }
    }
    out.trim_matches(' ').to_string()
}

fn without_style(mut mapped: Mapped) -> Mapped {
    let kv = &mut mapped.attrs.key_values;
    if let Some(i) = kv.iter().position(|(k, _)| k == "style") {
        let value = kv.get(i).map(|(_, v)| v.clone()).unwrap_or_default();
        let rest = if value == "list-style: none" {
            None
        } else if let Some(r) = value.strip_prefix("list-style: none; ") {
            Some(r.to_string())
        } else {
            Some(value)
        };
        match rest {
            None => {
                kv.remove(i);
            }
            Some(r) => {
                if let Some(slot) = kv.get_mut(i) {
                    slot.1 = r;
                }
            }
        }
    }
    mapped
}

fn replaced_figure_attributes(figure: &Mapped, inner: &Mapped) -> usize {
    let fields = usize::from(figure.has_language() && inner.has_language())
        + usize::from(figure.dir.is_some() && inner.dir.is_some())
        + usize::from(figure.attrs.id.is_some() && inner.attrs.id.is_some());
    fields
        + figure
            .attrs
            .key_values
            .iter()
            .filter(|(k, _)| k != "lang" && inner.attrs.key_values.iter().any(|(n, _)| n == k))
            .count()
}

/// C2-M-043, C2-A-082: the blocks with a caption slot; a figure group is one.
fn takes_caption(block: &Value, captioned: bool) -> bool {
    if !captioned && is_wrapped_image(block) {
        return true;
    }
    let kind = ty(block);
    let slot = matches!(
        kind,
        "code_block" | "block_quote" | "table" | "figure_group"
    ) || (kind == "paragraph" && block.get("role").is_some());
    slot && (!captioned || block.get("caption").is_none())
}

/// C2-M-040: a `style` exactly as a render writes it (C2-H-057).
fn cell_style(style: Option<&str>) -> Option<(Option<&'static str>, Option<&'static str>)> {
    let style = style?;
    if let Some(a) = declaration(style, "text-align: ", ALIGNS) {
        return Some((Some(a), None));
    }
    if let Some(v) = declaration(style, "vertical-align: ", VALIGNS) {
        return Some((None, Some(v)));
    }
    let gap = style.find("; ")?;
    let first = declaration(style.get(..=gap)?, "text-align: ", ALIGNS)?;
    let second = declaration(style.get(gap + 2..)?, "vertical-align: ", VALIGNS)?;
    Some((Some(first), Some(second)))
}

fn declaration(text: &str, property: &str, set: &[&'static str]) -> Option<&'static str> {
    let value = text.strip_prefix(property)?.strip_suffix(';')?;
    set.iter().copied().find(|v| *v == value)
}

/// C2-M-041, C2-B-212: `width: N%;` with N above 0 and at most 100.
/// C2-M-041: the width of the last `width` declaration with a valid `N%`, and
/// whether the style holds that one declaration and no other.
fn col_style_width(style: &str) -> (Option<f64>, bool) {
    fn trim(s: &str) -> &str {
        s.trim_matches(|c: char| c.is_ascii_whitespace())
    }
    // C2-M-041: the last width marked important applies, else the last width.
    let mut last: Option<&str> = None;
    let mut important: Option<&str> = None;
    let mut count = 0usize;
    for piece in style.split(';').map(trim).filter(|p| !p.is_empty()) {
        count += 1;
        let Some((name, value)) = piece.split_once(':') else {
            continue;
        };
        if !trim(name).eq_ignore_ascii_case("width") {
            continue;
        }
        let value = trim(value);
        match important_value(value) {
            Some(v) => important = Some(v),
            None => last = Some(value),
        }
    }
    let width = important.or(last).and_then(percent_width);
    (width, count == 1 && important.is_none())
}

/// C2-M-041: the value without its `!important` mark, where it carries one.
fn important_value(value: &str) -> Option<&str> {
    let cut = value.len().checked_sub("important".len())?;
    let (rest, mark) = (value.get(..cut)?, value.get(cut..)?);
    if !mark.eq_ignore_ascii_case("important") {
        return None;
    }
    let rest = rest.trim_end_matches(|c: char| c.is_ascii_whitespace());
    Some(
        rest.strip_suffix('!')?
            .trim_end_matches(|c: char| c.is_ascii_whitespace()),
    )
}

fn percent_width(value: &str) -> Option<f64> {
    let text = value.strip_suffix('%')?;
    let (int, frac) = match text.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (text, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(int) || frac.is_some_and(|f| !digits(f)) {
        return None;
    }
    let value: f64 = text.parse().ok()?;
    (value > 0.0 && value <= 100.0).then_some(value / 100.0)
}

/// C2-M-038: breaks in a cell become spaces, through every inline container.
fn flatten_breaks(children: &mut [Value], dropped: &mut Vec<Value>) -> bool {
    let mut changed = false;
    // Groups in carve-js order: each group front to back, nested groups last in, first out.
    let mut pending: Vec<&mut [Value]> = vec![children];
    while let Some(group) = pending.pop() {
        for child in group.iter_mut() {
            match ty(child) {
                "soft_break" | "hard_break" => {
                    let text = obj! { "type" => "text", "value" => " " };
                    dropped.push(std::mem::replace(child, text));
                    changed = true;
                }
                "ruby" => {
                    for pair in child
                        .get_mut("pairs")
                        .and_then(Value::as_array_mut)
                        .into_iter()
                        .flatten()
                    {
                        // carve-js pushes `base`, then `annotation`; the sorted keys come the other way.
                        if let Some(m) = pair.as_object_mut() {
                            let mut parts: Vec<(&super::value::Key, &mut Value)> = m
                                .iter_mut()
                                .filter(|(k, _)| k.as_str() == "base" || k.as_str() == "annotation")
                                .collect();
                            parts.reverse();
                            for (_, v) in parts {
                                pending.extend(v.as_array_mut().map(Vec::as_mut_slice));
                            }
                        }
                    }
                }
                "citation_group" => {}
                "image" => changed |= join_alt_lines(child),
                _ => {
                    if let Some(list) = child.get_mut("children").and_then(Value::as_array_mut) {
                        pending.push(list.as_mut_slice());
                    }
                }
            }
        }
    }
    changed
}

/// The `href` of the first link of each key in `keys`, as resolution gave it.
fn resolved_hrefs(
    root: &Value,
    keys: &std::collections::HashSet<String>,
) -> Vec<(String, Option<String>)> {
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    let mut pending = vec![root];
    while let Some(v) = pending.pop() {
        match v {
            Value::Array(items) => pending.extend(items.iter().rev()),
            Value::Object(m) => {
                if m.get("type").and_then(Value::as_str) == Some("link")
                    && let Some(key) = m.get("key").and_then(Value::as_str)
                    && keys.contains(key)
                    && !found.iter().any(|(k, _)| k == key)
                {
                    found.push((
                        key.to_string(),
                        m.get("href").and_then(Value::as_str).map(str::to_string),
                    ));
                }
                let mut values: Vec<&Value> = m
                    .values()
                    .filter(|v| v.is_object() || v.is_array())
                    .collect();
                values.reverse();
                pending.extend(values);
            }
            _ => {}
        }
    }
    found
}

/// C2-H-198: no definition is rebuilt for a key whose first `<a>` links `#ID`
/// where the heading lookup of the key finds the heading with that id.
pub(crate) fn rebuilt_definitions(cx: &Cx, children: &[Value]) -> Vec<Value> {
    let all: Vec<&(String, Value)> = cx.definitions.iter().collect();
    if cx.anchor_keys.is_empty() {
        return all.into_iter().map(|(_, d)| d.clone()).collect();
    }
    let mut probe_children: Vec<Value> = children.to_vec();
    probe_children.extend(
        all.iter()
            .filter(|(k, _)| !cx.anchor_keys.contains(k))
            .map(|(_, d)| d.clone()),
    );
    probe_children.extend(cx.footnotes.iter().cloned());
    super::inline::strip_sources(&mut probe_children);
    if cx.reference_forms > 0 || cx.bracket_keys > 0 || cx.ref_attrs.any_given() {
        for node in &mut probe_children {
            super::forms::strip_carrier_ids(node);
        }
    }
    let probe = super::document_of(cx, probe_children);
    let found = resolve_probe(&probe)
        .map(|resolved| {
            resolved_hrefs(
                resolved.get("children").unwrap_or(&Value::Null),
                &cx.anchor_keys,
            )
        })
        .unwrap_or_default();
    all.into_iter()
        .filter(|(k, d)| {
            !cx.anchor_keys.contains(k)
                || found
                    .iter()
                    .find(|(f, _)| f == k)
                    .map(|(_, h)| h.as_deref())
                    != Some(d["href"].as_str())
        })
        .map(|(_, d)| d.clone())
        .collect()
}

/// C2-M-050: the `#ID` of a definition that stays is a destination, so it is spelled as one in each of its references.
pub(crate) fn spell_anchors(definitions: &mut [Value], trees: [&mut Vec<Value>; 2]) {
    let mut spelled = std::collections::HashMap::new();
    for definition in definitions {
        let Some(href) = definition["href"].as_str() else {
            continue;
        };
        let url = super::inline::spelled_url(href);
        if url != href {
            let key = definition["key"].as_str().unwrap_or("").to_string();
            definition.set("href", url.clone());
            spelled.insert(key, url);
        }
    }
    if spelled.is_empty() {
        return;
    }
    for node in trees.into_iter().flatten() {
        spell_references(node, &spelled);
    }
}

fn spell_references(value: &mut Value, spelled: &std::collections::HashMap<String, String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                spell_references(item, spelled);
            }
        }
        Value::Object(map) => {
            let field = match map.get("type").and_then(Value::as_str) {
                Some("link") => "href",
                Some("image") => "src",
                _ => "",
            };
            let key = map.get("key").and_then(Value::as_str);
            if let Some(url) = key.and_then(|key| spelled.get(key))
                && let Some(destination) = map.get_mut(field)
            {
                *destination = url.clone().into();
            }
            for child in map.values_mut() {
                spell_references(child, spelled);
            }
        }
        _ => {}
    }
}

fn resolve_probe(probe: &Value) -> Option<Value> {
    let read = crate::reader::read_tree_value(probe.to_json()).ok()?;
    let arena = crate::Arena::new();
    let mut doc = read.document().in_arena(&arena);
    crate::resolve::clear_results(&mut doc);
    crate::resolve::resolve(&mut doc, &crate::Options::default(), &arena);
    serde_json::from_str::<serde_json::Value>(&crate::to_json(&doc))
        .ok()
        .map(Value::from)
}

pub(crate) fn flow(cx: &mut Cx, nodes: &[Id], host: Id, reader: Reader) -> Vec<Value> {
    cx.flow_of(nodes, host, reader)
}

/// C2-I-002, C2-I-102: an empty line, or one ending in a space or tab, needs its backslash.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Edge {
    Stanza,
    Break,
}

/// The edge before the next segment of a stanza: its start, or the `<br>` that ended the last line.
fn edge_before(lines: &[Value]) -> Edge {
    if lines.is_empty() {
        Edge::Stanza
    } else {
        Edge::Break
    }
}

fn str_value(node: &Value) -> &str {
    node["value"].as_str().unwrap_or("")
}

/// C2-M-111: the no-break spaces that lead a line read as spaces.
fn leading_spaces(children: &mut Vec<Value>) {
    let mut spaces = String::new();
    while children
        .first()
        .is_some_and(|c| ty(c) == "non_breaking_space")
    {
        children.remove(0);
        spaces.push(' ');
    }
    if let Some(first) = children.first_mut().filter(|c| ty(c) == "text")
        && let Some(Value::String(s)) = first.get_mut("value")
    {
        leading_verse_spaces(s);
    }
    if spaces.is_empty() {
        return;
    }
    if let Some(first) = children.first_mut()
        && ty(first) == "text"
    {
        let value = format!("{spaces}{}", first["value"].as_str().unwrap_or(""));
        if let Some(m) = first.as_object_mut() {
            m.insert("value".into(), value.into());
        }
    } else {
        children.insert(0, obj! { "type" => "text", "value" => spaces });
    }
}

fn needs_hard_break(children: &[Value]) -> bool {
    match children.last() {
        None => true,
        Some(last) => {
            ty(last) == "text" && last["value"].as_str().unwrap_or("").ends_with([' ', '\t'])
        }
    }
}

/// The spaces and tabs (one byte each) that end `value`.
fn trailing_horizontal(value: &str) -> usize {
    value.len() - value.trim_end_matches([' ', '\t']).len()
}

/// C2-H-043 read back: the renderer writes a space and tab run of two or more
/// columns as `&nbsp;` per column. Any other U+00A0 run was authored and stays.
fn verse_spaces(nodes: &mut [Value]) {
    for n in nodes {
        match ty(n) {
            "text" => {
                if let Some(Value::String(s)) = n.get_mut("value")
                    && s.contains('\u{a0}')
                {
                    *s = verse_text(s);
                }
            }
            "image" | "inline_footnote" => {}
            _ => {
                if let Some(Value::Array(kids)) = n.get_mut("children") {
                    verse_spaces(kids);
                }
            }
        }
    }
}

/// C2-M-111: the no-break spaces that lead a line read as spaces, unless a space or tab follows them.
fn leading_verse_spaces(s: &mut String) {
    let rest = s.trim_start_matches('\u{a0}');
    if rest.len() == s.len() || rest.starts_with([' ', '\t']) {
        return;
    }
    let count = (s.len() - rest.len()) / '\u{a0}'.len_utf8();
    *s = format!("{}{rest}", " ".repeat(count));
}

fn verse_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let mut prev: Option<char> = None;
    while let Some(at) = rest.find('\u{a0}') {
        let (head, tail) = rest.split_at(at);
        out.push_str(head);
        prev = head.chars().next_back().or(prev);
        let after = tail.trim_start_matches('\u{a0}');
        let count = (tail.len() - after.len()) / '\u{a0}'.len_utf8();
        let blank = |c: Option<char>| matches!(c, Some(' ' | '\t'));
        if !blank(prev) && !blank(after.chars().next()) && count > 1 {
            out.push_str(&" ".repeat(count));
        } else {
            out.push_str(&tail[..tail.len() - after.len()]);
        }
        prev = Some('\u{a0}');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// C2-M-116: an item or description left with no block holds the empty line comment of `- %%`.
fn body_blocks(mut children: Vec<Value>) -> Vec<Value> {
    if children.is_empty() {
        children.push(obj! { "type" => "comment", "form" => "line", "value" => "" });
    }
    children
}
