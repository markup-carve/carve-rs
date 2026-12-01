//! carve#2848, carve#7055: an attribute on a word takes the 0.1.17 word,
//! which jotdown (like djot.js) splits at escapes and runs over brackets.
//! Port of carve-js `import/src/djot-word-attributes.ts`; keep the two in step.

use crate::jotdown::{Container, Event};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

type Spanned<'s> = (Event<'s>, Range<usize>);

enum Node<'s> {
    Leaf(Spanned<'s>),
    Branch {
        start: Spanned<'s>,
        children: Vec<Node<'s>>,
        end: Spanned<'s>,
    },
}

/// `link_text`: 0.1.17 keeps an unescaped `]` inside the word in link text.
/// `note_start`: the children open a note body.
#[derive(Clone, Copy)]
struct Context<'a> {
    input: &'a str,
    link_text: bool,
    note_start: bool,
    /// The children belong to a note.
    note: bool,
}

/// Rewrites every attributed word to its 0.1.17 extent.
/// Whether some `{` right after a word could change that word: the text back
/// to the ASCII white space before it holds a character that can end or split
/// the word, or a non-ASCII one. A cheap superset of [`candidates`].
pub(super) fn may_repair(input: &str) -> bool {
    let Some(first) = input.find('{') else {
        return false;
    };
    // One pass from the white space before the first `{`: whether the text since
    // the last ASCII white space holds such a character.
    let bytes = input.as_bytes();
    let start = bytes
        .get(..first)
        .and_then(|before| before.iter().rposition(u8::is_ascii_whitespace))
        .map_or(0, |at| at + 1);
    let mut word = false;
    let mut flagged = false;
    for &byte in bytes.get(start..).unwrap_or_default() {
        match byte_class(byte) {
            SPACE => {
                word = false;
                flagged = false;
            }
            BRACE if word && flagged => return true,
            class => {
                word = true;
                flagged |= class != PLAIN;
            }
        }
    }
    false
}

const PLAIN: u8 = 0;
const SPACE: u8 = 1;
const FLAG: u8 = 2;
const BRACE: u8 = 3;

/// [`may_repair`]'s class of a byte; a non-ASCII byte is flagged.
const fn byte_class(byte: u8) -> u8 {
    match byte {
        b' ' | b'\t' | b'\n' | 0x0c | b'\r' => SPACE,
        b'{' => BRACE,
        b'\\'
        | b'"'
        | b'\''
        | b'['
        | b']'
        | b'`'
        | b'>'
        | b'|'
        | b'}'
        | b'*'
        | b'_'
        | b'~'
        | b'^'
        | 0x80.. => FLAG,
        _ => PLAIN,
    }
}

pub(super) fn repair<'s>(events: Vec<Spanned<'s>>, input: &str) -> Vec<Spanned<'s>> {
    let candidates = candidates(&events);
    if candidates.is_empty() {
        return events;
    }
    // Only the top-level blocks holding a candidate become trees.
    let mut out = Vec::with_capacity(events.len());
    let mut block: Vec<Spanned<'s>> = Vec::new();
    let mut needed = false;
    let mut depth = 0usize;
    for (index, event) in events.into_iter().enumerate() {
        let opens = matches!(event.0, Event::Start(..));
        let closes = matches!(event.0, Event::End(..));
        if closes {
            depth = depth.saturating_sub(1);
        }
        if (opens && depth == 1) || !block.is_empty() {
            needed |= candidates.binary_search(&index).is_ok();
            block.push(event);
        } else {
            out.push(event);
        }
        if opens {
            depth += 1;
        }
        if closes && depth == 1 && !block.is_empty() {
            let taken = std::mem::take(&mut block);
            if std::mem::take(&mut needed) {
                repair_block(taken, input, &mut out);
            } else {
                out.extend(taken);
            }
        }
    }
    out.extend(block);
    out
}

fn repair_block<'s>(events: Vec<Spanned<'s>>, input: &str, out: &mut Vec<Spanned<'s>>) {
    let mut roots = build(events);
    let context = Context {
        input,
        link_text: false,
        note_start: false,
        note: false,
    };
    walk(&mut roots, context);
    flatten(roots, out);
}

