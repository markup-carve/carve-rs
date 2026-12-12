//! HTML parsing with source positions (C2-M-002, C2-M-081). html5ever locates
//! no node, so the tokenizer is fed one chunk per `<` and each token's end is
//! read from the input it left unconsumed. An element ends where the parser pops
//! it, as parse5 locates it: at the end of its own end tag, else at the start of
//! the token that closed it.

use super::dom::{Dom, Id};
use super::literal::{literal_piece_at, literal_piece_len, one_character_reference_prefix};
use super::open_stack::{
    OpenStack, Reconstructable, Traced, is_foreign_scope_boundary, is_formatting_element,
    is_scope_boundary, is_table_part, is_void,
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

mod arena;
mod settle;

use self::arena::arena;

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
    /// Character tokens the tree builder held back (table text): the token that flushes them inserts their text.
    held_chars: Cell<Option<(usize, usize)>>,
    /// Full source token of a CDATA section while its character tokens arrive.
    cdata_span: Cell<Option<(usize, usize)>>,
    /// The current character token reached a text node.
    chars_placed: Cell<bool>,
    current: Cell<Current>,
    current_name: RefCell<Option<LocalName>>,
    stack: RefCell<OpenStack>,
    /// Elements created during the current token, in order.
    created: RefCell<Vec<Id>>,
    /// How many of `created` the adoption agency made for an `<a>` or `<nobr>` start tag.
    adoption_copies: Cell<usize>,
    /// The table the tree builder is foster parenting for, instead of inserting into the current node.
    fostering: Cell<Option<Id>>,
    /// The current token inserted an element whose place on the stack the mirror could not tell.
    misplaced: Cell<bool>,
    /// The context element of a fragment, which stands for the `html` element at the bottom of the stack.
    context: Cell<Option<Id>>,
    /// Formatting elements popped while still listed as active: a reconstructed copy starts at its start tag.
    reconstructable: RefCell<Reconstructable>,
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

    /// Where text inserted during the current token lies: in held-back character tokens, if any.
    fn text_span(&self) -> Option<(usize, usize)> {
        match self.current.get() {
            Current::Chars(..) | Current::None => self.current_span(),
            _ => self.held_chars.get().or_else(|| self.current_span()),
        }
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
    /// The source token of a matched end tag, separate from the element span.
    close_tag: Option<(usize, usize)>,
    merged_tag_end: Option<usize>,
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

    fn close_at(&mut self, start: usize, end: usize) {
        self.end_at(end);
        self.close_tag = Some((start, end));
    }
}

/// The tree builder's sink: an arena whose handles are indices, with the tree operations of
/// `markup5ever_rcdom`, so no reference-counted tree is built and copied.
struct Sink {
    nodes: RefCell<Vec<Node>>,
    template_owners: RefCell<HashMap<Id, Id>>,
    t: Rc<Tracker>,
    /// While set, `elem_name` records its node (a plain flag: scope walks call `elem_name` per element).
    probing: Cell<bool>,
    probed: Cell<Option<Id>>,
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
            probing: Cell::new(false),
            probed: Cell::new(None),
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
            close_tag: None,
            merged_tag_end: None,
            open: false,
        });
        nodes.len() - 1
    }

    /// C2-M-081: a formatting element the parser makes again for a popped one starts at that one's start tag.
    fn reopen(&self, copy: Id, local: &LocalName) {
        let prior = self.t.reconstructable.borrow_mut().take(local);
        let mut nodes = self.nodes.borrow_mut();
        let Some(start_tag) = prior.and_then(|prior| nodes.get(prior)?.span) else {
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

    /// Whether `id` is an element named `local`, read without cloning its name.
    fn local_is(&self, id: Id, local: Option<&LocalName>) -> bool {
        match self.nodes.borrow().get(id).map(|n| &n.data) {
            Some(Built::Element { name, .. }) => local == Some(&name.local),
            _ => local.is_none(),
        }
    }

    /// An element created during this token goes on the stack when it is first inserted.
    fn inserted(&self, parent: Option<Id>, child: Id) {
        if !self.t.created.borrow().contains(&child) || self.t.stack.borrow().contains(child) {
            return;
        }
        let mut stack = self.t.stack.borrow_mut();
        // Foster parenting happens while the current node is the table or a section or row above it.
        if let Some(table) = self.t.fostering.get() {
            let placed = stack.pop_to(table, |id| {
                self.html_local(id).is_some_and(|l| is_table_part(&l))
            });
            self.t.misplaced.set(self.t.misplaced.get() || !placed);
            stack.push_into(None, child);
            return;
        }
        let parent = parent.map(|p| self.template_owners.borrow().get(&p).copied().unwrap_or(p));
        self.t
            .misplaced
            .set(self.t.misplaced.get() || parent.is_none());
        stack.push_into(parent, child);
    }

    fn set_span(&self, id: Id, span: (usize, usize)) {
        if let Some(n) = self.nodes.borrow_mut().get_mut(id) {
            n.span = Some(span);
        }
    }

    /// The located token reaches the text node `id`: its span starts at the first and ends at the last.
    fn text(&self, id: Id) {
        self.t.chars_placed.set(true);
        let Some((start, end)) = self.t.text_span() else {
            return;
        };
        let cdata_span = self.cdata_text_span(id, start);
        if let Some(n) = self.nodes.borrow_mut().get_mut(id) {
            if let Some((from, to)) = cdata_span {
                n.span = Some(n.span.map_or((from, to.max(end)), |(s, e)| {
                    (s.min(from), e.max(to).max(end))
                }));
                self.t.char_cursor.set(end);
                return;
            }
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

    fn cdata_text_span(&self, id: Id, start: usize) -> Option<(usize, usize)> {
        let span = self
            .t
            .cdata_span
            .get()
            .filter(|&(from, to)| start >= from && start <= to)?;
        let nodes = self.nodes.borrow();
        let parent = nodes.get(id)?.parent.and_then(|id| nodes.get(id))?;
        matches!(&parent.data, Built::Element { name, .. } if name.ns != ns!(html)).then_some(span)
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
        // A probe reads only the handle; `current_node` discards the name.
        if self.probing.get() {
            self.probed.set(Some(*target));
            return Name {
                ns: ns!(),
                local: local_name!(""),
            };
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
        let h = self.push(Built::Comment(String::from(&*text)));
        if let Current::Other(s, e) = self.t.current.get() {
            self.set_span(h, (s, e));
        }
        h
    }
    fn create_pi(&self, _target: StrTendril, data: StrTendril) -> Id {
        self.push(Built::Comment(String::from(&*data)))
    }
    fn append(&self, parent: &Id, child: NodeOrText<Id>) {
        match child {
            NodeOrText::AppendText(text) => {
                let last = self.last_child(*parent);
                if !self.merge_text(last, &text) {
                    let node = self.push(Built::Text(String::from(&*text)));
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
        self.t.fostering.set(Some(*element));
        if has_parent {
            self.append_before_sibling(element, child);
        } else {
            self.append(prev_element, child);
        }
        self.t.fostering.set(None);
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
                let node = self.push(Built::Text(String::from(&*text)));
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
        let tag_end = match self.t.current.get() {
            Current::Start(_, end) => Some(end),
            _ => None,
        };
        if let Some(Node {
            data: Built::Element {
                attrs: existing, ..
            },
            merged_tag_end,
            ..
        }) = self.nodes.borrow_mut().get_mut(*target)
        {
            let names: HashSet<QualName> = existing.iter().map(|e| e.name.clone()).collect();
            let added: Vec<_> = attrs
                .into_iter()
                .filter(|a| !names.contains(&a.name))
                .collect();
            if !added.is_empty() {
                *merged_tag_end = tag_end;
                existing.extend(added);
            }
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
                && self.local_is(*node, self.t.current_name.borrow().as_ref())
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
        let held = t.held_chars.get();
        let is_chars = matches!(t.current.get(), Current::Chars(..));
        if let (Some((start, _)), false) = (held, is_chars) {
            t.char_cursor.set(start);
        }
        t.chars_placed.set(false);
        // C2-M-003: U+0000 in text is U+FFFD, where the tree builder drops it in body text.
        let token = match token {
            Token::NullCharacterToken => Token::CharacterTokens(StrTendril::from_slice("\u{fffd}")),
            other => other,
        };
        let result = self.tb.process_token(token, line);
        t.held_chars.set(match (t.current.get(), held) {
            (Current::Chars(start, end), held) if !t.chars_placed.get() => {
                Some(held.map_or((start, end), |(s, e)| (s.min(start), e.max(end))))
            }
            (Current::Chars(..), held) => held,
            _ => None,
        });
        if t.current.get() != Current::None && !self.text_kept_stack() {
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
        // CDATA may be emitted at the start of its chunk without an inner `<`.
        // Its opener still belongs to the text token, so do not clamp its end.
        let cdata = t
            .cdata_span
            .get()
            .is_some_and(|(from, to)| start >= from && start < to);
        let continuation =
            start == chunk_start && !cdata && text.is_some_and(|part| !part.contains('<'));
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
        let in_cdata = t
            .cdata_span
            .get()
            .is_some_and(|(from, to)| chunk_start >= from && chunk_start < to);
        t.tag_start
            .set((lt && !in_cdata && !t.chunk_spoiled.get()).then_some(chunk_start));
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
        held_chars: Cell::new(None),
        cdata_span: Cell::new(None),
        chars_placed: Cell::new(false),
        current: Cell::new(Current::None),
        current_name: RefCell::new(None),
        stack: RefCell::new(OpenStack::default()),
        created: RefCell::new(Vec::new()),
        adoption_copies: Cell::new(0),
        fostering: Cell::new(None),
        misplaced: Cell::new(false),
        context: Cell::new(None),
        reconstructable: RefCell::new(Reconstructable::default()),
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
        if t.cdata_span.get().is_some_and(|(_, end)| at >= end) {
            t.cdata_span.set(None);
        }
        if lt
            && t.cdata_span.get().is_none()
            && t.tag_start.get().is_none()
            && tok
                .sink
                .tb
                .adjusted_current_node_present_but_not_in_html_namespace()
            && input[at..].starts_with("<![CDATA[")
        {
            let end = input[at..]
                .find("]]>")
                .map_or(input.len(), |close| at + close + 3);
            t.cdata_span.set(Some((at, end)));
        }
        t.chunk.set((at, next, lt));
        t.chunk_spoiled.set(false);
        let in_cdata = t
            .cdata_span
            .get()
            .is_some_and(|(from, to)| at >= from && at < to);
        if lt && !in_cdata && t.tag_start.get().is_none() {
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
