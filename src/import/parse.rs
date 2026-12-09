//! HTML parsing with source positions (C2-M-002, C2-M-081). html5ever locates
//! no node, so the tokenizer is fed one chunk per `<` and each token's end is
//! read from the input it left unconsumed. An element ends where the parser pops
//! it, as parse5 locates it: at the end of its own end tag, else at the start of
//! the token that closed it.

use super::dom::{Dom, Id, Kind, NodeData};
use super::literal::{literal_piece_at, literal_piece_len, one_character_reference_prefix};
use super::open_stack::{
    OpenStack, Traced, is_foreign_scope_boundary, is_formatting_element, is_formatting_marker,
    is_scope_boundary, is_void,
};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{
    ElemName, ElementFlags, NodeOrText, QuirksMode, TreeBuilder, TreeBuilderOpts, TreeSink,
};
use html5ever::{Attribute, LocalName, Namespace, QualName, local_name, ns};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Current {
    None,
    Start(usize, usize),
    End(usize, usize),
    Other(usize, usize),
    Chars(usize, usize),
}

struct Tracker {
    queue: BufferQueue,
    chunk: Cell<(usize, usize, bool)>,
    chunk_spoiled: Cell<bool>,
    tag_start: Cell<Option<usize>>,
    last_end: Cell<usize>,
    /// Next literal byte in the current character token not assigned to a text node.
    char_cursor: Cell<usize>,
    current: Cell<Current>,
    current_name: RefCell<Option<LocalName>>,
    stack: RefCell<OpenStack>,
    /// Elements created during the current token, in order.
    created: RefCell<Vec<Id>>,
    /// How many of `created` the adoption agency made for an `<a>` or `<nobr>` start tag.
    adoption_copies: Cell<usize>,
    /// The tree builder is inserting through foster parenting, not into the current node.
    fostering: Cell<bool>,
    /// The current token fostered an element, so the stack below it is not known from its parent.
    fostered: Cell<bool>,
    /// While set, `elem_name` records its node: the current node of the tree builder.
    probe: Cell<Option<Option<Id>>>,
    /// The context element of a fragment, which stands for the `html` element at the bottom of the stack.
    context: Cell<Option<Id>>,
    /// Formatting elements popped while still listed as active: a reconstructed copy starts at its start tag.
    reconstructable: RefCell<Vec<(Id, LocalName)>>,
    /// The tree builder pops what is still open at the end of the input.
    at_end: Cell<bool>,
    input: Rc<str>,
}

impl Tracker {
    fn consumed(&self) -> usize {
        let (_, end, _) = self.chunk.get();
        let left = self.queue.peek_front_chunk_mut().map_or(0, |c| c.len());
        end.saturating_sub(left)
    }

    fn current_span(&self) -> Option<(usize, usize)> {
        match self.current.get() {
            Current::None => None,
            Current::Start(s, e)
            | Current::End(s, e)
            | Current::Other(s, e)
            | Current::Chars(s, e) => Some((s, e)),
        }
    }

    fn tag_start(&self, end: usize) -> usize {
        self.tag_start.take().unwrap_or_else(|| {
            self.input
                .get(..end)
                .and_then(|s| s.rfind('<'))
                .unwrap_or(0)
        })
    }
}

/// A node as the tree builder leaves it, before [`arena`] puts the reachable ones in order.
enum Built {
    Document,
    Doctype,
    Text(String),
    Comment(String),
    Element {
        name: QualName,
        attrs: Vec<Attribute>,
        template: Option<Id>,
        mathml: bool,
    },
}

struct Node {
    data: Built,
    children: Vec<Id>,
    parent: Option<Id>,
    span: Option<(usize, usize)>,
    /// C2-M-081: a located element the parser has not popped yet.
    open: bool,
}

impl Node {
    /// The element ends at `end`; its content no longer moves that.
    fn end_at(&mut self, end: usize) {
        if let Some(span) = self.span.as_mut() {
            span.1 = end;
            self.open = false;
        }
    }
}

/// The tree builder's sink: an arena whose handles are indices, with the tree operations of
/// `markup5ever_rcdom`, so no reference-counted tree is built and copied.
struct Sink {
    nodes: RefCell<Vec<Node>>,
    template_owners: RefCell<HashMap<Id, Id>>,
    t: Rc<Tracker>,
}

