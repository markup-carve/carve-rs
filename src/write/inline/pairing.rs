//! Delimiter pairing within one inline context (C2-W-069).
use super::{Arr, NodeKind, V, ch, children, grammar, kind, text};

/// A text that starts with the mark can pair it with the enclosing closer, depending on what is written before the text.
fn starts_pair_after_inline(
    w: &mut super::Writer<'_>,
    nodes: Arr<'_>,
    index: usize,
    mark: char,
) -> bool {
    let after = nodes
        .get(index)
        .and_then(|n| text(n).strip_prefix(mark))
        .and_then(|rest| rest.chars().next());
    let Some(after) = after.filter(|after| *after != mark) else {
        return false;
    };
    // Behind the same mark it is part of a run, which pairs with nothing.
    super::edges::written_before(w, nodes, index)
        .filter(|before| *before != mark)
        .is_some_and(|before| {
            // C2-I-048: a mark that closes here ends the pair early. Behind a word the repair rounds decide.
            let closes = !crate::chars::is_flank_space(before)
                && !crate::chars::is_word(before)
                && !crate::chars::is_word(after);
            closes || grammar::can_open(Some(before), Some(after))
        })
}

/// How the writer treats the marks of a text below a pair.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Marks {
    /// A direct child of the pair, which has its own checks.
    Direct,
    /// The read-back check can escape them.
    Checked,
    /// They stay as they are.
    Bare,
}

