//! The elements of raw HTML whose ids and URLs an import checks.
//!
//! html5ever walks its open elements for each block start tag, so deep nesting costs quadratic time. Only the elements
//! count here and not their tree, so past the depth limit a new tree builder takes over without the outer elements.

use super::MAX_FOREIGN_DEPTH;
use super::open_stack::{Traced, is_table_part};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use html5ever::tree_builder::{TreeBuilder, TreeBuilderOpts, create_element};
use html5ever::{Attribute, LocalName, QualName, local_name, ns};
use std::cell::{Cell, RefCell};
use tree::{Id, Tree};

mod tree;

/// How many of the innermost elements the next tree builder opens again.
const KEPT: usize = 64;
/// How many of the outer elements that decide how a later tag is read it opens again.
const DECIDING: usize = 32;
/// The number of open elements at which a later tree builder is replaced.
const SIZE: usize = 192;
/// The number of start tags between two looks at the stack.
const STEP: usize = 64;

/// An element that has attributes. An attribute of SVG or `MathML` has its local name: `xlink:href` is `href`.
pub(crate) struct RawElement {
    pub name: LocalName,
    pub attrs: Vec<(LocalName, StrTendril)>,
}

/// The elements of an HTML fragment that have attributes, without the content of a template.
pub(crate) fn raw_elements(html: &str) -> Vec<RawElement> {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from_slice(html));
    let tokenizer = Tokenizer::new(Reader::default(), TokenizerOpts::default());
    while let html5ever::TokenizerResult::Script(_) = tokenizer.feed(&input) {}
    tokenizer.end();
    let Reader { builder, found, .. } = tokenizer.sink;
    let mut found = found.into_inner();
    builder.into_inner().sink.read_into(&mut found);
    found
}

struct Reader {
    builder: RefCell<TreeBuilder<Id, Tree>>,
    found: RefCell<Vec<RawElement>>,
    start_tags: Cell<usize>,
    size: Cell<usize>,
    /// Open templates around the elements of the tree builder. Their content is left out as well.
    owed: Cell<usize>,
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            builder: RefCell::new(tree_builder(false)),
            found: RefCell::default(),
            start_tags: Cell::new(0),
            size: Cell::new(MAX_FOREIGN_DEPTH + 1),
            owed: Cell::new(0),
        }
    }
}

/// The `template` context is the one parse5 takes by default: it keeps a table part that stands outside a table.
fn tree_builder(has_form: bool) -> TreeBuilder<Id, Tree> {
    let tree = Tree::default();
    let element = |name| create_element(&tree, QualName::new(None, ns!(html), name), Vec::new());
    let form = has_form.then(|| element(local_name!("form")));
    let context = element(local_name!("template"));
    TreeBuilder::new_for_fragment(tree, context, form, TreeBuilderOpts::default())
}

impl TokenSink for Reader {
    type Handle = Id;

    fn process_token(&self, token: Token, line: u64) -> TokenSinkResult<Id> {
        let kind = match &token {
            Token::TagToken(tag) => Some(tag.kind),
            _ => None,
        };
        let result = self.builder.borrow().process_token(token, line);
        // The content of a text element belongs to the tree builder that read its start tag.
        if matches!(result, TokenSinkResult::Continue) {
            match kind {
                Some(TagKind::StartTag) => self.after_start_tag(),
                Some(TagKind::EndTag) if self.owed.get() > 0 => self.after_owed_end_tag(),
                _ => {}
            }
        }
        result
    }

    fn end(&self) {
        self.builder.borrow().end();
    }

    fn adjusted_current_node_present_but_not_in_html_namespace(&self) -> bool {
        self.builder
            .borrow()
            .adjusted_current_node_present_but_not_in_html_namespace()
    }
}

impl Reader {
    fn after_start_tag(&self) {
        self.start_tags.set(self.start_tags.get() + 1);
        if self.start_tags.get().is_multiple_of(STEP) {
            let (open, has_form) = self.stack();
            if open.len() >= self.size.get() {
                self.replace_builder(&open, has_form);
            }
        }
    }

    /// Goes on in the next owed template when the last open one was closed.
    fn after_owed_end_tag(&self) {
        let (open, has_form) = self.stack();
        if !open.iter().any(|&id| self.is_html(id, "template")) {
            self.replace_builder(&open, has_form);
        }
    }