#[derive(Debug)]
struct Name {
    ns: Namespace,
    local: LocalName,
}

impl ElemName for Name {
    fn ns(&self) -> &Namespace {
        &self.ns
    }
    fn local_name(&self) -> &LocalName {
        &self.local
    }
}

const DOCUMENT: Id = 0;

impl Sink {
    fn new(t: Rc<Tracker>) -> Self {
        let sink = Self {
            nodes: RefCell::new(Vec::new()),
            template_owners: RefCell::new(HashMap::new()),
            t,
        };
        sink.push(Built::Document);
        sink
    }

    fn push(&self, data: Built) -> Id {
        let mut nodes = self.nodes.borrow_mut();
        nodes.push(Node {
            data,
            children: Vec::new(),
            parent: None,
            span: None,
            open: false,
        });
        nodes.len() - 1
    }

    /// C2-M-081: a formatting element the parser makes again for a popped one starts at that one's start tag.
    fn reopen(&self, copy: Id, local: &LocalName) {
        let prior = {
            let mut listed = self.t.reconstructable.borrow_mut();
            let Some(at) = listed.iter().rposition(|(_, name)| name == local) else {
                return;
            };
            listed.remove(at).0
        };
        let mut nodes = self.nodes.borrow_mut();
        let Some(start_tag) = nodes.get(prior).and_then(|n| n.span) else {
            return;
        };
        if let Some(n) = nodes.get_mut(copy) {
            n.span = Some(start_tag);
            n.open = true;
        }
    }

    fn html_local(&self, id: Id) -> Option<LocalName> {
        match self.nodes.borrow().get(id).map(|n| &n.data) {
            Some(Built::Element { name, .. }) if name.ns == ns!(html) => Some(name.local.clone()),
            _ => None,
        }
    }

    fn local(&self, id: Id) -> Option<LocalName> {
        match self.nodes.borrow().get(id).map(|n| &n.data) {
            Some(Built::Element { name, .. }) => Some(name.local.clone()),
            _ => None,
        }
    }

    /// An element created during this token goes on the stack when it is first inserted.
    fn inserted(&self, parent: Option<Id>, child: Id) {
        if !self.t.created.borrow().contains(&child) || self.t.stack.borrow().contains(child) {
            return;
        }
        let parent = parent.map(|p| self.template_owners.borrow().get(&p).copied().unwrap_or(p));
        let fostered = self.t.fostering.get() || parent.is_none();
        self.t.fostered.set(self.t.fostered.get() || fostered);
        self.t
            .stack
            .borrow_mut()
            .push_into(parent.filter(|_| !fostered), child);
    }

    fn set_span(&self, id: Id, span: (usize, usize)) {
        if let Some(n) = self.nodes.borrow_mut().get_mut(id) {
            n.span = Some(span);
        }
    }

    /// The located token reaches the text node `id`: its span starts at the first and ends at the last.
    fn text(&self, id: Id) {
        let Some((start, end)) = self.t.current_span() else {
            return;
        };
        if let Some(n) = self.nodes.borrow_mut().get_mut(id) {
            // The tree builder may split a character token between an implied
            // head and body. Locate each literal piece inside that token.
            let first_start = match &n.data {
                Built::Text(value) if n.span.is_none() => {
                    let cursor = self.t.char_cursor.get().clamp(start, end);
                    let raw = self.t.input.get(cursor..end).unwrap_or("");
                    if raw.len() == value.len() {
                        self.t.char_cursor.set(end);
                        n.span = Some((cursor, end));
                        return;
                    }
                    if let Some(prefix_len) = one_character_reference_prefix(raw, value) {
                        self.t.char_cursor.set(cursor + prefix_len);
                        n.span = Some((cursor, end));
                        return;
                    }
                    let piece = literal_piece_len(raw, value)
                        .map(|len| (0, len))
                        .or_else(|| {
                            if value.chars().all(char::is_whitespace) {
                                None
                            } else {
                                literal_piece_at(raw, value)
                            }
                        });
                    if let Some((skip, len)) = piece {
                        self.t.char_cursor.set(cursor + skip + len);
                        cursor + skip
                    } else {
                        cursor
                    }
                }
                _ => start,
            };
            n.span = Some(n.span.map_or((first_start, end), |(s, e)| (s, e.max(end))));
        }
    }