/// A delimiter in the text of any nested span, as a deletion, can pair with this pair's bare closer.
pub(super) fn nested_pairing_mark(w: &mut super::Writer<'_>, node: V<'_>, mark: char) -> bool {
    // The last field tells a text that a mark of its parent stands directly before it.
    let mut pending: Vec<(V<'_>, Marks, bool)> = children(node)
        .iter()
        .map(|child| (child, Marks::Direct, false))
        .collect();
    let mut bare = BareText::default();
    while let Some((child, marks, shielded)) = pending.pop() {
        match kind(child) {
            NodeKind::Text => {
                let value = text(child);
                if marks == Marks::Checked && pairing_text(value, mark) {
                    return true;
                }
                if marks == Marks::Bare {
                    bare.push(value, mark, |_| false);
                } else {
                    bare.behind.push((value, false));
                }
                bare.pass(mark, shielded);
            }
            NodeKind::CitationGroup => {
                let raw = super::edges::raw_text(child).unwrap_or("[");
                bare.push(raw, mark, |at| crate::pair_marks::escaped(raw, at));
                bare.pass(mark, shielded);
            }
            // C2-A-175: the pairs of a ruby are written as its text.
            NodeKind::Ruby => {
                // The parentheses of the annotation stand between its text and a brace behind the ruby.
                bare.end(mark);
                pending.extend(ruby_texts(child, shielded));
            }
            NodeKind::InlineExtension => {
                if let Some(fallback) = super::edges::written_fallback(w, child) {
                    pending.extend(first_shielded(fallback, Marks::Bare, shielded));
                } else {
                    bare.end(mark);
                }
            }
            NodeKind::SmallCaps => {
                pending.extend(first_shielded(children(child), marks.below(), shielded));
            }
            _ if super::edges::empty_wrapper(child) => {}
            other => {
                bare.end(mark);
                if !grammar::bracket_barrier(other) {
                    pending.extend(first_shielded(children(child), marks.below(), true));
                }
            }
        }
    }
    bare.end(mark);
    bare.pairs && !bare.closes_braces
}

/// The nodes of a wrapper for the visit, the first of them behind what stands before the wrapper's content.
fn first_shielded(
    nodes: Arr<'_>,
    marks: Marks,
    shielded: bool,
) -> impl Iterator<Item = (V<'_>, Marks, bool)> {
    let below = nodes.iter().enumerate();
    below.map(move |(at, node)| (node, marks, at == 0 && shielded))
}

/// The written nodes of a ruby: the first base has no mark before it, the rest stand behind a parenthesis.
fn ruby_texts(ruby: V<'_>, shielded: bool) -> impl Iterator<Item = (V<'_>, Marks, bool)> {
    let written = crate::write::node::written_inlines(ruby);
    let below = written.into_iter().enumerate();
    below.map(move |(at, node)| (node, Marks::Bare, shielded || at > 0))
}

impl Marks {
    fn below(self) -> Self {
        if self == Self::Bare {
            self
        } else {
            Self::Checked
        }
    }
}

/// The text below a pair that the writer leaves as it is, visited from its end.
#[derive(Default)]
struct BareText<'t> {
    pairs: bool,
    /// C2-I-047: a mark before a brace would close the braced form of the outer pair early.
    closes_braces: bool,
    /// The pieces that are written directly behind the next one, the last piece first; true for a piece left bare.
    behind: Vec<(&'t str, bool)>,
}

impl<'t> BareText<'t> {
    fn push(&mut self, value: &'t str, mark: char, escaped: impl Fn(usize) -> bool) {
        self.pairs = self.pairs || bare_mark_pairs(value, mark, escaped);
        self.behind.push((value, true));
    }

    /// `shielded`: a mark of the parent stands between this text and what is written before it.
    fn pass(&mut self, mark: char, shielded: bool) {
        if shielded {
            self.end(mark);
        }
    }

    /// A character that belongs to no piece stands before the pieces read so far.
    fn end(&mut self, mark: char) {
        self.closes_braces |= closes_before_brace(&self.behind, mark);
        self.behind.clear();
    }
}

/// Whether the reader ends the braced form of a pair at a bare mark inside its `pieces`, the last one first.
fn closes_before_brace(pieces: &[(&str, bool)], mark: char) -> bool {
    let is_candidate = pieces
        .iter()
        .any(|(value, bare)| *bare && value.contains(mark))
        && pieces.iter().any(|(value, _)| value.contains(ch::RBRACE));
    if !is_candidate {
        return false;
    }
    let mut content = String::new();
    for (value, bare) in pieces.iter().rev() {
        if *bare {
            content.push_str(value);
        } else {
            push_neutral(&mut content, value);
        }
    }
    // The full stops keep the pieces apart from the marks of the pair.
    !holds_as_braced(&format!(".{content}."), mark)
}

/// Whether the reader keeps a braced pair around `content` whole.
fn holds_as_braced(content: &str, mark: char) -> bool {
    crate::inline::is_one_pair(&format!("{{{mark}{content}{mark}}}"))
}

/// Whether the reader keeps a bare pair around `content` whole.
fn holds_as_bare(content: &str, mark: char) -> bool {
    crate::inline::is_one_pair(&format!("{mark}{content}{mark}"))
}

/// A text that the read-back check can escape: it opens no form, but a backtick in it can end a code span.
fn push_neutral(source: &mut String, value: &str) {
    for c in value.chars() {
        match c {
            ch::TICK => source.push_str("\\`"),
            ch::RBRACE => source.push(c),
            c if c.is_ascii_punctuation() => source.push('.'),
            c => source.push(c),
        }
    }
}

/// C2-I-047 to C2-I-049: a lone mark that the writer leaves bare opens or closes a pair here, or stands
/// between two word characters, where it keeps the outer pair from forming (C2-I-053). Behind or before
/// a brace it belongs to a braced form, which the braces of the outer pair do not shield.
fn bare_mark_pairs(value: &str, mark: char, escaped: impl Fn(usize) -> bool) -> bool {
    value.match_indices(mark).any(|(at, _)| {
        let before = value[..at].chars().next_back();
        let after = value[at + mark.len_utf8()..].chars().next();
        if [before, after].contains(&Some(mark))
            || before == Some(ch::LBRACE)
            || after == Some(ch::RBRACE)
            || escaped(at)
        {
            return false;
        }
        let (Some(before), Some(after)) = (before, after) else {
            return true;
        };
        let closes = !crate::chars::is_flank_space(before) && !crate::chars::is_word(after);
        let between_words = crate::chars::is_word(before) && crate::chars::is_word(after);
        closes || between_words || grammar::can_open(Some(before), Some(after))
    })
}

/// A nested text mark pairs at either edge of its text, or behind a character that is no space and before one.
fn pairing_text(value: &str, mark: char) -> bool {
    value.char_indices().any(|(at, ch)| {
        if ch != mark {
            return false;
        }
        if at == 0 || at + ch.len_utf8() == value.len() {
            return true;
        }
        let before = value[..at].chars().next_back();
        let after = value[at + 1..].chars().next();
        before.is_some_and(|c| !crate::chars::is_flank_space(c))
            && after.is_some_and(crate::chars::is_flank_space)
    })
}

/// A text mark beside a nested pair can join that pair's own delimiter run.
pub(super) fn nested_combined_run(node: V<'_>, mark: char) -> bool {
    let items = children(node);
    items.iter().enumerate().any(|(at, item)| {
        kind(item) == NodeKind::Text
            && text(item).ends_with(mark)
            && items.get(at + 1).is_some_and(|next| {
                matches!(kind(next), NodeKind::Emphasis | NodeKind::Strong)
                    && children(next).iter().any(|child| {
                        kind(child) == NodeKind::Text
                            && text(child).contains(if mark == ch::STRONG {
                                ch::EMPHASIS
                            } else {
                                ch::STRONG
                            })
                    })
            })
    })
}

/// A single inner mark joins the combined token around it unless the outer pair is braced.
pub(super) fn lone_nested_mark(node: V<'_>, mark: char) -> bool {
    let outer = children(node);
    let Some(child) = outer.first().filter(|_| outer.len() == 1) else {
        return false;
    };
    if !matches!(kind(child), NodeKind::Emphasis | NodeKind::Strong) {
        return false;
    }
    let inner = children(child);
    inner.len() == 1
        && inner
            .first()
            .is_some_and(|n| kind(n) == NodeKind::Text && text(n).as_bytes() == [mark as u8])
}

/// C2-W-069: the node's own mark needs a braced form only where a text child can pair with it.
pub(super) fn braced_by_content(w: &mut super::Writer<'_>, node: V<'_>, mark: char) -> bool {
    super::edges::needs_braces(w, node, mark)
        || holds_pairing_mark(children(node), mark)
        || pairs_into_wrapper(w, children(node), mark)
        || pairs_behind_inline(w, node, mark)
}

/// Whether a text pairs its first mark. The pair stays bare where only that form holds its content: C2-I-057, a run of
/// marks before a brace ends the braced form alone.
fn pairs_behind_inline(w: &mut super::Writer<'_>, node: V<'_>, mark: char) -> bool {
    let nodes = children(node);
    let pairs = nodes.iter().enumerate().any(|(index, node)| {
        kind(node) == NodeKind::Text && starts_pair_after_inline(w, nodes, index, mark)
    });
    if !pairs {
        return false;
    }
    let content = content_sketch(w, nodes);
    !content.contains(mark) || holds_as_braced(&content, mark) || !holds_as_bare(&content, mark)
}

/// What the writer cannot escape below a pair, at its place. Other nodes only keep their neighbors apart.
fn content_sketch(w: &mut super::Writer<'_>, nodes: Arr<'_>) -> String {
    let mut sketch = Sketch::default();
    sketch.queue(nodes.iter());
    while let Some(step) = sketch.pending.pop() {
        match step {
            Step::Node(node) => sketch.add(w, node),
            Step::Close(mark) => sketch.out.push_str(mark),
        }
    }
    sketch.out
}

enum Step<'t> {
    Node(V<'t>),
    Close(&'static str),
}

#[derive(Default)]
struct Sketch<'t> {
    out: String,
    /// What is left to add, the next step last.
    pending: Vec<Step<'t>>,
}

impl<'t> Sketch<'t> {
    fn queue(&mut self, nodes: impl DoubleEndedIterator<Item = V<'t>>) {
        self.pending.extend(nodes.rev().map(Step::Node));
    }

    fn add(&mut self, w: &mut super::Writer<'_>, node: V<'t>) {
        match kind(node) {
            NodeKind::Text => push_neutral(&mut self.out, text(node)),
            NodeKind::SoftBreak | NodeKind::HardBreak => self.out.push(' '),
            NodeKind::CitationGroup => {
                let raw = super::edges::raw_text(node).unwrap_or(".");
                self.out.push_str(raw);
            }
            NodeKind::SmallCaps => self.queue(children(node).iter()),
            NodeKind::Ruby => self.queue(crate::write::node::written_inlines(node).into_iter()),
            NodeKind::InlineExtension => match super::edges::written_fallback(w, node) {
                Some(fallback) => self.queue(fallback.iter()),
                None => self.out.push('.'),
            },
            _ => self.add_other(node),
        }
    }

    fn add_other(&mut self, node: V<'t>) {
        if super::edges::braced_comment(node) {
            let value = crate::write::node::s(node, "value").unwrap_or_default();
            self.out.extend(["{% ", value, " %}"]);
        } else if super::edges::empty_wrapper(node) {
            // It writes nothing.
        } else if grammar::bracket_barrier(kind(node)) || children(node).is_empty() {
            self.out.push('.');
        } else {
            self.out.push_str("{^");
            self.pending.push(Step::Close("^}"));
            self.queue(children(node).iter());
        }
    }
}

/// C2-A-040, C2-W-069: a text that ends in the mark pairs with what a wrapper writes directly behind it, as it does
/// with a text there.
fn pairs_into_wrapper(w: &mut super::Writer<'_>, nodes: Arr<'_>, mark: char) -> bool {
    let ends_in_mark = |node: V<'_>| kind(node) == NodeKind::Text && text(node).ends_with(mark);
    if !nodes.iter().any(ends_in_mark) {
        return false;
    }
    let list: Vec<V<'_>> = nodes.iter().collect();
    list.iter().enumerate().any(|(index, node)| {
        let rest = list.get(index + 1..).unwrap_or_default();
        let before = Some(*node)
            .filter(|node| ends_in_mark(*node))
            .and_then(|node| text(node).strip_suffix(mark)?.chars().next_back())
            .filter(|before| *before != mark && *before != ch::LBRACE);
        let wrapped = rest.first().is_some_and(|next| {
            matches!(kind(*next), NodeKind::SmallCaps | NodeKind::InlineExtension)
        });
        match before {
            Some(before) if wrapped => super::edges::following(w, rest)
                .is_some_and(|after| mark_inside_text_pairs(before, after, mark)),
            _ => false,
        }
    })
}

fn holds_pairing_mark(nodes: Arr<'_>, mark: char) -> bool {
    nodes.iter().enumerate().any(|(index, node)| {
        if kind(node) != NodeKind::Text {
            return false;
        }
        // A mark split from the smart punctuation behind it can pair in the bare form.
        if text(node)
            .strip_suffix(mark)
            .is_some_and(|prefix| !prefix.ends_with([mark, ch::LBRACE]))
            && nodes
                .get(index + 1)
                .is_some_and(|n| kind(n) == NodeKind::SmartPunctuation)
        {
            return true;
        }
        let mut chars = text(node).chars().peekable();
        let mut previous = None;
        let next = nodes.get(index + 1).filter(|n| kind(*n) == NodeKind::Text);
        while let Some(ch) = chars.next() {
            let following = chars.peek().copied();
            if ch == mark
                && let Some(before) = previous
                && before != mark
                && before != ch::LBRACE
            {
                if let Some(after) = following {
                    if mark_inside_text_pairs(before, after, mark) {
                        return true;
                    }
                } else if !crate::chars::is_flank_space(before)
                    && next.is_some_and(|n| text(n).starts_with(ch::RBRACE))
                {
                    return true;
                }
            }
            previous = Some(ch);
        }
        false
    })
}

fn mark_inside_text_pairs(before: char, after: char, mark: char) -> bool {
    (crate::chars::is_word(before) && crate::chars::is_word(after))
        || (grammar::can_open(Some(before), Some(after)) && after != mark)
        || (after == ch::RBRACE && !crate::chars::is_flank_space(before))
}