/// The index of each attributed word the repair can change, in order: one whose text holds
/// a character that can end its word or that djot.js cuts at, or one right after text or emphasis.
fn candidates(events: &[Spanned<'_>]) -> Vec<usize> {
    let mut found = Vec::new();
    for (index, window) in events.windows(3).enumerate() {
        let [open, (Event::Str(text), _), close] = window else {
            continue;
        };
        if !is_word_span(open, close) {
            continue;
        }
        let special = text.contains([
            '"', '\'', '[', ']', '`', '>', '|', '{', '}', '*', '_', '~', '^',
        ]);
        let previous = events.get(..index).and_then(|before| {
            before
                .iter()
                .rev()
                .find(|(event, _)| !matches!(event, Event::Escape))
        });
        let after_text = match previous {
            Some((Event::Str(prev), _)) => prev.chars().last().is_some_and(|c| !js_space(c)),
            Some((Event::End(container), _)) => matches!(
                container,
                Container::Span
                    | Container::Strong
                    | Container::Emphasis
                    | Container::Superscript
                    | Container::Subscript
            ),
            _ => false,
        };
        if special || after_text || text.contains(js_space) {
            found.push(index);
        }
    }
    found
}

/// jotdown writes an attributed word as an empty-span `Span` around one `Str`.
fn is_word_span(open: &Spanned<'_>, close: &Spanned<'_>) -> bool {
    matches!(open, (Event::Start(Container::Span, _), span) if span.is_empty())
        && matches!(close.0, Event::End(Container::Span))
}

fn build(events: Vec<Spanned<'_>>) -> Vec<Node<'_>> {
    let mut stack: Vec<(Spanned<'_>, Vec<Node<'_>>)> = Vec::new();
    let mut top = Vec::new();
    for event in events {
        match event.0 {
            Event::Start(..) => stack.push((event, std::mem::take(&mut top))),
            Event::End(..) => {
                let Some((start, parent)) = stack.pop() else {
                    top.push(Node::Leaf(event));
                    continue;
                };
                let children = std::mem::replace(&mut top, parent);
                top.push(Node::Branch {
                    start,
                    children,
                    end: event,
                });
            }
            _ => top.push(Node::Leaf(event)),
        }
    }
    while let Some((start, parent)) = stack.pop() {
        let children = std::mem::replace(&mut top, parent);
        top.push(Node::Leaf(start));
        top.extend(children);
    }
    top
}

fn flatten<'s>(nodes: Vec<Node<'s>>, out: &mut Vec<Spanned<'s>>) {
    for node in nodes {
        match node {
            Node::Leaf(event) => out.push(event),
            Node::Branch {
                start,
                children,
                end,
            } => {
                out.push(start);
                flatten(children, out);
                out.push(end);
            }
        }
    }
}

fn walk(children: &mut Vec<Node<'_>>, context: Context<'_>) {
    if children
        .iter()
        .any(|child| is_word(child) && djot_word_start(word_text(child)).is_some())
    {
        split_djot_words(children);
    }
    if has_word_candidate(children) {
        repair_word_children(children, context);
    }
    let mut first = true;
    for child in children.iter_mut() {
        let Node::Branch {
            start,
            children: inner,
            ..
        } = child
        else {
            continue;
        };
        let link_text =
            context.link_text || matches!(start.0, Event::Start(Container::Link(..), _));
        let note = matches!(start.0, Event::Start(Container::Footnote { .. }, _));
        let note_start = context.note && first;
        first = false;
        walk(
            inner,
            Context {
                input: context.input,
                link_text,
                note_start,
                note,
            },
        );
    }
}

fn is_word(node: &Node<'_>) -> bool {
    matches!(node, Node::Branch { start: (Event::Start(Container::Span, _), span), children, .. }
        if span.is_empty() && children.len() == 1 && matches!(children.first(), Some(Node::Leaf((Event::Str(_), _)))))
}

fn word_text<'a>(node: &'a Node<'_>) -> &'a str {
    match node {
        Node::Branch { children, .. } => match children.first() {
            Some(Node::Leaf((Event::Str(text), _))) => text,
            _ => "",
        },
        Node::Leaf(_) => "",
    }
}

fn is_escape(node: &Node<'_>) -> bool {
    matches!(node, Node::Leaf((Event::Escape, _)))
}

fn emphasis(node: &Node<'_>) -> bool {
    matches!(
        node,
        Node::Branch {
            start: (
                Event::Start(
                    Container::Strong
                        | Container::Emphasis
                        | Container::Superscript
                        | Container::Subscript,
                    _
                ),
                _
            ),
            ..
        }
    )
}

fn has_word_candidate(children: &[Node<'_>]) -> bool {
    let mut previous: Option<&Node<'_>> = None;
    for child in children {
        if is_escape(child) {
            continue;
        }
        if is_word(child) {
            let text = word_text(child);
            let after_text = match previous {
                Some(Node::Leaf((Event::Str(prev), _))) => {
                    prev.chars().last().is_some_and(|c| !js_space(c))
                }
                Some(node) if is_word(node) => {
                    word_text(node).chars().last().is_some_and(|c| !js_space(c))
                }
                Some(node) => emphasis(node),
                None => false,
            };
            if after_text
                || text.contains([
                    '"', '\'', '[', ']', '`', '>', '|', '{', '}', '*', '_', '~', '^',
                ])
            {
                return true;
            }
        }
        previous = Some(child);
    }
    false
}

/// Where djot.js starts the attributed text inside jotdown's: after any white
/// space (jotdown cuts at ASCII white space only), or at a `{` opener that
/// closes nothing, which djot.js keeps as a text node of its own.
fn djot_word_start(text: &str) -> Option<usize> {
    let space = text
        .char_indices()
        .filter(|&(_, c)| js_space(c))
        .map(|(at, c)| at + c.len_utf8())
        .next_back();
    let opener = text.match_indices('{').map(|(at, _)| at).rfind(|&at| {
        at > 0
            && matches!(
                text.as_bytes().get(at + 1),
                Some(b'-' | b'+' | b'=' | b'~' | b'^' | b'_' | b'*')
            )
    });
    space.max(opener)
}

/// Cuts each attributed text where djot.js starts it; a word that ends in white space has no attributes.
fn split_djot_words(children: &mut Vec<Node<'_>>) {
    let mut out = Vec::with_capacity(children.len());
    for mut child in children.drain(..) {
        let cut = is_word(&child)
            .then(|| djot_word_start(word_text(&child)))
            .flatten();
        let Some(after) = cut else {
            out.push(child);
            continue;
        };
        let Node::Branch {
            start,
            children: inner,
            ..
        } = &mut child
        else {
            continue;
        };
        let Some(Node::Leaf((Event::Str(text), span))) = inner.first_mut() else {
            continue;
        };
        let prefix = text.get(..after).unwrap_or_default().to_string();
        let suffix = text.get(after..).unwrap_or_default().to_string();
        let split = span.start + after;
        out.push(Node::Leaf((Event::Str(prefix.into()), span.start..split)));
        if suffix.is_empty() {
            continue;
        }
        *text = suffix.into();
        start.1 = split..split;
        span.start = split;
        out.push(child);
    }
    *children = out;
}

/// The character at `index`, NUL past the end.
fn at_char(text: &[char], index: usize) -> char {
    text.get(index).copied().unwrap_or('\0')
}

/// JavaScript `\s`: Unicode white space plus U+FEFF, without U+0085.
fn js_space(c: char) -> bool {
    c != '\u{85}' && (c.is_whitespace() || c == '\u{FEFF}')
}

fn repair_word_children<'s>(children: &mut Vec<Node<'s>>, context: Context<'_>) {
    let mut out: Vec<Node<'s>> = Vec::with_capacity(children.len());
    for mut current in children.drain(..) {
        if is_word(&current) {
            repair_word(&mut out, &mut current, context);
        }
        out.push(current);
    }
    *children = out;
}

/// A run piece: a plain `Str` at `index` in `out`, or an emphasis read from source, which joins the word only whole.
struct RunPiece {
    index: usize,
    len: usize,
    emphasis: bool,
}

/// `current`, an attributed word, takes its 0.1.17 word: a suffix of the run before it plus its own text, cut at the word start.
fn repair_word<'s>(out: &mut Vec<Node<'s>>, current: &mut Node<'s>, context: Context<'_>) {
    let own_len = word_text(current).chars().count();
    let (mut run, chars, escapes) = word_chars(out, current, context);
    let run_length = chars.len() - own_len;
    let own = if no_word_before(&chars, &escapes) {
        chars.len()
    } else {
        word_begin(&chars, chars.len(), &escapes, context.link_text)
    };
    // No word of its own (0.1.17 leaves the attribute as text): the attributed text stays whole.
    let begin = if own < chars.len() {
        own
    } else {
        word_begin(&chars, run_length, &escapes, context.link_text)
            .min(run_length)
            .max(after_emphasis(&run))
    };
    match begin.cmp(&run_length) {
        std::cmp::Ordering::Greater => split_attributed_text(out, current, begin - run_length),
        std::cmp::Ordering::Less => {
            let taken = run_length - whole_emphasis(&run, begin);
            take_run_suffix(out, &mut run, taken, current);
        }
        std::cmp::Ordering::Equal => {}
    }
}

