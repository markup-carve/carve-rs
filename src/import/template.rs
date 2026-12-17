//! C2-H-187, C2-H-217 and C2-H-227. Read the text of document templates as Carve blocks.

use super::dom::Id;
use super::inline::ty;
use super::notes::is_footnote_section;
use super::value::Value;
use super::{Code, Cx};
use crate::ast::NodeKind;

fn without_pos(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("pos");
            m.remove("segments");
            m.values_mut().for_each(without_pos);
        }
        Value::Array(a) => a.iter_mut().for_each(without_pos),
        _ => {}
    }
}

/// The blocks of the requested kind a template text holds, or `None` where it holds anything else.
fn template_blocks(text: &str, kind: NodeKind) -> Option<Vec<Value>> {
    let tree: Value = serde_json::from_str::<serde_json::Value>(&crate::tree_json(
        text,
        &crate::RenderOptions::default(),
    ))
    .ok()?
    .into();
    let mut out = Vec::new();
    for child in tree
        .get("children")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if NodeKind::from_name(ty(child)) != kind {
            return None;
        }
        let mut child = child.clone();
        without_pos(&mut child);
        out.push(child);
    }
    (!out.is_empty()).then_some(out)
}

const CARRIERS: [(&str, NodeKind); 3] = [
    ("data-carve-abbreviations", NodeKind::AbbreviationDef),
    ("data-carve-frontmatter", NodeKind::Frontmatter),
    ("data-carve-snippets", NodeKind::SnippetDefinition),
];

fn collect_template(cx: &mut Cx, id: Id) {
    let names = CARRIERS.map(|(name, kind)| cx.dom.has(id, name).then_some((name, kind)));
    let mut carriers = names.into_iter().flatten();
    let Some((name, kind)) = carriers.next() else {
        return;
    };
    if carriers.next().is_some() {
        for (name, _) in names.into_iter().flatten() {
            cx.ignored_carrier(id, name, "the template has conflicting carriers");
        }
        cx.templates.insert(id, Vec::new());
        return;
    }
    let found = read(cx, id, name, kind).unwrap_or_default();
    if kind == NodeKind::AbbreviationDef {
        for definition in &found {
            let key = definition["key"].as_str().unwrap_or("").to_string();
            cx.abbreviations
                .entry(key)
                .or_insert_with(|| definition.clone());
        }
    }
    cx.templates.insert(id, found);
}

fn read(cx: &mut Cx, id: Id, carrier: &str, kind: NodeKind) -> Option<Vec<Value>> {
    let nodes: Vec<Id> = cx
        .dom
        .node(id)
        .content
        .map(|c| cx.dom.children(c).to_vec())
        .unwrap_or_default();
    if !nodes.iter().all(|&n| cx.dom.is_text(n)) {
        cx.ignored_carrier(id, carrier, "the template holds markup");
        return None;
    }
    let text: String = nodes.iter().map(|&n| cx.dom.text(n)).collect();
    let found = template_blocks(&text, kind);
    if found.is_none() {
        cx.ignored_carrier(
            id,
            carrier,
            "the template does not hold only the required blocks",
        );
    } else if kind == NodeKind::SnippetDefinition {
        cx.snippet_scope(id);
    }
    found
}

/// Reads every template that stands where a render writes one: among the
/// children of the document, or of a section it opened at a heading.
pub(crate) fn collect(cx: &mut Cx, nodes: &[Id]) {
    let mut pending: Vec<Id> = nodes.iter().rev().copied().collect();
    while let Some(n) = pending.pop() {
        if !cx.dom.is_element(n) {
            continue;
        }
        if cx.dom.is(n, "template") && cx.dom.is_html(n) {
            collect_template(cx, n);
        } else if matches!(cx.dom.tag(n), Some("html" | "body"))
            || (cx.dom.is(n, "section")
                && !is_footnote_section(&cx.dom, n)
                && cx.section_heading(n).is_some())
        {
            pending.extend(cx.dom.children(n).iter().rev());
        }
    }
}

impl Cx {
    /// C2-M-066: with `rawHtml` off, raw content is dropped and reported.
    pub(crate) fn keeps_raw(&mut self, id: Id) -> bool {
        self.misplaced_template(id);
        if self.raw_html {
            return true;
        }
        self.report(
            id,
            Code::ElementDropped,
            "Raw content dropped with rawHtml off",
        );
        false
    }

    /// Rejected frontmatter falls through to the ordinary raw HTML policy.
    pub(super) fn document_template(&self, id: Id) -> Option<Vec<Value>> {
        let found = self.templates.get(&id)?;
        if found.is_empty() && self.dom.has(id, "data-carve-frontmatter") {
            return None;
        }
        Some(found.clone())
    }

    fn misplaced_template(&mut self, id: Id) {
        if self.dom.is_element(id) && !self.templates.contains_key(&id) {
            for (name, _) in CARRIERS {
                if self.dom.has(id, name) {
                    self.ignored_carrier(
                        id,
                        name,
                        "a template is read only at the top level of the flow",
                    );
                }
            }
        }
    }
}
