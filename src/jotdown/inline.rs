use crate::jotdown::attr;
use crate::jotdown::lex;
use crate::jotdown::CowStr;

use lex::Delimiter;
use lex::Sequence;
use lex::Symbol;

use Atom::*;
use Container::*;
use ControlFlow::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Atom<'s> {
    FootnoteReference { label: &'s str },
    Symbol(&'s str),
    Softbreak,
    Hardbreak,
    Escape,
    Nbsp,
    Ellipsis,
    EnDash,
    EmDash,
    /// `paired`: one of two marks djot.js reads as a quoted container, which has no text of its own.
    Quote { ty: QuoteType, left: bool, paired: bool },
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Container<'s> {
    Span,
    Subscript,
    Superscript,
    Insert,
    Delete,
    Emphasis,
    Strong,
    Mark,
    Verbatim,
    RawFormat { format: &'s str },
    InlineMath,
    DisplayMath,
    ReferenceLink(CowStrIndex),
    ReferenceImage(CowStrIndex),
    InlineLink(CowStrIndex),
    InlineImage(CowStrIndex),
    Autolink(&'s str),
}

type CowStrIndex = u32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuoteType {
    Single,
    Double,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKind<'s> {
    Enter(Container<'s>),
    Exit(Container<'s>),
    Atom(Atom<'s>),
    Str,
    Empty, // dummy to hold attributes
    Attributes {
        container: bool,
        attrs: AttributesIndex,
    },
    Placeholder,
}

type AttributesIndex = u32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event<'s> {
    pub kind: EventKind<'s>,
    pub span: std::ops::Range<usize>,
}

#[derive(Clone)]
struct Input<'s> {
    src: &'s str,
    /// Lexer.
    lexer: lex::Lexer<'s>,
    /// The block is complete, the final line has been provided.
    complete: bool,
    /// Span of current line.
    span_line: std::ops::Range<usize>,
    /// Upcoming lines within the current block.
    ahead: std::collections::VecDeque<std::ops::Range<usize>>,
    /// Span of current event.
    span: std::ops::Range<usize>,
}

impl<'s> Input<'s> {
    fn new(src: &'s str) -> Self {
        Self {
            src,
            lexer: lex::Lexer::new(b""),
            complete: false,
            span_line: 0..0,
            ahead: std::collections::VecDeque::new(),
            span: 0..0,
        }
    }

    fn feed_line(&mut self, line: std::ops::Range<usize>, last: bool) {
        debug_assert!(!self.complete);
        self.complete = last;
        if self.lexer.ahead().is_empty() {
            if let Some(next) = self.ahead.pop_front() {
                self.set_current_line(next);
                self.ahead.push_back(line);
            } else {
                self.set_current_line(line);
            }
        } else {
            self.ahead.push_back(line);
        }
    }

    fn set_current_line(&mut self, line: std::ops::Range<usize>) {
        self.lexer = lex::Lexer::new(&self.src.as_bytes()[line.clone()]);
        self.span = line.start..line.start;
        self.span_line = line;
    }

    fn reset(&mut self) {
        self.lexer = lex::Lexer::new(b"");
        self.complete = false;
        self.ahead.clear();
    }

    fn last(&self) -> bool {
        self.complete && self.ahead.is_empty()
    }

    fn eat(&mut self) -> Option<lex::Token> {
        let tok = self.lexer.next();
        if let Some(t) = &tok {
            self.span.end += t.len;
        }
        tok
    }

    fn peek(&mut self) -> Option<&lex::Token> {
        self.lexer.peek()
    }

    fn closing_quote_ahead(&self, mark: u8) -> bool {
        let bytes = &self.src.as_bytes()[self.span.end..];
        let mut at = 0;
        let mut depth = 0usize;
        while let Some(&byte) = bytes.get(at) {
            match byte {
                b'\n' | b'\r' => return false,
                b'\\' => at += 2,
                b'(' => {
                    depth += 1;
                    at += 1;
                }
                b')' if depth == 0 => return false,
                b')' => {
                    depth -= 1;
                    at += 1;
                }
                byte if byte == mark => {
                    return bytes[at + 1..]
                        .iter()
                        .copied()
                        .skip_while(u8::is_ascii_whitespace)
                        .next()
                        == Some(b')');
                }
                _ => at += 1,
            }
        }
        false
    }

    fn reset_span(&mut self) {
        self.span.start = self.span.end;
    }

    fn ahead_raw_format(&mut self) -> Option<std::ops::Range<usize>> {
        if matches!(
            self.lexer.peek().map(|t| &t.kind),
            Some(lex::Kind::Open(Delimiter::BraceEqual))
        ) {
            let mut end = false;
            let len = self
                .lexer
                .ahead()
                .iter()
                .skip(2) // {=
                .take_while(|c| {
                    // djot.js `\{=[^\s{}`]+\}`
                    if matches!(**c, b'{' | b'`') {
                        return false;
                    }
                    if **c == b'}' {
                        end = true;
                    }
                    !end && !c.is_ascii_whitespace()
                })
                .count();
            let format_start = self.span.end + 2;
            let valid_format = self
                .src
                .get(format_start..format_start + len)
                .is_some_and(|format| {
                    format
                        .chars()
                        .all(|c| c == '\u{85}' || !(c.is_whitespace() || c == '\u{feff}'))
                });
            (len > 0 && end && valid_format).then(|| {
                let tok = self.eat();
                debug_assert_eq!(
                    tok,
                    Some(lex::Token {
                        kind: lex::Kind::Open(Delimiter::BraceEqual),
                        len: 2,
                    })
                );
                self.lexer.skip_ahead(len + 1);
                self.span.end..(self.span.end + len)
            })
        } else {
            None
        }
    }
}

#[derive(Clone)]
struct VerbatimState {
    event_opener: usize,
    len_opener: u8,
    non_whitespace_encountered: bool,
    non_whitespace_last: Option<(lex::Kind, usize)>,
}

#[derive(Clone)]
struct AttributesState {
    elem_ty: AttributesElementType,
    end_attr: usize,
    valid_lines: usize,
    validator: attr::Validator,
}

#[derive(Clone)]
enum AttributesElementType {
    Container { e_placeholder: usize },
    /// Attributes of an element whose events are all pushed.
    Ahead { enter_index: usize },
    Word,
}

#[derive(Clone)]
pub struct Parser<'s> {
    input: Input<'s>,
    /// Stack with kind and index of _potential_ openers for containers.
    openers: Vec<(Opener, usize)>,
    /// Per closer class, the indices into `openers` of the openers in that class, ascending.
    opener_classes: [Vec<usize>; OPENER_CLASSES],
    /// carve-rs: the first byte of the current leaf.
    leaf_start: Option<usize>,
    /// carve-rs: the open parentheses inside each open link destination, by its opener.
    destination_parens: Vec<(usize, usize, Option<u8>)>,
    /// End of a rejected attribute run whose inner brace must stay literal.
    rejected_attribute_until: usize,
    /// End of a rejected comment run whose inner comment opener stays literal.
    rejected_comment_until: usize,
    /// Buffer queue for next events. Events are buffered until no modifications due to future
    /// characters are needed.
    events: std::collections::VecDeque<Event<'s>>,
    /// State if inside a verbatim container.
    verbatim: Option<VerbatimState>,
    /// State if currently parsing potential attributes.
    attributes: Option<AttributesState>,
    /// Storage of cow strs, used to reduce size of [`Container`].
    pub(crate) store_cowstrs: Vec<CowStr<'s>>,
    /// Storage of attributes, used to reduce size of [`EventKind`].
    pub(crate) store_attributes: Vec<attr::Attributes<'s>>,
}

enum ControlFlow {
    /// At least one event has been emitted, continue parsing the line.
    Continue,
    /// Next line is needed to emit an event.
    Next,
    /// More lines are needed to emit an event. Unlike for the `Next` variant, the internal ahead
    /// buffer has already been examined, and more lines need to retrieved from the block parser.
    More,
    /// Parsing of the line is completed.
    Done,
}

impl<'s> Parser<'s> {
    pub fn new(src: &'s str) -> Self {
        Self {
            input: Input::new(src),
            openers: Vec::new(),
            opener_classes: Default::default(),
            destination_parens: Vec::new(),
            rejected_attribute_until: 0,
            rejected_comment_until: 0,
            leaf_start: None,
            events: std::collections::VecDeque::new(),
            verbatim: None,
            attributes: None,
            store_cowstrs: Vec::new(),
            store_attributes: Vec::new(),
        }
    }

    pub fn feed_line(&mut self, line: std::ops::Range<usize>, last: bool) {
        self.leaf_start.get_or_insert(line.start);
        self.input.feed_line(line, last);
    }

    pub fn reset(&mut self) {
        debug_assert!(self.events.is_empty());
        self.input.reset();
        self.openers.clear();
        self.opener_classes.iter_mut().for_each(Vec::clear);
        self.destination_parens.clear();
        self.rejected_attribute_until = 0;
        self.rejected_comment_until = 0;
        self.leaf_start = None;
        debug_assert!(self.attributes.is_none());
        debug_assert!(self.verbatim.is_none());
        self.store_cowstrs.clear();
        self.store_attributes.clear();
    }

    fn push_sp(&mut self, kind: EventKind<'s>, span: std::ops::Range<usize>) {
        self.events.push_back(Event { kind, span });
    }

    fn push(&mut self, kind: EventKind<'s>) -> ControlFlow {
        self.push_sp(kind, self.input.span.clone());
        Continue
    }

    fn parse_event(&mut self) -> ControlFlow {
        self.input.reset_span();

        if let Some(first) = self.input.eat() {
            if self.input.span.start < self.rejected_comment_until
                && matches!(first.kind, lex::Kind::Open(Delimiter::Brace))
            {
                return self.push(EventKind::Str);
            }
            if self.input.span.start < self.rejected_attribute_until
                && matches!(first.kind, lex::Kind::Open(Delimiter::BraceQuote1 | Delimiter::BraceQuote2))
            {
                let brace = self.input.span.start;
                self.push_sp(EventKind::Str, brace..brace + 1);
                self.input.span.start = brace + 1;
                let quote = lex::Token {
                    kind: lex::Kind::Sym(if matches!(first.kind, lex::Kind::Open(Delimiter::BraceQuote1)) {
                        Symbol::Quote1
                    } else {
                        Symbol::Quote2
                    }),
                    len: 1,
                };
                return self.parse_container(&quote)
                    .or_else(|| self.parse_atom(&quote))
                    .unwrap_or_else(|| self.push(EventKind::Str));
            }
            self.parse_verbatim(&first)
                .or_else(|| self.parse_attributes(&first))
                .or_else(|| self.parse_autolink(&first))
                .or_else(|| self.parse_symbol(&first))
                .or_else(|| self.parse_footnote_reference(&first))
                .or_else(|| self.parse_container(&first))
                .or_else(|| self.parse_atom(&first))
                .unwrap_or_else(|| self.push(EventKind::Str))
        } else if self.input.last() {
            Done
        } else {
            Next
        }
    }

    fn parse_verbatim(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        if let Some(VerbatimState {
            event_opener,
            len_opener,
            non_whitespace_encountered,
            non_whitespace_last,
        }) = &mut self.verbatim
        {
            let event_opener = *event_opener;
            let len_opener = *len_opener;
            if usize::from(len_opener) == first.len
                && matches!(first.kind, lex::Kind::Seq(Sequence::Backtick))
            {
                let raw_format = self.input.ahead_raw_format();
                if let Some(span_format) = raw_format.clone() {
                    self.events[event_opener].kind = EventKind::Enter(RawFormat {
                        format: &self.input.src[span_format.clone()],
                    });
                    self.input.span.end = span_format.end + 1;
                }
                let EventKind::Enter(ty_opener) = self.events[event_opener].kind else {
                    panic!()
                };
                debug_assert!(matches!(
                    ty_opener,
                    Verbatim | RawFormat { .. } | InlineMath | DisplayMath
                ));
                if let Some((lex::Kind::Seq(Sequence::Backtick), event_skip)) = non_whitespace_last
                {
                    self.events.drain(*event_skip..);
                }
                self.push(EventKind::Exit(ty_opener));
                self.input.lexer.verbatim = false;
                // carve-rs: a token peeked inside the span is read again outside it, so a backslash
                // behind the closer escapes (a hard break after code).
                self.input.lexer.unpeek();
                self.verbatim = None;
                if raw_format.is_none()
                    && self
                        .input
                        .peek()
                        .is_some_and(|t| matches!(t.kind, lex::Kind::Open(Delimiter::Brace)))
                {
                    return self
                        .ahead_attributes(
                            AttributesElementType::Container {
                                e_placeholder: event_opener - 1,
                            },
                            false,
                        )
                        .or(Some(Continue));
                }
            } else {
                // continue verbatim
                let is_whitespace = self.input.src.as_bytes()[self.input.span.clone()]
                    .iter()
                    .all(u8::is_ascii_whitespace);
                if is_whitespace {
                    if !*non_whitespace_encountered
                        && self.input.peek().is_some_and(|t| {
                            matches!(
                                t.kind,
                                lex::Kind::Seq(Sequence::Backtick) if t.len != usize::from(len_opener),
                            )
                        })
                    {
                        return Some(Continue); // skip whitespace
                    }
                } else {
                    *non_whitespace_encountered = true;
                    *non_whitespace_last = Some((first.kind, self.events.len() + 1));
                }
                self.push(EventKind::Str);
            }
            Some(Continue)
        } else if matches!(first.kind, lex::Kind::Seq(Sequence::Backtick)) {
            let len_opener = u8::try_from(first.len).ok()?;
            let ty = if let Some(sp) = self
                .events
                .back()
                .and_then(|e| matches!(&e.kind, EventKind::Str).then(|| e.span.clone()))
                .filter(|sp| {
                    sp.end == self.input.span.start
                        && self.input.src.as_bytes()[sp.start + sp.len() - 1] == b'$'
                        && !escaped_at(self.input.src.as_bytes(), sp.end - 1)
                }) {
                let (ty, num_dollar) = if sp.len() > 1
                    && self.input.src.as_bytes()[sp.start + sp.len() - 2] == b'$'
                    && !escaped_at(self.input.src.as_bytes(), sp.end - 2)
                {
                    (DisplayMath, 2)
                } else {
                    (InlineMath, 1)
                };
                let border = sp.end - num_dollar;
                self.events.back_mut().unwrap().span = sp.start..border;
                self.input.span = border..self.input.span.end;
                ty
            } else {
                Verbatim
            };
            self.push_sp(
                EventKind::Placeholder,
                self.input.span.start..self.input.span.start,
            );
            self.input.lexer.verbatim = true;
            self.verbatim = Some(VerbatimState {
                event_opener: self.events.len(),
                len_opener,
                non_whitespace_encountered: false,
                non_whitespace_last: None,
            });
            self.attributes = None;
            Some(self.push(EventKind::Enter(ty)))
        } else {
            None
        }
    }

    fn parse_attributes(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        if first.kind == lex::Kind::Open(Delimiter::Brace) {
            if let Some(state) = self.attributes.take() {
                self.resume_attributes(state, true, false)
            } else {
                self.ahead_attributes(AttributesElementType::Word, true)
            }
        } else {
            debug_assert!(self.attributes.is_none());
            None
        }
    }

    fn ahead_attributes(
        &mut self,
        elem_ty: AttributesElementType,
        opener_eaten: bool,
    ) -> Option<ControlFlow> {
        let state = AttributesState {
            elem_ty,
            end_attr: self.input.span.end - usize::from(opener_eaten),
            valid_lines: 0,
            validator: attr::Validator::new(),
        };
        self.resume_attributes(state, opener_eaten, true)
    }

    fn resume_attributes(
        &mut self,
        mut state: AttributesState,
        opener_eaten: bool,
        first: bool,
    ) -> Option<ControlFlow> {
        let start_attr = self.input.span.end - usize::from(opener_eaten);
        debug_assert!(self.input.src[start_attr..].starts_with('{'));

        let (mut line_next, mut line_start, mut line_end) = if first {
            (0, start_attr, self.input.span_line.end)
        } else {
            let last = self.input.ahead.len() - 1;
            (
                self.input.ahead.len(),
                self.input.ahead[last].start,
                self.input.ahead[last].end,
            )
        };
        {
            let mut res = state.validator.parse(&self.input.src[line_start..line_end]);
            loop {
                if let Some(len) = res.take() {
                    if len == 0 {
                        break;
                    }
                    state.valid_lines = line_next;
                    state.end_attr = line_start + len;
                    if self.input.src[state.end_attr..].starts_with('{') {
                        line_start = state.end_attr;
                        state.validator.restart();
                        res = state
                            .validator
                            .parse(&self.input.src[state.end_attr..line_end]);
                    } else {
                        break;
                    }
                } else if let Some(l) = self.input.ahead.get(line_next) {
                    line_next += 1;
                    line_start = l.start;
                    line_end = l.end;
                    res = state.validator.parse(&self.input.src[l.clone()]);
                } else if self.input.complete {
                    // no need to ask for more input
                    break;
                } else {
                    self.attributes = Some(state);
                    if opener_eaten {
                        self.input.span = start_attr..start_attr;
                        self.input.lexer = lex::Lexer::new(
                            &self.input.src.as_bytes()[start_attr..self.input.span_line.end],
                        );
                    }
                    return Some(More);
                }
            }
        }

        if start_attr == state.end_attr {
            self.rejected_attribute_until = self.input.src[start_attr..line_end]
                .find('}')
                .map_or(line_end, |n| start_attr + n + 1);
            if self.input.src[start_attr..].starts_with("{%") {
                self.rejected_comment_until = self.rejected_attribute_until;
            }
            return None;
        }
        // carve-rs: attributes over several lines at the start of a paragraph are a block attribute the
        // block parser refused, and djot.js reads them as text.
        if matches!(state.elem_ty, AttributesElementType::Word)
            && state.valid_lines > 0
            && self.leaf_start.is_some_and(|l| {
                l <= start_attr && self.input.src[l..start_attr].trim_ascii().is_empty()
            })
        {
            return None;
        }

        // retrieve attributes
        let attrs = {
            let first = start_attr..self.input.span_line.end;
            let mut parser = attr::Parser::new(attr::Attributes::new());
            for line in std::iter::once(first)
                .chain(self.input.ahead.iter().take(state.valid_lines).cloned())
            {
                let line = line.start..usize::min(state.end_attr, line.end);
                parser
                    .parse(&self.input.src[line])
                    .expect("should be valid");
            }
            parser.finish()
        };

        for _ in 0..line_next {
            let l = self.input.ahead.pop_front().unwrap();
            self.input.set_current_line(l);
        }
        self.input.span = start_attr..state.end_attr;
        self.input.lexer = lex::Lexer::new(&self.input.src.as_bytes()[state.end_attr..line_end]);

        if attrs
            .iter()
            .all(|(kind, _)| matches!(kind, attr::AttributeKind::Comment))
        {
            if let AttributesElementType::Container { e_placeholder } = state.elem_ty {
                // carve-rs: a valid empty block (`{}`, a comment) still makes the span (djot.js).
                self.close_span(e_placeholder);
                let last = self.events.len() - 1;
                self.events[last].span.end = self.input.span.end;
            }
        } else {
            let attr_index = self.store_attributes.len() as AttributesIndex;
            self.store_attributes.push(attrs);
            let attr_event = Event {
                kind: EventKind::Attributes {
                    container: matches!(state.elem_ty, AttributesElementType::Container { .. } | AttributesElementType::Ahead { .. }),
                    attrs: attr_index,
                },
                span: self.input.span.clone(),
            };
            match state.elem_ty {
                AttributesElementType::Container { e_placeholder } => {
                    self.events[e_placeholder] = attr_event;
                    let e_placeholder = self.close_span(e_placeholder);
                    debug_assert!(matches!(
                        self.events[e_placeholder].kind,
                        EventKind::Attributes { .. }
                    ));
                    let last = self.events.len() - 1;
                    self.events[last].span.end = self.input.span.end;
                }
                AttributesElementType::Ahead { enter_index } => {
                    self.events.insert(enter_index, attr_event);
                    let last = self.events.len() - 1;
                    self.events[last].span.end = self.input.span.end;
                }
                AttributesElementType::Word => {
                    self.events.push_back(attr_event);
                    // push for now, pop later if attrs attached to word
                    self.push(EventKind::Empty);
                }
            }
        }

        Some(Continue)
    }

    fn parse_autolink(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        if first.kind == lex::Kind::Sym(Symbol::Lt) {
            let mut end = false;
            let mut is_url = false;
            let len = self
                .input
                .lexer
                .ahead()
                .iter()
                .take_while(|c| {
                    if **c == b'<' {
                        return false;
                    }
                    if **c == b'>' {
                        end = true;
                    }
                    if matches!(*c, b':' | b'@') {
                        is_url = true;
                    }
                    !end && !c.is_ascii_whitespace()
                })
                .count();
            if end && is_url {
                self.input.lexer.skip_ahead(len + 1);
                let span_url = self.input.span.end..(self.input.span.end + len);
                let url = &self.input.src[span_url.clone()];
                let enter_index = self.events.len();
                self.push(EventKind::Enter(Autolink(url)));
                self.input.span = span_url;
                self.push(EventKind::Str);
                self.input.span = self.input.span.end..(self.input.span.end + 1);
                self.push(EventKind::Exit(Autolink(url)));
                if self.input.peek().is_some_and(|t| matches!(t.kind, lex::Kind::Open(Delimiter::Brace))) {
                    return self
                        .ahead_attributes(AttributesElementType::Ahead { enter_index }, false)
                        .or(Some(Continue));
                }
                return Some(Continue);
            }
        }
        None
    }

    fn parse_symbol(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        if first.kind == lex::Kind::Sym(Symbol::Colon) {
            let mut end = false;
            let mut valid = true;
            let len = self
                .input
                .lexer
                .ahead()
                .iter()
                .take_while(|c| {
                    if **c == b':' {
                        end = true;
                    } else if !c.is_ascii_alphanumeric() && !matches!(c, b'-' | b'+' | b'_') {
                        valid = false;
                    }
                    !end && !c.is_ascii_whitespace()
                })
                .count();
            // djot.js: `:[\w_+-]+:`, so `::` is text.
            if end && valid && len > 0 {
                self.input.lexer.skip_ahead(len + 1);
                let span_symbol = self.input.span.end..(self.input.span.end + len);
                self.input.span.end = span_symbol.end + 1;
                return Some(
                    self.push(EventKind::Atom(Atom::Symbol(&self.input.src[span_symbol]))),
                );
            }
        }
        None
    }

    fn parse_footnote_reference(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        // carve-rs: `[^` is a note reference even after `!`, which stays text, as in djot.js.
        let bang = first.kind == lex::Kind::Sym(Symbol::ExclaimBracket);
        if (bang || first.kind == lex::Kind::Open(Delimiter::Bracket))
            && matches!(
                self.input.peek(),
                Some(lex::Token {
                    kind: lex::Kind::Sym(Symbol::Caret),
                    ..
                })
            )
        {
            let mut end = false;
            let mut escaped = false;
            let mut len = 0;
            for &byte in &self.input.lexer.ahead()[1..] {
                if byte == b'\n' {
                    break;
                }
                if byte == b']' {
                    end = true;
                    break;
                }
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'[' {
                    break;
                }
                len += 1;
            }
            // djot.js: a note reference needs a label, so `[^]` keeps its caret as text.
            if end && len > 0 {
                let tok = self.input.eat();
                debug_assert_eq!(
                    tok,
                    Some(lex::Token {
                        kind: lex::Kind::Sym(Symbol::Caret),
                        len: 1,
                    })
                );
                self.input.lexer.skip_ahead(len + 1);
                let span_label = self.input.span.end..(self.input.span.end + len);
                let label = &self.input.src[span_label.clone()];
                self.input.span.end = span_label.end + 1;
                if bang {
                    let start = self.input.span.start;
                    self.push_sp(EventKind::Str, start..start + 1);
                    self.input.span.start = start + 1;
                }
                let enter_index = self.events.len();
                self.push(EventKind::Atom(FootnoteReference { label }));
                if self.input.peek().is_some_and(|t| matches!(t.kind, lex::Kind::Open(Delimiter::Brace))) {
                    return self
                        .ahead_attributes(AttributesElementType::Ahead { enter_index }, false)
                        .or(Some(Continue));
                }
                return Some(Continue);
            }
        }
        None
    }

    fn push_opener(&mut self, opener: Opener, e: usize) {
        self.opener_classes[opener.class()].push(self.openers.len());
        self.openers.push((opener, e));
    }

    fn truncate_openers(&mut self, len: usize) {
        self.openers.truncate(len);
        self.destination_parens.retain(|&(o, _, _)| o < len);
        for class in &mut self.opener_classes {
            while class.last().is_some_and(|&i| i >= len) {
                class.pop();
            }
        }
    }

    /// The innermost opener closed by `kind`: the last entry of its class, so the lookup does
    /// not walk the stack (a scan per token is quadratic in the unclosed openers of a paragraph).
    fn closable_opener(&self, kind: lex::Kind) -> Option<usize> {
        let found = closer_class(kind).and_then(|c| self.opener_classes[c].last().copied());
        found
    }

    /// carve-rs: in a destination, a `]` before `(`, `[` or `{` ends the link text again, so the
    /// link's `[` is a bracket opener once more (djot.js).
    fn reopen_link_text(&mut self, link: usize) {
        let Some(&(Opener::Link { event_span, image, inline: true }, _)) = self.openers.get(link)
        else {
            return;
        };
        if self.opener_classes[0].last().is_some_and(|&o| o > link)
            || !matches!(self.input.peek().map(|t| t.kind), Some(lex::Kind::Open(_)))
        {
            return;
        }
        self.truncate_openers(link);
        let ty = if image { SpanType::Image } else { SpanType::General };
        self.push_opener(Opener::Span(ty), event_span - 1);
    }

    fn parse_container(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        // carve-rs: parentheses inside a link destination nest, as in djot.js.
        if let Some(&link) = self.opener_classes[1].last() {
            let (depth, quote) = match self.destination_parens.last_mut() {
                Some((o, depth, quote)) if *o == link => (depth, quote),
                _ => {
                    self.destination_parens.push((link, 0, None));
                    let (_, depth, quote) = self.destination_parens.last_mut()?;
                    (depth, quote)
                }
            };
            let mark = match first.kind {
                lex::Kind::Sym(Symbol::Quote1) => Some(b'\''),
                lex::Kind::Sym(Symbol::Quote2) => Some(b'"'),
                _ => None,
            };
            if let Some(mark) = mark {
                if *quote == Some(mark) {
                    *quote = None;
                } else if quote.is_none()
                    && self
                        .input
                        .src
                        .as_bytes()
                        .get(self.input.span.start.saturating_sub(1))
                        .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'(')
                    && self.input.closing_quote_ahead(mark)
                {
                    *quote = Some(mark);
                }
            }
            match first.kind {
                lex::Kind::Open(Delimiter::Paren) if quote.is_none() => *depth += 1,
                lex::Kind::Close(Delimiter::Paren) if *depth > 0 && quote.is_none() => {
                    *depth -= 1;
                    return None;
                }
                lex::Kind::Close(Delimiter::Paren) if quote.is_some() => return None,
                _ => {}
            }
            if matches!(first.kind, lex::Kind::Close(Delimiter::Bracket)) {
                self.reopen_link_text(link);
            }
        }
        self.closable_opener(first.kind)
            .and_then(|o| {
                let (opener, e) = self.openers[o];
                let (e_attr, e_opener) = if let Opener::Link { event_span, .. } = opener {
                    (event_span - 1, e)
                } else {
                    (e, e + 1)
                };

                if e_opener == self.events.len() - 1
                    && !matches!(opener, Opener::Link { .. } | Opener::Span { .. })
                {
                    let between = &self.input.src
                        [self.events[e_opener].span.end..self.input.span.start];
                    if only_comments(between) {
                        self.truncate_openers(o);
                        if let DelimEventKind::Quote(ty) = DelimEventKind::from(opener) {
                            self.events[e_opener].kind = EventKind::Atom(Quote {
                                ty,
                                left: true,
                                paired: true,
                            });
                            return Some(self.push(EventKind::Atom(Quote {
                                ty,
                                left: false,
                                paired: true,
                            })));
                        }
                        self.events.truncate(e_attr);
                        // Keep a zero-width event so the hub does not mistake the
                        // following space for a space after a leading comment.
                        return Some(self.push(EventKind::Atom(Escape)));
                    }
                    // empty container
                    return None;
                }
                let whitespace_before = self
                    .input
                    .src
                    .as_bytes()
                    .get(self.input.span.start.saturating_sub(1))
                    .is_some_and(u8::is_ascii_whitespace);
                if opener.bidirectional() && whitespace_before {
                    return None;
                }
                // carve-rs: a `]` with no `(`, `[` or `{` behind it closes no bracket; it stays text and the
                // `[` stays open (djot.js). A `{` lexed with the next character (`{=`, `{_`) counts too.
                if matches!(opener, Opener::Span(..))
                    && !matches!(
                        self.input.peek().map(|t| t.kind),
                        Some(lex::Kind::Open(
                            Delimiter::Paren
                                | Delimiter::Bracket
                                | Delimiter::Brace
                                | Delimiter::BraceAsterisk
                                | Delimiter::BraceCaret
                                | Delimiter::BraceEqual
                                | Delimiter::BraceHyphen
                                | Delimiter::BracePlus
                                | Delimiter::BraceTilde
                                | Delimiter::BraceUnderscore
                                | Delimiter::BraceQuote1
                                | Delimiter::BraceQuote2
                        ))
                    )
                {
                    return None;
                }
                // carve-rs: in a link destination a delimiter does not close an opener from before the
                // link; it stays text (djot.js 713a417).
                if self.opener_classes[1].last().is_some_and(|&link| o < link) {
                    return Some(self.push(EventKind::Str));
                }

                self.truncate_openers(o);
                let mut e_attr = e_attr;
                let closed = match DelimEventKind::from(opener) {
                    DelimEventKind::Container(cont) => {
                        self.events[e_opener].kind = EventKind::Enter(cont);
                        Some(self.push(EventKind::Exit(cont)))
                    }
                    DelimEventKind::Quote(ty) => {
                        self.events[e_opener].kind = EventKind::Atom(Quote {
                            ty,
                            left: true,
                            paired: true,
                        });
                        Some(self.push(EventKind::Atom(Quote {
                            ty,
                            left: false,
                            paired: true,
                        })))
                    }
                    DelimEventKind::Span(ty) => {
                        let refused_link_tail = matches!(
                            self.input.peek().map(|t| t.kind),
                            Some(lex::Kind::Open(Delimiter::Paren))
                        ) && destination_has_bracket(&self.input.src[self.input.span.end..]);
                        if let Some(lex::Kind::Open(d @ (Delimiter::Bracket | Delimiter::Paren))) =
                            self.input.peek().map(|t| t.kind)
                        {
                            // Djot refuses an outer destination containing an unescaped `[`. It
                            // must be refused before the inner link's opener is consumed (#5116).
                            if !refused_link_tail {
                                self.push(EventKind::Str); // ]
                                self.push_opener(
                                    Opener::Link {
                                        event_span: e_opener,
                                        image: matches!(ty, SpanType::Image),
                                        inline: matches!(d, Delimiter::Paren),
                                    },
                                    self.events.len(),
                                );
                                self.input.reset_span();
                                self.input.eat(); // [ or (
                                return Some(self.push(EventKind::Str));
                            }
                        }
                        let closed = self.push(EventKind::Str); // ]
                        // carve-rs: a `{` that opens a delimiter (`{=`, `{_`) starts no attribute block, so
                        // `]` closes the span at once (djot.js); a plain `{` makes the span only when its
                        // block is valid (jgm/djot.js 00eb258, as carve-js).
                        if !refused_link_tail && !matches!(
                            self.input.peek().map(|t| t.kind),
                            Some(lex::Kind::Open(Delimiter::Brace))
                        ) {
                            e_attr = self.close_span(e_attr);
                        }
                        Some(closed)
                    }
                    DelimEventKind::Link {
                        event_span,
                        inline,
                        image,
                    } => {
                        let span_spec = self.events[e_opener].span.end..self.input.span.start;
                        let multiline_spec =
                            self.events[e_opener].span.start < self.input.span_line.start;

                        let spec: CowStr = if span_spec.is_empty() && !inline {
                            let events_text = self
                                .events
                                .iter()
                                .skip(event_span + 1)
                                .take(e_opener - event_span - 2);

                            let mut spec = String::new();
                            let mut span = 0..0;
                            for ev in events_text.filter(|ev| {
                                matches!(ev.kind, EventKind::Str | EventKind::Atom(..))
                                    && !matches!(
                                        ev.kind,
                                        EventKind::Atom(Escape | Nbsp | Quote { paired: true, .. })
                                    )
                            }) {
                                if matches!(ev.kind, EventKind::Atom(Softbreak | Hardbreak)) {
                                    spec.push_str(&self.input.src[span.clone()]);
                                    spec.push(' ');
                                    span = ev.span.end..ev.span.end;
                                } else if span.end == ev.span.start {
                                    span.end = ev.span.end;
                                } else {
                                    spec.push_str(&self.input.src[span.clone()]);
                                    span = ev.span.clone();
                                }
                            }
                            spec.push_str(&self.input.src[span]);
                            spec.into()
                        } else if multiline_spec {
                            let mut spec = String::new();
                            let mut first_part = true;
                            let mut span =
                                self.events[e_opener].span.end..self.events[e_opener].span.end;

                            let mut append = |span: std::ops::Range<usize>| {
                                self.input.src[span].split('\n').for_each(|s| {
                                    let s = s.strip_suffix('\r').unwrap_or(s);
                                    if !s.is_empty() {
                                        if !inline && !first_part {
                                            spec.push(' ');
                                        }
                                        spec.push_str(s);
                                        first_part = false;
                                    }
                                });
                            };

                            for ev in self.events.iter().skip(e_opener + 1) {
                                if span.end == ev.span.start {
                                    span.end = ev.span.end;
                                } else {
                                    append(span);
                                    span = ev.span.clone();
                                }
                            }
                            append(span);

                            spec.into()
                        } else {
                            self.input.src[span_spec.clone()].into()
                        };
                        // carve-rs: a backslash escape in a destination or an explicit reference label
                        // stands for its character, as in djot.js.
                        let spec = if spec.contains('\\') && inline {
                            unescape_destination(&spec).into()
                        } else if spec.contains('\\') && !span_spec.is_empty() {
                            unescape_label(&spec).into()
                        } else {
                            spec
                        };

                        let idx = self.store_cowstrs.len() as CowStrIndex;
                        self.store_cowstrs.push(spec);
                        let container = match (image, inline) {
                            (false, false) => ReferenceLink(idx),
                            (false, true) => InlineLink(idx),
                            (true, false) => ReferenceImage(idx),
                            (true, true) => InlineImage(idx),
                        };
                        self.events[event_span].kind = EventKind::Enter(container);
                        self.events[e_opener - 1] = Event {
                            kind: EventKind::Exit(container),
                            span: (self.events[e_opener - 1].span.start)..(span_spec.end + 1),
                        };
                        self.events.drain(e_opener..);
                        Some(Continue)
                    }
                };

                if self
                    .input
                    .peek()
                    .is_some_and(|t| matches!(t.kind, lex::Kind::Open(Delimiter::Brace)))
                {
                    let elem_ty = if matches!(opener, Opener::DoubleQuoted(..) | Opener::SingleQuoted(..)) {
                        // quote delimiters will turn into atoms instead of containers, so cannot
                        // place attributes on the container start
                        AttributesElementType::Word
                    } else {
                        AttributesElementType::Container {
                            e_placeholder: e_attr,
                        }
                    };
                    self.ahead_attributes(elem_ty, false).or(Some(Continue))
                } else {
                    closed
                }
            })
            .or_else(|| {
                let opener = Opener::from_token(first.kind)?;
                let whitespace_after = self
                    .input
                    .lexer
                    .ahead()
                    .iter()
                    .next()
                    .is_none_or(u8::is_ascii_whitespace);
                if opener.bidirectional() && whitespace_after {
                    return None;
                }
                // carve-rs: a `'` opens only after whitespace or one of `"'-([` (djot.js).
                if matches!(first.kind, lex::Kind::Sym(Symbol::Quote1))
                    && 0 < self.input.span.start
                    && !matches!(
                        self.input.src.as_bytes()[self.input.span.start - 1],
                        b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'\'' | b'-' | b'(' | b'['
                    )
                {
                    return None;
                }
                self.push_opener(opener, self.events.len());
                // push dummy event in case attributes are encountered after closing delimiter
                self.push_sp(
                    EventKind::Placeholder,
                    self.input.span.start..self.input.span.start,
                );
                // use non-opener for now, replace if closed later
                Some(self.push(match opener {
                    // carve-rs: an explicit `{'` that pairs with nothing is a left quote (djot.js).
                    Opener::SingleQuoted(..) => EventKind::Atom(Quote {
                        ty: QuoteType::Single,
                        left: matches!(first.kind, lex::Kind::Open(Delimiter::BraceQuote1)),
                        paired: false,
                    }),
                    Opener::DoubleQuoted(..) => EventKind::Atom(Quote {
                        ty: QuoteType::Double,
                        left: true,
                        paired: false,
                    }),
                    _ => EventKind::Str,
                }))
            })
    }

    /// Turns a span opener still held as text, with the `]` as the last event, into a span; returns the
    /// placeholder index, moved when a leading `!` of `![` is split off as text.
    fn close_span(&mut self, mut e_placeholder: usize) -> usize {
        if !matches!(self.events[e_placeholder + 1].kind, EventKind::Str) {
            return e_placeholder;
        }
        let mut last = self.events.len() - 1;
        let range = self.events[e_placeholder + 1].span.clone();
        if &self.input.src[range] == "![" {
            // Lexed as image link, but actually just a span preceeded by an exclamation mark
            let start = self.events[e_placeholder + 1].span.start;
            self.events.insert(
                e_placeholder,
                Event {
                    kind: EventKind::Str,
                    span: start..start + 1,
                },
            );
            e_placeholder += 1;
            last += 1;
            self.events[e_placeholder + 1].span.start += 1;
        }
        self.events[e_placeholder + 1].kind = EventKind::Enter(Span);
        self.events[last].kind = EventKind::Exit(Span);
        e_placeholder
    }

    fn parse_atom(&mut self, first: &lex::Token) -> Option<ControlFlow> {
        let atom = match first.kind {
            lex::Kind::Newline => Softbreak,
            lex::Kind::Hardbreak => Hardbreak,
            lex::Kind::Escape => Escape,
            lex::Kind::Nbsp => Nbsp,
            lex::Kind::Seq(Sequence::Period) => {
                while self.input.span.len() >= 3 {
                    let end = self.input.span.start + 3;
                    self.push_sp(EventKind::Atom(Ellipsis), self.input.span.start..end);
                    self.input.span.start = end;
                }
                return None;
            }
            lex::Kind::Seq(Sequence::Hyphen) if first.len >= 2 => {
                let (m, n) = if first.len % 3 == 0 {
                    (first.len / 3, 0)
                } else if first.len % 2 == 0 {
                    (0, first.len / 2)
                } else {
                    let n = (1..).find(|n| (first.len - 2 * n) % 3 == 0).unwrap();
                    ((first.len - 2 * n) / 3, n)
                };
                std::iter::repeat_n(EmDash, m)
                    .chain(std::iter::repeat_n(EnDash, n))
                    .for_each(|atom| {
                        let end =
                            self.input.span.start + if matches!(atom, EnDash) { 2 } else { 3 };
                        self.push_sp(EventKind::Atom(atom), self.input.span.start..end);
                        self.input.span.start = end;
                    });
                return Some(Continue);
            }
            lex::Kind::Open(Delimiter::BraceQuote1) => Quote {
                ty: QuoteType::Single,
                left: true,
                paired: false,
            },
            lex::Kind::Sym(Symbol::Quote1) | lex::Kind::Close(Delimiter::BraceQuote1) => Quote {
                ty: QuoteType::Single,
                left: false,
                paired: false,
            },
            lex::Kind::Open(Delimiter::BraceQuote2) => Quote {
                ty: QuoteType::Double,
                left: true,
                paired: false,
            },
            // carve-rs: a double quote that pairs with nothing is a left quote, as in djot.js.
            lex::Kind::Sym(Symbol::Quote2) => Quote {
                ty: QuoteType::Double,
                left: true,
                paired: false,
            },
            lex::Kind::Close(Delimiter::BraceQuote2) => Quote {
                ty: QuoteType::Double,
                left: false,
                paired: false,
            },
            _ => return None,
        };

        Some(self.push(EventKind::Atom(atom)))
    }

    fn merge_str_events(&mut self, span_str: std::ops::Range<usize>) -> Event<'s> {
        let mut span = span_str;
        let should_merge = |e: &Event, span: std::ops::Range<usize>| {
            matches!(e.kind, EventKind::Str | EventKind::Placeholder) && span.end == e.span.start
        };
        while self
            .events
            .front()
            .is_some_and(|e| should_merge(e, span.clone()))
        {
            let ev = self.events.pop_front().unwrap();
            span.end = ev.span.end;
        }

        if matches!(
            self.events.front().map(|ev| &ev.kind),
            Some(EventKind::Attributes {
                container: false,
                ..
            })
        ) {
            self.apply_word_attributes(span)
        } else {
            Event {
                kind: EventKind::Str,
                span,
            }
        }
    }

    fn apply_word_attributes(&mut self, span_str: std::ops::Range<usize>) -> Event<'s> {
        if let Some(i) = self.input.src[span_str.clone()]
            .bytes()
            .rposition(|c| c.is_ascii_whitespace())
        {
            let word_start = span_str.start + i + 1;
            let before = span_str.start..word_start;
            let word = word_start..span_str.end;
            self.events.push_front(Event {
                kind: EventKind::Str,
                span: word,
            });
            Event {
                kind: EventKind::Str,
                span: before,
            }
        } else {
            let attr = self.events.pop_front().unwrap();
            if !span_str.is_empty() {
                let empty = self.events.pop_front();
                debug_assert_eq!(empty.unwrap().kind, EventKind::Empty);
                self.events.push_front(Event {
                    kind: EventKind::Exit(Span),
                    span: attr.span.clone(),
                });
                self.events.push_front(Event {
                    kind: EventKind::Str,
                    span: span_str.clone(),
                });
                self.events.push_front(Event {
                    kind: EventKind::Enter(Span),
                    span: span_str.start..span_str.start,
                });
            }
            attr
        }
    }
}