    fn detach(nodes: &mut [Node], child: Id) {
        let Some(parent) = nodes.get_mut(child).and_then(|n| n.parent.take()) else {
            return;
        };
        if let Some(p) = nodes.get_mut(parent)
            && let Some(i) = p.children.iter().position(|&c| c == child)
        {
            p.children.remove(i);
        }
    }

    fn attach(&self, parent: Id, child: Id) {
        let mut nodes = self.nodes.borrow_mut();
        Self::detach(&mut nodes, child);
        if let Some(c) = nodes.get_mut(child) {
            c.parent = Some(parent);
        }
        if let Some(p) = nodes.get_mut(parent) {
            p.children.push(child);
        }
    }

    /// Appends `text` to `id` when that is a text node.
    fn merge_text(&self, id: Option<Id>, text: &str) -> bool {
        let mut nodes = self.nodes.borrow_mut();
        match id.and_then(|id| nodes.get_mut(id)) {
            Some(Node {
                data: Built::Text(t),
                ..
            }) => {
                t.push_str(text);
                true
            }
            _ => false,
        }
    }

    fn last_child(&self, parent: Id) -> Option<Id> {
        self.nodes
            .borrow()
            .get(parent)
            .and_then(|p| p.children.last().copied())
    }
}

impl TreeSink for Sink {
    type Handle = Id;
    type Output = Self;
    type ElemName<'a> = Name;