/// The run before `current` and the characters of run and word, with the positions 0.1.17 reads as escaped.
fn word_chars(
    out: &[Node<'_>],
    current: &Node<'_>,
    context: Context<'_>,
) -> (Vec<RunPiece>, Vec<char>, HashSet<usize>) {
    // Each piece with its characters and the indices in them read as escaped.
    let mut pieces: Vec<(RunPiece, Vec<char>, Vec<usize>)> = Vec::new();
    let mut first = out.len();
    let mut at = out.len();
    while let Some(node) = at.checked_sub(1).and_then(|index| out.get(index)) {
        at -= 1;
        if is_escape(node) {
            continue;
        }
        let (text, escaped, emphasis) = if let Some(source) = emphasis_source(node, context.input) {
            let (text, escaped) = unescape(&source);
            (text, escaped, true)
        } else if let Node::Leaf((Event::Str(text), span)) = node {
            let escaped = if escaped_at(context.input, span.start) {
                vec![0]
            } else {
                Vec::new()
            };
            (text.chars().collect(), escaped, false)
        } else {
            break;
        };
        first = at;
        pieces.push((
            RunPiece {
                index: at,
                len: text.len(),
                emphasis,
            },
            text,
            escaped,
        ));
    }
    pieces.reverse();
    let mut chars: Vec<char> = Vec::new();
    let mut escapes = HashSet::new();
    let mut run = Vec::with_capacity(pieces.len());
    for (piece, text, escaped) in pieces {
        escapes.extend(escaped.into_iter().map(|index| chars.len() + index));
        chars.extend(text);
        run.push(piece);
    }
    if let Node::Branch { children, .. } = current
        && let Some(Node::Leaf((Event::Str(text), span))) = children.first()
    {
        if escaped_at(context.input, span.start) {
            escapes.insert(chars.len());
        }
        chars.extend(text.chars());
    }
    // 0.1.17 escapes a `|` that opens a continuation line or a note body, so it stays in the word.
    let before = out.get(..first).unwrap_or_default();
    let opens = match before.iter().rev().find(|node| !is_escape(node)) {
        Some(before) => matches!(before, Node::Leaf((Event::Softbreak, _))),
        None => context.note_start,
    };
    if chars.first() == Some(&'|') && opens {
        escapes.insert(0);
    }
    (run, chars, escapes)
}

/// The emphasis as written, delimiters included.
fn emphasis_source(node: &Node<'_>, input: &str) -> Option<String> {
    if !emphasis(node) {
        return None;
    }
    let Node::Branch { start, end, .. } = node else {
        return None;
    };
    input.get(start.1.start..end.1.end).map(str::to_string)
}

/// The characters of `source` with each escape removed, and the index of each escaped character.
fn unescape(source: &str) -> (Vec<char>, Vec<usize>) {
    let chars: Vec<char> = source.chars().collect();
    let mut text = Vec::with_capacity(chars.len());
    let mut escaped = Vec::new();
    let mut at = 0;
    while at < chars.len() {
        if at_char(&chars, at) == '\\' && chars.get(at + 1).is_some_and(char::is_ascii_punctuation)
        {
            escaped.push(text.len());
            at += 1;
        }
        text.push(at_char(&chars, at));
        at += 1;
    }
    (text, escaped)
}

/// A word start inside an emphasis moves past it: 0.1.17 breaks the emphasis there, the tree keeps it.
fn whole_emphasis(run: &[RunPiece], begin: usize) -> usize {
    let mut at = 0;
    for piece in run {
        let end = at + piece.len;
        if piece.emphasis && begin > at && begin < end {
            return end;
        }
        at = end;
    }
    begin
}

/// Where the run's last emphasis ends, 0 without one.
fn after_emphasis(run: &[RunPiece]) -> usize {
    let mut at = 0;
    let mut end = 0;
    for piece in run {
        at += piece.len;
        if piece.emphasis {
            end = at;
        }
    }
    end
}

fn take_run_suffix<'s>(
    out: &mut Vec<Node<'s>>,
    run: &mut Vec<RunPiece>,
    mut taken: usize,
    current: &mut Node<'s>,
) {
    // Collected back to front, reversed once at the end.
    let mut word: Vec<Node<'s>> = Vec::new();
    while taken > 0 {
        let Some(piece) = run.pop() else {
            break;
        };
        // Escapes after the piece go with the word; they render nothing.
        while out.len() > piece.index + 1 {
            word.extend(out.pop());
        }
        if piece.emphasis {
            taken = taken.saturating_sub(piece.len);
            word.extend(out.pop());
            continue;
        }
        let Some(Node::Leaf((Event::Str(text), span))) = out.last_mut() else {
            break;
        };
        let count = text.chars().count();
        let keep = count.saturating_sub(taken);
        let cut = text
            .char_indices()
            .nth(keep)
            .map_or(text.len(), |(at, _)| at);
        let suffix = text.get(cut..).unwrap_or_default().to_string();
        taken -= count - keep;
        let at = span.start + cut;
        word.push(Node::Leaf((Event::Str(suffix.into()), at..span.end)));
        if cut == 0 {
            out.pop();
        } else {
            let prefix = text.get(..cut).unwrap_or_default().to_string();
            *text = prefix.into();
            span.end = at;
        }
    }
    word.reverse();
    to_word_span(current, word, true);
}