/// A bracket outside balanced quoted text makes the outer link invalid in djot.js.
fn destination_has_bracket(source: &str) -> bool {
    let mut depth = 0usize;
    let mut escaped = false;
    let mut quote = None;
    let mut bracket_in_quote = false;
    let mut previous = None;
    let bytes = source.as_bytes();
    for (at, &byte) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            previous = None;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'"' | b'\'' | b'`' if depth > 0 && quote.is_none_or(|q| q == byte) => {
                if quote == Some(byte) {
                    quote = None;
                    bracket_in_quote = false;
                } else {
                    quote = Some(byte);
                }
            }
            b'(' if quote.is_none() => depth += 1,
            b'(' if quote != Some(b'`') && previous == Some(b']') => return true,
            b')' if quote.is_none() => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return false;
                }
            }
            // A `]` before `(`, `[` or `{` ends the link text again (see `reopen_link_text`).
            b']' if depth > 0
                && quote.is_none()
                && matches!(bytes.get(at + 1), Some(b'(' | b'[' | b'{')) =>
            {
                return false;
            }
            b'[' if depth > 0 && quote.is_none() => return true,
            b'[' if depth > 0 => bracket_in_quote = true,
            _ => {}
        }
        previous = Some(byte);
    }
    bracket_in_quote
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Directionality {
    Uni,
    Bi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpanType {
    Image,
    General,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Opener {
    Span(SpanType),
    Strong(Directionality),
    Emphasis(Directionality),
    Superscript(Directionality),
    Subscript(Directionality),
    Mark,
    Delete,
    Insert,
    SingleQuoted(Directionality),
    DoubleQuoted(Directionality),
    Link {
        event_span: usize,
        image: bool,
        inline: bool,
    },
}

impl Opener {
    fn from_token(kind: lex::Kind) -> Option<Self> {
        use Directionality::{Bi, Uni};
        use Opener::*;
        use SpanType::{General, Image};

        match kind {
            lex::Kind::Sym(Symbol::Asterisk) => Some(Strong(Bi)),
            lex::Kind::Sym(Symbol::Underscore) => Some(Emphasis(Bi)),
            lex::Kind::Sym(Symbol::Caret) => Some(Superscript(Bi)),
            lex::Kind::Sym(Symbol::Tilde) => Some(Subscript(Bi)),
            lex::Kind::Sym(Symbol::Quote1) => Some(SingleQuoted(Bi)),
            lex::Kind::Sym(Symbol::Quote2) => Some(DoubleQuoted(Bi)),
            lex::Kind::Sym(Symbol::ExclaimBracket) => Some(Span(Image)),
            lex::Kind::Open(Delimiter::Bracket) => Some(Span(General)),
            lex::Kind::Open(Delimiter::BraceAsterisk) => Some(Strong(Uni)),
            lex::Kind::Open(Delimiter::BraceUnderscore) => Some(Emphasis(Uni)),
            lex::Kind::Open(Delimiter::BraceCaret) => Some(Superscript(Uni)),
            lex::Kind::Open(Delimiter::BraceTilde) => Some(Subscript(Uni)),
            lex::Kind::Open(Delimiter::BraceEqual) => Some(Mark),
            lex::Kind::Open(Delimiter::BraceHyphen) => Some(Delete),
            lex::Kind::Open(Delimiter::BracePlus) => Some(Insert),
            lex::Kind::Open(Delimiter::BraceQuote1) => Some(SingleQuoted(Uni)),
            lex::Kind::Open(Delimiter::BraceQuote2) => Some(DoubleQuoted(Uni)),
            _ => None,
        }
    }

    fn closed_by(&self, kind: lex::Kind) -> bool {
        use Directionality::{Bi, Uni};
        use Opener::*;

        match self {
            Span(..) => matches!(kind, lex::Kind::Close(Delimiter::Bracket)),
            Strong(Bi) => matches!(kind, lex::Kind::Sym(Symbol::Asterisk)),
            Strong(Uni) => matches!(kind, lex::Kind::Close(Delimiter::BraceAsterisk)),
            Emphasis(Bi) => matches!(kind, lex::Kind::Sym(Symbol::Underscore)),
            Emphasis(Uni) => matches!(kind, lex::Kind::Close(Delimiter::BraceUnderscore)),
            Superscript(Bi) => matches!(kind, lex::Kind::Sym(Symbol::Caret)),
            Superscript(Uni) => matches!(kind, lex::Kind::Close(Delimiter::BraceCaret)),
            Subscript(Bi) => matches!(kind, lex::Kind::Sym(Symbol::Tilde)),
            Subscript(Uni) => matches!(kind, lex::Kind::Close(Delimiter::BraceTilde)),
            Mark => matches!(kind, lex::Kind::Close(Delimiter::BraceEqual)),
            Delete => matches!(kind, lex::Kind::Close(Delimiter::BraceHyphen)),
            Insert => matches!(kind, lex::Kind::Close(Delimiter::BracePlus)),
            // carve-rs: an explicit `{'` or `{"` closes only at its explicit closer (djot.js).
            SingleQuoted(Bi) => matches!(kind, lex::Kind::Sym(Symbol::Quote1)),
            SingleQuoted(Uni) => matches!(kind, lex::Kind::Close(Delimiter::BraceQuote1)),
            DoubleQuoted(Bi) => matches!(kind, lex::Kind::Sym(Symbol::Quote2)),
            DoubleQuoted(Uni) => matches!(kind, lex::Kind::Close(Delimiter::BraceQuote2)),
            Link { inline: false, .. } => matches!(kind, lex::Kind::Close(Delimiter::Bracket)),
            Link { inline: true, .. } => matches!(kind, lex::Kind::Close(Delimiter::Paren)),
        }
    }

    /// Openers in one class are closed by the same tokens (see `closed_by`).
    fn class(&self) -> usize {
        use Directionality::{Bi, Uni};
        use Opener::*;

        match self {
            Span(..) | Link { inline: false, .. } => 0,
            Link { inline: true, .. } => 1,
            Strong(Bi) => 2,
            Strong(Uni) => 3,
            Emphasis(Bi) => 4,
            Emphasis(Uni) => 5,
            Superscript(Bi) => 6,
            Superscript(Uni) => 7,
            Subscript(Bi) => 8,
            Subscript(Uni) => 9,
            Mark => 10,
            Delete => 11,
            Insert => 12,
            SingleQuoted(Bi) => 13,
            DoubleQuoted(Bi) => 14,
            SingleQuoted(Uni) => 15,
            DoubleQuoted(Uni) => 16,
        }
    }

    fn bidirectional(&self) -> bool {
        matches!(
            self,
            Opener::Strong(Directionality::Bi)
                | Opener::Emphasis(Directionality::Bi)
                | Opener::Superscript(Directionality::Bi)
                | Opener::Subscript(Directionality::Bi)
                | Opener::SingleQuoted(Directionality::Bi)
                | Opener::DoubleQuoted(Directionality::Bi)
        )
    }
}

const OPENER_CLASSES: usize = 17;

/// A comment does not provide content for a paired inline delimiter.
fn only_comments(mut source: &str) -> bool {
    let mut found = false;
    while let Some(rest) = source.trim_start().strip_prefix("{%") {
        let Some((_, tail)) = rest.split_once("%}") else {
            return false;
        };
        found = true;
        source = tail;
    }
    found && source.trim().is_empty()
}

/// The class of the openers a token closes, the inverse of `Opener::class`.
fn closer_class(kind: lex::Kind) -> Option<usize> {
    match kind {
        lex::Kind::Close(Delimiter::Bracket) => Some(0),
        lex::Kind::Close(Delimiter::Paren) => Some(1),
        lex::Kind::Sym(Symbol::Asterisk) => Some(2),
        lex::Kind::Close(Delimiter::BraceAsterisk) => Some(3),
        lex::Kind::Sym(Symbol::Underscore) => Some(4),
        lex::Kind::Close(Delimiter::BraceUnderscore) => Some(5),
        lex::Kind::Sym(Symbol::Caret) => Some(6),
        lex::Kind::Close(Delimiter::BraceCaret) => Some(7),
        lex::Kind::Sym(Symbol::Tilde) => Some(8),
        lex::Kind::Close(Delimiter::BraceTilde) => Some(9),
        lex::Kind::Close(Delimiter::BraceEqual) => Some(10),
        lex::Kind::Close(Delimiter::BraceHyphen) => Some(11),
        lex::Kind::Close(Delimiter::BracePlus) => Some(12),
        lex::Kind::Sym(Symbol::Quote1) => Some(13),
        lex::Kind::Sym(Symbol::Quote2) => Some(14),
        lex::Kind::Close(Delimiter::BraceQuote1) => Some(15),
        lex::Kind::Close(Delimiter::BraceQuote2) => Some(16),
        _ => None,
    }
}

enum DelimEventKind<'s> {
    Container(Container<'s>),
    Span(SpanType),
    Quote(QuoteType),
    Link {
        event_span: usize,
        image: bool,
        inline: bool,
    },
}

impl From<Opener> for DelimEventKind<'_> {
    fn from(d: Opener) -> Self {
        match d {
            Opener::Span(ty) => Self::Span(ty),
            Opener::Strong(..) => Self::Container(Strong),
            Opener::Emphasis(..) => Self::Container(Emphasis),
            Opener::Superscript(..) => Self::Container(Superscript),
            Opener::Subscript(..) => Self::Container(Subscript),
            Opener::Mark => Self::Container(Mark),
            Opener::Delete => Self::Container(Delete),
            Opener::Insert => Self::Container(Insert),
            Opener::SingleQuoted(..) => Self::Quote(QuoteType::Single),
            Opener::DoubleQuoted(..) => Self::Quote(QuoteType::Double),
            Opener::Link {
                event_span,
                image,
                inline,
            } => Self::Link {
                event_span,
                image,
                inline,
            },
        }
    }
}

impl<'s> Iterator for Parser<'s> {
    type Item = Event<'s>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.events.is_empty()
            || !self.openers.is_empty()
            || self.verbatim.is_some()
            || self.attributes.is_some()
            || self // for merge or attributes
                .events
                .back()
                .is_some_and(|ev| matches!(ev.kind, EventKind::Str))
        {
            match self.parse_event() {
                Continue => {}
                Done => break,
                Next => {
                    if let Some(l) = self.input.ahead.pop_front() {
                        self.input.set_current_line(l);
                    } else {
                        return None;
                    }
                }
                More => return None,
            }
        }

        // automatically close unclosed verbatim
        if let Some(VerbatimState { event_opener, .. }) = self.verbatim.take() {
            self.input.lexer.verbatim = false;
            // carve-rs: the line end a block-final backslash keeps is no verbatim content.
            while self.events.len() > event_opener + 1
                && self.events.back().is_some_and(|e| {
                    matches!(e.kind, EventKind::Str)
                        && !e.span.is_empty()
                        && self.input.src.as_bytes()[e.span.clone()]
                            .iter()
                            .all(u8::is_ascii_whitespace)
                })
            {
                self.events.pop_back();
            }
            let EventKind::Enter(ty_opener) = self.events[event_opener].kind else {
                panic!()
            };
            debug_assert!(matches!(
                ty_opener,
                Verbatim | RawFormat { .. } | InlineMath | DisplayMath
            ));
            self.push(EventKind::Exit(ty_opener));
        }

        self.events.pop_front().and_then(|e| match e.kind {
            EventKind::Str
                if e.span.is_empty()
                    && !matches!(
                        self.events.front().map(|ev| &ev.kind),
                        Some(EventKind::Attributes {
                            container: false,
                            ..
                        })
                    ) =>
            {
                self.next()
            }
            EventKind::Str => Some(self.merge_str_events(e.span)),
            EventKind::Placeholder => self.next(),
            _ => Some(e),
        })
    }
}

/// Djot escapes a destination space as well as ASCII punctuation.
fn unescape_destination(spec: &str) -> String {
    let mut out = String::with_capacity(spec.len());
    let mut chars = spec.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|n| n.is_ascii_punctuation() || *n == ' ') {
            out.extend(chars.next());
        } else {
            out.push(c);
        }
    }
    out
}

/// carve-rs: an explicit reference label also reads an escaped space as a space (djot.js).
fn unescape_label(spec: &str) -> String {
    let mut out = String::with_capacity(spec.len());
    let mut chars = spec.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && chars.peek().is_some_and(|n| n.is_ascii_punctuation() || *n == ' ') {
            out.extend(chars.next());
        } else {
            out.push(c);
        }
    }
    out
}

/// carve-rs: whether the byte at `at` is escaped, an odd run of backslashes standing before it.
fn escaped_at(src: &[u8], at: usize) -> bool {
    src[..at].iter().rev().take_while(|&&b| b == b'\\').count() % 2 == 1
}