    fn finish(self) -> Self {
        self
    }
    fn parse_error(&self, _msg: Cow<'static, str>) {}
    fn get_document(&self) -> Id {
        DOCUMENT
    }
    fn elem_name<'a>(&'a self, target: &'a Id) -> Name {
        if self.t.probe.get().is_some() {
            self.t.probe.set(Some(Some(*target)));
        }
        match self.nodes.borrow().get(*target).map(|n| &n.data) {
            Some(Built::Element { name, .. }) => Name {
                ns: name.ns.clone(),
                local: name.local.clone(),
            },
            _ => Name {
                ns: ns!(),
                local: local_name!(""),
            },
        }
    }
    fn create_element(&self, name: QualName, attrs: Vec<Attribute>, flags: ElementFlags) -> Id {
        let template = flags.template.then(|| self.push(Built::Document));
        let h = self.push(Built::Element {
            name,
            attrs,
            template,
            mathml: flags.mathml_annotation_xml_integration_point,
        });
        if let Some(contents) = template {
            self.template_owners.borrow_mut().insert(contents, h);
        }
        self.t.created.borrow_mut().push(h);
        h
    }
    fn create_comment(&self, text: StrTendril) -> Id {
        let h = self.push(Built::Comment(text.to_string()));
        if let Current::Other(s, e) = self.t.current.get() {
            self.set_span(h, (s, e));
        }
        h
    }
    fn create_pi(&self, _target: StrTendril, data: StrTendril) -> Id {
        self.push(Built::Comment(data.to_string()))
    }
    fn append(&self, parent: &Id, child: NodeOrText<Id>) {
        match child {
            NodeOrText::AppendText(text) => {
                let last = self.last_child(*parent);
                if !self.merge_text(last, &text) {
                    let node = self.push(Built::Text(text.to_string()));
                    self.attach(*parent, node);
                }
                if let Some(last) = self.last_child(*parent) {
                    self.text(last);
                }
            }
            NodeOrText::AppendNode(node) => {
                self.attach(*parent, node);
                self.inserted(Some(*parent), node);
            }
        }
    }
    fn append_based_on_parent_node(&self, element: &Id, prev_element: &Id, child: NodeOrText<Id>) {
        let has_parent = self
            .nodes
            .borrow()
            .get(*element)
            .is_some_and(|n| n.parent.is_some());
        self.t.fostering.set(true);
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
        self.t.fostering.set(false);
    }
    fn append_doctype_to_document(
        &self,
        _name: StrTendril,
        _public: StrTendril,
        _system: StrTendril,
    ) {
        let h = self.push(Built::Doctype);
        self.attach(DOCUMENT, h);
        if let Some(span) = self.t.current_span() {
            self.set_span(h, span);
        }
    }
    fn get_template_contents(&self, target: &Id) -> Id {
        match self.nodes.borrow().get(*target).map(|n| &n.data) {
            Some(Built::Element {
                template: Some(c), ..
            }) => *c,
            _ => *target,
        }
    }
    fn same_node(&self, x: &Id, y: &Id) -> bool {
        x == y
    }
    fn set_quirks_mode(&self, _mode: QuirksMode) {}
    fn append_before_sibling(&self, sibling: &Id, new_node: NodeOrText<Id>) {
        let place = {
            let nodes = self.nodes.borrow();
            nodes.get(*sibling).and_then(|n| n.parent).and_then(|p| {
                let i = nodes.get(p)?.children.iter().position(|c| c == sibling)?;
                Some((p, i))
            })
        };
        let Some((parent, i)) = place else {
            return;
        };
        let child = match new_node {
            NodeOrText::AppendText(text) => {
                let prev = i
                    .checked_sub(1)
                    .and_then(|j| self.nodes.borrow().get(parent)?.children.get(j).copied());
                if self.merge_text(prev, &text) {
                    if let Some(prev) = prev {
                        self.text(prev);
                    }
                    return;
                }
                let node = self.push(Built::Text(text.to_string()));
                // The tree builder promises no text node after the insertion point.
                let mut nodes = self.nodes.borrow_mut();
                Self::detach(&mut nodes, node);
                drop(nodes);
                self.insert(parent, i, node);
                self.text(node);
                return;
            }
            NodeOrText::AppendNode(node) => node,
        };
        let mut nodes = self.nodes.borrow_mut();
        Self::detach(&mut nodes, child);
        drop(nodes);
        self.insert(parent, i, child);
        self.inserted(None, child);
    }
    fn add_attrs_if_missing(&self, target: &Id, attrs: Vec<Attribute>) {
        if let Some(Node {
            data: Built::Element {
                attrs: existing, ..
            },
            ..
        }) = self.nodes.borrow_mut().get_mut(*target)
        {
            let names: HashSet<QualName> = existing.iter().map(|e| e.name.clone()).collect();
            existing.extend(attrs.into_iter().filter(|a| !names.contains(&a.name)));
        }
    }
    fn remove_from_parent(&self, target: &Id) {
        Self::detach(&mut self.nodes.borrow_mut(), *target);
    }
    fn reparent_children(&self, node: &Id, new_parent: &Id) {
        let mut nodes = self.nodes.borrow_mut();
        let moved = nodes
            .get_mut(*node)
            .map(|n| std::mem::take(&mut n.children))
            .unwrap_or_default();
        for &c in &moved {
            if let Some(c) = nodes.get_mut(c) {
                c.parent = Some(*new_parent);
            }
        }
        if let Some(p) = nodes.get_mut(*new_parent) {
            p.children.extend(moved);
        }
    }
    fn is_mathml_annotation_xml_integration_point(&self, handle: &Id) -> bool {
        matches!(
            self.nodes.borrow().get(*handle).map(|n| &n.data),
            Some(Built::Element { mathml: true, .. })
        )
    }
    fn allow_declarative_shadow_roots(&self, _intended_parent: &Id) -> bool {
        false
    }
    /// An element open at the end of the input ends there.
    fn pop(&self, node: &Id) {
        if !self.t.at_end.get() {
            // The adoption agency of an `<a>` or `<nobr>` start tag removes the old element last.
            if matches!(self.t.current.get(), Current::Start(..))
                && self.local(*node).as_ref() == self.t.current_name.borrow().as_ref()
            {
                self.t.adoption_copies.set(self.t.created.borrow().len());
            }
            self.t.stack.borrow_mut().remove(*node);
            return;
        }
        if let Some(n) = self.nodes.borrow_mut().get_mut(*node)
            && n.open
        {
            n.end_at(self.t.input.len());
        }
    }
}

impl Sink {
    fn insert(&self, parent: Id, at: usize, child: Id) {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(c) = nodes.get_mut(child) {
            c.parent = Some(parent);
        }
        if let Some(p) = nodes.get_mut(parent) {
            let at = at.min(p.children.len());
            p.children.insert(at, child);
        }
    }
}