/// 0.1.17 attributes no word when the character before `{` is an unescaped `` ` ``, `*`, `_`, `~`, `^`, `]` or `>`.
fn no_word_before(chars: &[char], escapes: &HashSet<usize>) -> bool {
    let Some(last) = chars.len().checked_sub(1) else {
        return false;
    };
    !escapes.contains(&last)
        && matches!(
            at_char(chars, last),
            '`' | '*' | '_' | '~' | '^' | ']' | '>'
        )
}

/// The attributed text's own prefix before the word stays plain text.
fn split_attributed_text<'s>(out: &mut Vec<Node<'s>>, current: &mut Node<'s>, cut: usize) {
    let Node::Branch { children, .. } = current else {
        return;
    };
    let Some(Node::Leaf((Event::Str(text), span))) = children.first() else {
        return;
    };
    let at = text
        .char_indices()
        .nth(cut)
        .map_or(text.len(), |(at, _)| at);
    let prefix = text.get(..at).unwrap_or_default().to_string();
    let suffix = text.get(at..).unwrap_or_default().to_string();
    let split = span.start + at;
    out.push(Node::Leaf((Event::Str(prefix.into()), span.start..split)));
    let end = span.end;
    to_word_span(
        current,
        vec![Node::Leaf((Event::Str(suffix.into()), split..end))],
        false,
    );
}