    /// The open elements above the root, bottom to top, and whether the tree builder has a form.
    fn stack(&self) -> (Vec<Id>, bool) {
        let builder = self.builder.borrow();
        builder.adjusted_current_node_present_but_not_in_html_namespace();
        let top = builder.sink.last_named();
        let traced = Traced::default();
        builder.trace_handles(&traced);
        // The document, the stack from the root to `top`, the active formatting elements, the form, the context
        // element. With only the root open, `top` is the context element.
        let mut open = traced.0.into_inner();
        let end = if open.last() == Some(&top) {
            None
        } else {
            open.iter().skip(2).position(|&id| id == top)
        };
        let mut rest = open.split_off(end.map_or(2, |at| at + 3));
        rest.pop();
        let has_form = rest.last().is_some_and(|&id| self.is_html(id, "form"));
        (open.split_off(2), has_form)
    }

    fn replace_builder(&self, open: &[Id], has_form: bool) {
        let kept = open.len().saturating_sub(KEPT);
        let deciding: Vec<usize> = (0..kept).filter(|&at| self.decides(open, at)).collect();
        let (left_out, again) = deciding.split_at(deciding.len().saturating_sub(DECIDING));
        let at = |&at: &usize| open.get(at).copied();
        let templates = left_out.iter().filter_map(at);
        let owed = self.owed.get() + templates.filter(|&id| self.is_html(id, "template")).count();
        let next = tree_builder(has_form);
        let opens = |tag| {
            let _ = next.process_token(Token::TagToken(tag), 1);
        };
        // One stands for the owed templates.
        if owed > 0 {
            opens(start_tag(local_name!("template")));
        }
        let mut opened = again
            .iter()
            .filter_map(at)
            .chain(open.iter().skip(kept).copied())
            .peekable();
        let builder = self.builder.borrow();
        if let Some(root) = opened.peek().and_then(|&id| builder.sink.foreign_root(id)) {
            opens(start_tag(root));
        }
        for id in opened {
            opens(builder.sink.start_tag(id));
        }
        drop(builder);
        let read = self.builder.replace(next);
        read.sink.read_into(&mut self.found.borrow_mut());
        self.owed.set(owed.saturating_sub(1));
        self.size.set(SIZE);
    }

    /// Whether the element is a template or part of a table, or HTML and SVG or `MathML` meet at it.
    fn decides(&self, open: &[Id], at: usize) -> bool {
        let builder = self.builder.borrow();
        let local = |at: Option<usize>| {
            at.and_then(|at| open.get(at))
                .map(|&id| builder.sink.html_name(id))
        };
        let is_html = |at| local(at).is_none_or(|name| name.is_some());
        let here = is_html(Some(at));
        here != is_html(at.checked_sub(1))
            || here != is_html(Some(at + 1))
            || local(Some(at)).flatten().is_some_and(|name| {
                is_table_part(&name)
                    || matches!(
                        name.as_ref(),
                        "template" | "select" | "table" | "caption" | "colgroup" | "td" | "th"
                    )
            })
    }

    fn is_html(&self, id: Id, name: &str) -> bool {
        self.builder
            .borrow()
            .sink
            .html_name(id)
            .is_some_and(|local| &*local == name)
    }
}

fn start_tag(name: LocalName) -> Tag {
    Tag {
        kind: TagKind::StartTag,
        name,
        self_closing: false,
        had_duplicate_attributes: false,
        attrs: Vec::new(),
    }
}

impl Tree {
    /// The element that makes the start tag of a foreign element foreign again.
    fn foreign_root(&self, id: Id) -> Option<LocalName> {
        match self.name(id).ns {
            ns!(svg) => Some(local_name!("svg")),
            ns!(mathml) => Some(local_name!("math")),
            _ => None,
        }
    }

    fn start_tag(&self, id: Id) -> Tag {
        let mut tag = start_tag(self.name(id).local.clone());
        if self.holds_html(id) {
            tag.attrs.push(Attribute {
                name: QualName::new(None, ns!(), local_name!("encoding")),
                value: "text/html".into(),
            });
        }
        tag
    }
}