struct Located {
    tb: TreeBuilder<Id, Sink>,
    t: Rc<Tracker>,
}

impl TokenSink for Located {
    type Handle = Id;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Id> {
        let t = &self.t;
        let end = t.consumed();
        match &token {
            Token::TagToken(tag) => {
                let start = t.tag_start(end);
                *t.current_name.borrow_mut() = Some(tag.name.clone());
                t.current.set(match tag.kind {
                    TagKind::StartTag => Current::Start(start, end),
                    TagKind::EndTag => Current::End(start, end),
                });
                t.last_end.set(end);
                t.chunk_spoiled.set(true);
            }
            Token::CommentToken(_) | Token::DoctypeToken(_) => {
                let start = t.tag_start(end);
                t.current.set(Current::Other(start, end));
                t.last_end.set(end);
                t.chunk_spoiled.set(true);
            }
            Token::CharacterTokens(text) => {
                if text.contains('<') {
                    t.chunk_spoiled.set(true);
                }
                self.chars(end, Some(text));
            }
            Token::NullCharacterToken => self.chars(end, None),
            Token::EOFToken => {
                let len = t.input.len();
                t.current.set(Current::Other(len, len));
            }
            Token::ParseError(_) => {}
        }
        // C2-M-003: U+0000 in text is U+FFFD, where the tree builder drops it in body text.
        let token = match token {
            Token::NullCharacterToken => Token::CharacterTokens(StrTendril::from_slice("\u{fffd}")),
            other => other,
        };
        let result = self.tb.process_token(token, line);
        if t.current.get() != Current::None {
            self.settle();
        }
        t.current.set(Current::None);
        result
    }