/// `current` holds `word`, followed by its own text unless `own` is false.
fn to_word_span<'s>(current: &mut Node<'s>, mut word: Vec<Node<'s>>, own: bool) {
    let Node::Branch {
        start, children, ..
    } = current
    else {
        return;
    };
    if own {
        word.append(children);
    }
    if let Some(
        Node::Leaf((_, span))
        | Node::Branch {
            start: (_, span), ..
        },
    ) = word.first()
    {
        start.1 = span.start..span.start;
    }
    *children = merge_strs(word);
}

/// Adjacent text joins into one `Str`; escapes inside the word drop out.
fn merge_strs(nodes: Vec<Node<'_>>) -> Vec<Node<'_>> {
    let mut merged: Vec<Node<'_>> = Vec::with_capacity(nodes.len());
    let mut pending: Option<(String, Range<usize>)> = None;
    for node in nodes {
        match node {
            Node::Leaf((Event::Escape, _)) => {}
            Node::Leaf((Event::Str(text), span)) => match pending.as_mut() {
                Some((buffer, range)) => {
                    buffer.push_str(&text);
                    range.end = span.end;
                }
                None => pending = Some((text.to_string(), span)),
            },
            other => {
                if let Some((buffer, range)) = pending.take() {
                    merged.push(Node::Leaf((Event::Str(buffer.into()), range)));
                }
                merged.push(other);
            }
        }
    }
    if let Some((buffer, range)) = pending {
        merged.push(Node::Leaf((Event::Str(buffer.into()), range)));
    }
    merged
}

fn escaped_at(input: &str, offset: usize) -> bool {
    input
        .as_bytes()
        .get(..offset.min(input.len()))
        .unwrap_or_default()
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count()
        % 2
        == 1
}

/// 0.1.17: a word right after an unescaped `{` does not take a leading `+`, `-` or `=` (an edit-mark opener).
fn word_begin(text: &[char], end: usize, escapes: &HashSet<usize>, link_text: bool) -> usize {
    let begin = word_start(text, end, escapes, link_text);
    if begin > 0
        && at_char(text, begin - 1) == '{'
        && !escapes.contains(&(begin - 1))
        && matches!(text.get(begin), Some('+' | '-' | '='))
    {
        begin + 1
    } else {
        begin
    }
}

/// 0.1.17 word walk back from `end` (carve-js#5952): whitespace, an unescaped quote, bracket, backtick, `>`, `|`,
/// unpaired `}` or a `{` before anything but a letter, `.`, `#`, `%` or space ends the word. A `}` whose pair opens
/// that way or with an escaped `{` keeps the pair, the `}` alone when the pair holds whitespace; an unpaired `}`
/// after one of `+-=~^*_` stays with that character.
fn word_start(text: &[char], end: usize, escapes: &HashSet<usize>, link_text: bool) -> usize {
    let mut at = end;
    let mut openers: Option<HashMap<usize, usize>> = None;
    while at > 0 {
        let index = at - 1;
        let c = at_char(text, index);
        if js_space(c) {
            break;
        }
        if !escapes.contains(&index) && c == '}' {
            let openers = openers.get_or_insert_with(|| brace_openers(text, escapes));
            let Some(before) = close_brace_start(text, index, openers, escapes) else {
                break;
            };
            at = before;
            continue;
        }
        if !escapes.contains(&index) && ends_word(text, index, link_text) {
            break;
        }
        at -= 1;
    }
    at
}

fn ends_word(text: &[char], index: usize, link_text: bool) -> bool {
    match at_char(text, index) {
        ']' => !link_text,
        '{' => !literal_brace(text, index),
        c => matches!(c, '"' | '\'' | '[' | '`' | '>' | '|'),
    }
}

/// Where the word continues before an unescaped `}`, or `None` when the `}` ends it.
fn close_brace_start(
    text: &[char],
    close: usize,
    openers: &HashMap<usize, usize>,
    escapes: &HashSet<usize>,
) -> Option<usize> {
    if let Some(&open) = openers.get(&close)
        && (escapes.contains(&open) || literal_brace(text, open))
    {
        let inside = text.get(open..close).unwrap_or_default();
        return Some(if inside.iter().any(|&c| js_space(c)) {
            close
        } else {
            open
        });
    }
    (close > 0
        && matches!(
            at_char(text, close - 1),
            '+' | '-' | '=' | '~' | '^' | '*' | '_'
        ))
    .then(|| close - 1)
}

/// Each unescaped `}` mapped to the `{` (escaped or not) it closes, in one pass.
fn brace_openers(text: &[char], escapes: &HashSet<usize>) -> HashMap<usize, usize> {
    let mut openers = HashMap::new();
    let mut stack = Vec::new();
    for (at, &c) in text.iter().enumerate() {
        if c == '{' {
            stack.push(at);
        } else if c == '}'
            && !escapes.contains(&at)
            && let Some(open) = stack.pop()
        {
            openers.insert(at, open);
        }
    }
    openers
}

fn literal_brace(text: &[char], open: usize) -> bool {
    matches!(text.get(open + 1), Some(c) if matches!(c, '.' | '#' | '%' | ' ' | '\t') || c.is_ascii_alphabetic())
}
