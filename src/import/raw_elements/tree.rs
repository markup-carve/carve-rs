//! The tree of a [`super::Reader`]: elements only.

use super::RawElement;
use html5ever::tendril::StrTendril;
use html5ever::tree_builder::{ElemName, ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::{Attribute, LocalName, Namespace, QualName, local_name, ns};
use std::borrow::Cow;
use std::cell::{Cell, Ref, RefCell};
use std::collections::HashSet;

pub(super) type Id = usize;

const DOCUMENT: Id = 0;

struct Node {
    name: QualName,
    attrs: Vec<Attribute>,
    parent: Option<Id>,
    children: Vec<Id>,
    /// The node that holds the content of a template.
    content: Option<Id>,
    /// An `annotation-xml` that holds HTML.
    holds_html: bool,
}

impl Node {
    fn new(name: QualName, attrs: Vec<Attribute>) -> Self {
        Self {
            name,
            attrs,
            parent: None,
            children: Vec::new(),
            content: None,
            holds_html: false,
        }
    }

    /// A node that is no element.
    fn plain() -> Self {
        Self::new(QualName::new(None, ns!(), local_name!("")), Vec::new())
    }
}

struct Nodes {
    list: Vec<Node>,
    /// What an id that is not in the list stands for.
    missing: Node,
}

impl Nodes {
    fn at(&self, id: Id) -> &Node {
        self.list.get(id).unwrap_or(&self.missing)
    }

    fn at_mut(&mut self, id: Id) -> &mut Node {
        self.list.get_mut(id).unwrap_or(&mut self.missing)
    }

    fn detach(&mut self, child: Id) {
        if let Some(parent) = self.at_mut(child).parent.take() {
            let siblings = &mut self.at_mut(parent).children;
            if let Some(at) = siblings.iter().rposition(|&id| id == child) {
                siblings.remove(at);
            }
        }
    }
}

pub(super) struct Tree {
    nodes: RefCell<Nodes>,
    last_named: Cell<Id>,
}

impl Default for Tree {
    fn default() -> Self {
        Self {
            nodes: RefCell::new(Nodes {
                list: vec![Node::plain()],
                missing: Node::plain(),
            }),
            last_named: Cell::new(DOCUMENT),
        }
    }
}

impl Tree {
    fn push(&self, node: Node) -> Id {
        let nodes = &mut self.nodes.borrow_mut().list;
        nodes.push(node);
        nodes.len() - 1
    }

    /// The node whose name the tree builder asked for last.
    pub(super) fn last_named(&self) -> Id {
        self.last_named.get()
    }

    pub(super) fn name(&self, id: Id) -> Ref<'_, QualName> {
        Ref::map(self.nodes.borrow(), |nodes| &nodes.at(id).name)
    }

    pub(super) fn html_name(&self, id: Id) -> Option<LocalName> {
        let name = self.name(id);
        (name.ns == ns!(html)).then(|| name.local.clone())
    }

    pub(super) fn holds_html(&self, id: Id) -> bool {
        self.nodes.borrow().at(id).holds_html
    }

    /// Adds the elements that have attributes, without the content of a template.
    pub(super) fn read_into(self, found: &mut Vec<RawElement>) {
        let mut nodes = self.nodes.into_inner();
        let mut pending = vec![DOCUMENT];
        while let Some(parent) = pending.pop() {
            for child in std::mem::take(&mut nodes.at_mut(parent).children) {
                pending.push(child);
                let node = nodes.at_mut(child);
                if !node.attrs.is_empty() {
                    found.push(RawElement {
                        name: node.name.local.clone(),
                        attrs: std::mem::take(&mut node.attrs)
                            .into_iter()
                            .map(|attr| (attr.name.local, attr.value))
                            .collect(),
                    });
                }
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Name<'a>(Ref<'a, QualName>);

impl ElemName for Name<'_> {
    fn ns(&self) -> &Namespace {
        &self.0.ns
    }

    fn local_name(&self) -> &LocalName {
        &self.0.local
    }
}

impl TreeSink for Tree {
    type Handle = Id;
    type Output = Self;
    type ElemName<'a> = Name<'a>;

    fn finish(self) -> Self {
        self
    }

    fn parse_error(&self, _msg: Cow<'static, str>) {}

    fn get_document(&self) -> Id {
        DOCUMENT
    }

    fn elem_name<'a>(&'a self, target: &'a Id) -> Name<'a> {
        self.last_named.set(*target);
        Name(self.name(*target))
    }

    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Id {
        let content = flags.template.then(|| self.push(Node::plain()));
        self.push(Node {
            content,
            holds_html: flags.mathml_annotation_xml_integration_point,
            ..Node::new(name, attrs)
        })
    }

    fn create_comment(&self, _text: StrTendril) -> Id {
        self.push(Node::plain())
    }

    fn create_pi(&self, _target: StrTendril, data: StrTendril) -> Id {
        self.create_comment(data)
    }

    fn append(&self, parent: &Id, child: NodeOrText<Id>) {
        if let NodeOrText::AppendNode(child) = child {
            let mut nodes = self.nodes.borrow_mut();
            nodes.detach(child);
            nodes.at_mut(child).parent = Some(*parent);
            nodes.at_mut(*parent).children.push(child);
        }
    }

    fn append_based_on_parent_node(&self, element: &Id, prev: &Id, child: NodeOrText<Id>) {
        let has_parent = self.nodes.borrow().at(*element).parent.is_some();
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev, child);
        }
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    fn get_template_contents(&self, target: &Id) -> Id {
        self.nodes.borrow().at(*target).content.unwrap_or(*target)
    }

    fn same_node(&self, x: &Id, y: &Id) -> bool {
        x == y
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Id, child: NodeOrText<Id>) {
        let NodeOrText::AppendNode(child) = child else {
            return;
        };
        let mut nodes = self.nodes.borrow_mut();
        nodes.detach(child);
        let parent = nodes.at(*sibling).parent;
        nodes.at_mut(child).parent = parent;
        if let Some(parent) = parent {
            let siblings = &mut nodes.at_mut(parent).children;
            let at = siblings.iter().rposition(|id| id == sibling);
            siblings.insert(at.unwrap_or(siblings.len()), child);
        }
    }

    fn add_attrs_if_missing(&self, target: &Id, attrs: Vec<Attribute>) {
        let mut nodes = self.nodes.borrow_mut();
        let present = &mut nodes.at_mut(*target).attrs;
        let names: HashSet<QualName> = present.iter().map(|attr| attr.name.clone()).collect();
        present.extend(attrs.into_iter().filter(|attr| !names.contains(&attr.name)));
    }

    fn remove_from_parent(&self, target: &Id) {
        self.nodes.borrow_mut().detach(*target);
    }

    fn reparent_children(&self, node: &Id, new_parent: &Id) {
        let mut nodes = self.nodes.borrow_mut();
        let children = std::mem::take(&mut nodes.at_mut(*node).children);
        for &child in &children {
            nodes.at_mut(child).parent = Some(*new_parent);
        }
        nodes.at_mut(*new_parent).children.extend(children);
    }

    fn is_mathml_annotation_xml_integration_point(&self, id: &Id) -> bool {
        self.holds_html(*id)
    }
}