    fn end(&self) {
        self.t.at_end.set(true);
        self.tb.end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.tb
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

impl Located {
    /// After a token: locate the elements it created and end the ones it popped.
    fn settle(&self) {
        let t = &self.t;
        let created = std::mem::take(&mut *t.created.borrow_mut());
        let adoption_copies = t.adoption_copies.replace(0);
        let own = self.locate_own(&created);
        let current = t.current.get();
        let formatting_end = matches!(current, Current::End(..))
            && t.current_name
                .borrow()
                .as_ref()
                .is_some_and(is_formatting_element);
        let rearranged = t.fostered.replace(false)
            || adoption_copies > 0
            || (formatting_end && !created.is_empty());
        let popped = self.update_stack(rearranged);
        if let (Current::End(start, end), Some(name)) = (current, t.current_name.borrow().as_ref())
        {
            self.end_root(name, start, end);
        }
        // The adoption agency of a formatting end tag makes only copies; that of a start tag makes the first ones.
        let adopted = if formatting_end {
            created.len()
        } else {
            adoption_copies
        };
        let replacements = self.replacements(created.get(..adopted).unwrap_or_default());
        for id in popped {
            self.end_popped(id, own, &replacements);
        }
        for &copy in created.get(adopted..).unwrap_or_default() {
            if Some(copy) != own
                && let Some(local) = self.tb.sink.html_local(copy)
                && is_formatting_element(&local)
            {
                self.tb.sink.reopen(copy, &local);
            }
        }
    }

    /// Brings the mirror to html5ever's stack and returns what the token popped, top first.
    fn update_stack(&self, rearranged: bool) -> Vec<Id> {
        let top = self.current_node();
        let mut stack = self.t.stack.borrow_mut();
        let known = match top {
            None => {
                stack.clear();
                true
            }
            Some(top) => !rearranged && stack.pop_above(top),
        };
        if !known {
            stack.replace(self.traced_stack(top));
        }
        stack.take_popped()
    }

    /// The names of the copies the adoption agency put on the stack in place of the elements it read.
    fn replacements(&self, copies: &[Id]) -> Vec<LocalName> {
        let stack = self.t.stack.borrow();
        copies
            .iter()
            .filter(|&&id| stack.contains(id))
            .filter_map(|&id| self.tb.sink.local(id))
            .collect()
    }

    fn ends_scope(&self, id: Id) -> bool {
        let sink = &self.tb.sink;
        match sink.html_local(id) {
            Some(html) => is_scope_boundary(&html),
            None => sink
                .local(id)
                .is_some_and(|local| is_foreign_scope_boundary(&local)),
        }
    }

    /// parse5 never pops `body` and `html` before the end of the input; their end tags end them in place.
    fn end_root(&self, name: &LocalName, start: usize, end: usize) {
        let roots = self.t.stack.borrow().bottom_two();
        let named = |id: Option<Id>, local: LocalName| {
            id.filter(|&id| self.tb.sink.html_local(id) == Some(local))
        };
        let html = named(roots[0], local_name!("html"));
        let body = named(roots[1], local_name!("body"));
        // Both end tags act only while `body` is in scope, so not in a frameset.
        let Some(body_id) = body else {
            return;
        };
        if self
            .t
            .stack
            .borrow()
            .above(body_id)
            .any(|id| self.ends_scope(id))
        {
            return;
        }
        let ends: [(Option<Id>, usize, bool); 2] = if *name == local_name!("body") {
            [(body, end, false), (None, end, false)]
        } else if *name == local_name!("html") && html.is_some() {
            [(html, end, false), (body, start, true)]
        } else {
            return;
        };
        let mut nodes = self.tb.sink.nodes.borrow_mut();
        for (id, at, only_open) in ends {
            if let Some(node) = id.and_then(|id| nodes.get_mut(id))
                && (node.open || !only_open)
            {
                node.end_at(at);
            }
        }
    }

    /// The element of a start tag is the last one the token created under its name: the adoption agency and
    /// the reconstruction of formatting elements come before it.
    fn locate_own(&self, created: &[Id]) -> Option<Id> {
        let Current::Start(s, e) = self.t.current.get() else {
            return None;
        };
        let name = self.t.current_name.borrow();
        let own = created
            .iter()
            .rev()
            .copied()
            .find(|&id| self.tb.sink.local(id).as_ref() == name.as_ref())?;
        if let Some(n) = self.tb.sink.nodes.borrow_mut().get_mut(own) {
            n.span = Some((s, e));
            n.open = true;
        }
        Some(own)
    }

    /// The tree builder's current node, read through the one query that hands it to the sink.
    fn current_node(&self) -> Option<Id> {
        self.t.probe.set(Some(None));
        self.tb
            .adjusted_current_node_present_but_not_in_html_namespace();
        let node = self.t.probe.take().flatten();
        if node.is_some() && node == self.t.context.get() {
            return self.t.stack.borrow().bottom();
        }
        node
    }

    /// The stack of open elements read whole, for a token that rearranged its middle.
    fn traced_stack(&self, top: Option<Id>) -> Vec<Id> {
        let Some(top) = top else {
            return Vec::new();
        };
        let traced = Traced::default();
        self.tb.trace_handles(&traced);
        let traced = traced.0.into_inner();
        let open = traced.get(1..).unwrap_or_default();
        match open.iter().position(|&id| id == top) {
            Some(at) => open.get(..=at).unwrap_or_default().to_vec(),
            None => open.get(..1).unwrap_or_default().to_vec(),
        }
    }

    /// C2-M-081, as parse5 locates it: an element popped by its own end tag ends with that tag, one popped by
    /// another token ends where that token starts, and an element that was never pushed ends with its start tag.
    fn end_popped(&self, id: Id, own: Option<Id>, replacements: &[LocalName]) {
        let sink = &self.tb.sink;
        let Some(local) = sink.local(id) else {
            return;
        };
        let by_name = self.t.current_name.borrow().as_ref() == Some(&local);
        let end = self.popped_end(id, own, by_name, replacements.contains(&local));
        let mut nodes = sink.nodes.borrow_mut();
        let Some(node) = nodes.get_mut(id) else {
            return;
        };
        let located = node.open;
        match end {
            Some(end) => node.end_at(end),
            None => node.open = false,
        }
        drop(nodes);
        if let Some(html) = sink.html_local(id) {
            self.note_reconstructable(id, html, located, by_name);
        }
    }

    /// Where a popped element ends, or `None` when it keeps the end of its start tag.
    fn popped_end(&self, id: Id, own: Option<Id>, by_name: bool, copied: bool) -> Option<usize> {
        match self.t.current.get() {
            Current::End(_, e) if by_name => Some(e),
            // The adoption agency replaces an element with a copy without popping it.
            _ if copied && !by_name => None,
            // parse5 never pushes a void or self-closing element.
            _ if Some(id) == own
                && self
                    .tb
                    .sink
                    .html_local(id)
                    .is_none_or(|html| is_void(&html)) =>
            {
                None
            }
            Current::Start(s, _)
            | Current::End(s, _)
            | Current::Other(s, _)
            | Current::Chars(s, _) => Some(s),
            Current::None => Some(self.t.input.len()),
        }
    }

    /// A formatting element popped by another token stays active and may be made again; closing a cell, or a
    /// marker by its own end tag, clears the ones opened inside it.
    fn note_reconstructable(&self, id: Id, html: LocalName, located: bool, by_name: bool) {
        let mut listed = self.t.reconstructable.borrow_mut();
        let own_end = matches!(self.t.current.get(), Current::End(..)) && by_name;
        if is_formatting_marker(&html)
            && (matches!(html.as_ref(), "td" | "th" | "caption") || own_end)
        {
            listed.retain(|&(listed_id, _)| listed_id < id);
        } else if located && !by_name && is_formatting_element(&html) {
            listed.push((id, html));
        }
    }

    fn chars(&self, end: usize, text: Option<&str>) {
        let t = &self.t;
        let start = t.last_end.get().min(end);
        // A character reference may flush when the next `<` chunk is already
        // being tokenized. A literal `<` in that chunk, however, belongs to it.
        let (chunk_start, _, tag_chunk) = t.chunk.get();
        let deferred = t
            .input
            .get(start..chunk_start)
            .is_some_and(|source| source.starts_with('&'));
        let continuation = start == chunk_start && text.is_some_and(|part| !part.contains('<'));
        let end = if tag_chunk && (deferred || continuation) {
            end.min(chunk_start)
        } else {
            end
        };
        // The tokenizer emits a CR as a line feed before it reads the LF of the pair, which belongs to this token too.
        let bytes = t.input.as_bytes();
        let end = if end > start
            && bytes.get(end - 1) == Some(&b'\r')
            && bytes.get(end) == Some(&b'\n')
        {
            end + 1
        } else {
            end
        };
        t.current.set(Current::Chars(start, end));
        t.char_cursor.set(start);
        t.last_end.set(end);
        let (chunk_start, _, lt) = t.chunk.get();
        t.tag_start
            .set((lt && !t.chunk_spoiled.get()).then_some(chunk_start));
    }
}

fn tracker(input: &str) -> Rc<Tracker> {
    Rc::new(Tracker {
        queue: BufferQueue::default(),
        chunk: Cell::new((0, 0, false)),
        chunk_spoiled: Cell::new(false),
        tag_start: Cell::new(None),
        last_end: Cell::new(0),
        char_cursor: Cell::new(0),
        current: Cell::new(Current::None),
        current_name: RefCell::new(None),
        stack: RefCell::new(OpenStack::default()),
        created: RefCell::new(Vec::new()),
        adoption_copies: Cell::new(0),
        fostering: Cell::new(false),
        fostered: Cell::new(false),
        probe: Cell::new(None),
        context: Cell::new(None),
        reconstructable: RefCell::new(Vec::new()),
        at_end: Cell::new(false),
        input: Rc::from(input),
    })
}

fn run(input: &str, tok: &Tokenizer<Located>, t: &Tracker) {
    // One shared buffer: each chunk is a view of it, not a copy.
    let whole = StrTendril::from_slice(input);
    let mut at = 0;
    while at < input.len() {
        let next = input
            .get(at + 1..)
            .and_then(|rest| rest.find('<'))
            .map_or(input.len(), |i| at + 1 + i);
        let lt = input.as_bytes().get(at) == Some(&b'<');
        t.chunk.set((at, next, lt));
        t.chunk_spoiled.set(false);
        if lt && t.tag_start.get().is_none() {
            t.tag_start.set(Some(at));
        }
        let chunk = match (u32::try_from(at), u32::try_from(next - at)) {
            (Ok(from), Ok(len)) => whole.subtendril(from, len),
            _ => StrTendril::from_slice(input.get(at..next).unwrap_or("")),
        };
        t.queue.push_back(chunk);
        while let html5ever::TokenizerResult::Script(_) = tok.feed(&t.queue) {}
        at = next;
    }
    tok.end();
}

fn opts() -> TreeBuilderOpts {
    TreeBuilderOpts {
        scripting_enabled: true,
        ..TreeBuilderOpts::default()
    }
}

/// A document (C2-M-002): the children of the document node.
pub(crate) fn document(input: &str) -> Dom {
    let t = tracker(input);
    let tb = TreeBuilder::new(Sink::new(t.clone()), opts());
    let tok = Tokenizer::new(Located { tb, t: t.clone() }, TokenizerOpts::default());
    run(input, &tok, &t);
    let nodes = tok.sink.tb.sink.nodes.take();
    arena(nodes, None)
}

/// A fragment (C2-M-002) with a `body` element as the context.
pub(crate) fn fragment(input: &str) -> Dom {
    let t = tracker(input);
    let sink = Sink::new(t.clone());
    let context = html5ever::tree_builder::create_element(
        &sink,
        QualName::new(None, ns!(html), local_name!("body")),
        Vec::new(),
    );
    t.context.set(Some(context));
    let tb = TreeBuilder::new_for_fragment(sink, context, None, opts());
    t.created.borrow_mut().clear();
    let tokenizer = TokenizerOpts {
        initial_state: Some(tb.tokenizer_state_for_context_elem(true)),
        ..TokenizerOpts::default()
    };
    let tok = Tokenizer::new(Located { tb, t: t.clone() }, tokenizer);
    run(input, &tok, &t);
    let nodes = tok.sink.tb.sink.nodes.take();
    let root = nodes
        .get(DOCUMENT)
        .and_then(|d| d.children.first().copied());
    arena(nodes, Some(root))
}

fn kind_of(data: Built) -> Kind {
    match data {
        Built::Document => Kind::Fragment,
        Built::Doctype => Kind::Doctype,
        Built::Text(text) => Kind::Text(text),
        Built::Comment(text) => Kind::Comment(text),
        Built::Element { name, attrs, .. } => Kind::Element {
            html: name.ns == ns!(html),
            name: name.local,
            attrs: attrs
                .into_iter()
                .map(|a| {
                    let local = a.name.local.to_string();
                    let name = match &a.name.prefix {
                        Some(p) => format!("{p}:{local}"),
                        None => local,
                    };
                    (name, a.value.to_string())
                })
                .collect(),
        },
    }
}

/// The nodes reachable from the document in preorder, a template's content after its children, without
/// recursion. `root` names the node whose children are the top: the document's own children when `None`,
/// none when `Some(None)`.
fn arena(mut built: Vec<Node>, root: Option<Option<Id>>) -> Dom {
    let mut dom = Dom::default();
    dom.nodes.reserve(built.len());
    let mut take = |id: Id| {
        built.get_mut(id).map(|n| {
            (
                std::mem::replace(&mut n.data, Built::Document),
                std::mem::take(&mut n.children),
                n.span,
            )
        })
    };
    let (_, document_children, _) = take(DOCUMENT).unwrap_or((Built::Document, Vec::new(), None));
    let children = match root {
        None => document_children,
        Some(Some(r)) => take(r).map(|(_, c, _)| c).unwrap_or_default(),
        Some(None) => Vec::new(),
    };
    let top = dom.push(NodeData {
        kind: Kind::Fragment,
        children: Vec::new(),
        parent: None,
        content: None,
        span: None,
    });
    let mut pending: Vec<(Id, Id, bool)> =
        children.iter().rev().map(|&c| (c, top, false)).collect();
    while let Some((h, parent, is_content)) = pending.pop() {
        let Some((data, children, span)) = take(h) else {
            continue;
        };
        let template = match &data {
            Built::Element { template, .. } => *template,
            _ => None,
        };
        let id = dom.push(NodeData {
            kind: kind_of(data),
            children: Vec::with_capacity(children.len()),
            parent: Some(parent),
            content: None,
            span,
        });
        if let Some(p) = dom.nodes.get_mut(parent) {
            if is_content {
                p.content = Some(id);
            } else {
                p.children.push(id);
            }
        }
        if let Some(c) = template {
            pending.push((c, id, true));
        }
        pending.extend(children.iter().rev().map(|&c| (c, id, false)));
    }
    dom.root = top;
    dom
}
