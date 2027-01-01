//! Delimiter pairing within one inline context (C2-W-069).
use super::sketch::{PairingText, settled_braces};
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

/// How a piece of the text below a pair is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Piece {
    /// The read-back check can escape its marks.
    Checked,
    /// A text left bare. A mark before a brace there can still take a backslash.
    Bare,
    /// A raw value, which takes no backslash.
    Raw,
}

/// A delimiter in the text of any nested span, as a deletion, can pair with this pair's bare closer.
pub(super) fn nested_pairing_mark(w: &mut super::Writer<'_>, node: V<'_>, mark: char) -> bool {
    let bare = visit_below(w, node, mark);
    bare.checked_pairs
        || (bare.pairs && {
            let braces = bare.closer == EarlyCloser::None;
            bare.settled(w, children(node), (mark, PairingText::Bare), braces)
        })
}

/// Visits the texts below `node` from its end.
fn visit_below<'t>(w: &mut super::Writer<'_>, node: V<'t>, mark: char) -> BareText<'t> {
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
                bare.may_end_braces |= value.contains(ch::RBRACE);
                bare.checked_pairs |= marks == Marks::Checked && pairing_text(value, mark);
                if marks == Marks::Bare {
                    bare.push((value, Piece::Bare), mark, |_| false);
                } else {
                    bare.behind.push((value, Piece::Checked));
                }
                bare.pass(mark, shielded);
            }
            NodeKind::CitationGroup => {
                bare.may_end_braces = true;
                let raw = super::edges::raw_text(child).unwrap_or("[");
                bare.push((raw, Piece::Raw), mark, |at| {
                    crate::pair_marks::escaped(raw, at)
                });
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
                bare.may_end_braces |= other == NodeKind::Comment;
                // C2-W-059: a comment whose value holds its own closer leaves the rest of it as text.
                if super::edges::behind_comment(child)
                    .is_some_and(|rest| rest.contains(&format!("{mark}}}")))
                {
                    bare.closer = EarlyCloser::Raw;
                }
                if !grammar::bracket_barrier(other) {
                    pending.extend(first_shielded(children(child), marks.below(), true));
                }
            }
        }
    }
    bare.end(mark);
    bare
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

/// C2-I-047: a mark before a brace below a pair would close the braced form of the pair early.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum EarlyCloser {
    #[default]
    None,
    /// The mark can take a backslash.
    Escapable,
    /// The mark takes no backslash.
    Raw,
}

/// The text below a pair that the writer leaves as it is, visited from its end.
#[derive(Default)]
struct BareText<'t> {
    pairs: bool,
    /// A text that the read-back check can escape pairs with the mark.
    checked_pairs: bool,
    closer: EarlyCloser,
    /// A raw value, a comment or a `}` in a text. Without one no mark can end the braces early.
    may_end_braces: bool,
    /// The pieces that are written directly behind the next one, the last piece first.
    behind: Vec<(&'t str, Piece)>,
}

impl<'t> BareText<'t> {
    /// `braces`, unless the reader holds the other form better.
    fn settled(
        &self,
        w: &mut super::Writer<'_>,
        nodes: Arr<'_>,
        pairing: (char, PairingText),
        braces: bool,
    ) -> bool {
        if self.may_end_braces {
            settled_braces(w, nodes, pairing, braces)
        } else {
            braces
        }
    }

    fn push(&mut self, piece: (&'t str, Piece), mark: char, escaped: impl Fn(usize) -> bool) {
        self.pairs = self.pairs || bare_mark_pairs(piece.0, mark, escaped);
        self.behind.push(piece);
    }

    /// `shielded`: a mark of the parent stands between this text and what is written before it.
    fn pass(&mut self, mark: char, shielded: bool) {
        if shielded {
            self.end(mark);
        }
    }

    /// A character that belongs to no piece stands before the pieces read so far.
    fn end(&mut self, mark: char) {
        if closes_before_brace(&self.behind, mark, |piece| piece != Piece::Checked) {
            let raw = closes_before_brace(&self.behind, mark, |piece| piece == Piece::Raw);
            let closer = if raw {
                EarlyCloser::Raw
            } else {
                EarlyCloser::Escapable
            };
            self.closer = self.closer.max(closer);
        }
        self.behind.clear();
    }
}

/// Whether a mark of the `pieces` that `counts` names, the last one first, stands before a `}` in their joined spelling, where a piece can
/// escape the first character of the next one or open a code span that ends in it.
fn closes_before_brace(
    pieces: &[(&str, Piece)],
    mark: char,
    counts: impl Fn(Piece) -> bool,
) -> bool {
    let holds = |ch: char| pieces.iter().any(|(value, _)| value.contains(ch));
    if !holds(ch::RBRACE) || !holds(mark) {
        return false;
    }
    let joined: String = pieces.iter().rev().map(|(value, _)| *value).collect();
    let mut ends = Vec::with_capacity(pieces.len());
    let mut end = 0;
    for (value, kind) in pieces.iter().rev() {
        end += value.len();
        ends.push((end, *kind));
    }
    let mut piece = 0;
    let mut at = 0;
    while let Some(ch) = joined.get(at..).and_then(|rest| rest.chars().next()) {
        while ends.get(piece).is_some_and(|(end, _)| *end <= at) {
            piece += 1;
        }
        let kind = ends.get(piece).map(|(_, kind)| *kind);
        let bare = kind.is_some_and(|kind| kind != Piece::Checked);
        let behind = at + ch.len_utf8();
        let rest = joined.get(behind..).unwrap_or_default();
        at = match ch {
            '\\' if bare => behind + rest.chars().next().map_or(0, char::len_utf8),
            ch::TICK if bare => super::edges::code_behind(&joined, at),
            _ if ch == mark && kind.is_some_and(&counts) && rest.starts_with(ch::RBRACE) => {
                return true;
            }
            _ => behind,
        };
    }
    false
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

/// Whether a text behind another inline pairs its first mark, unless a raw value would close the braced form early.
fn pairs_behind_inline(w: &mut super::Writer<'_>, node: V<'_>, mark: char) -> bool {
    let nodes = children(node);
    let mut texts = nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| kind(*node) == NodeKind::Text);
    texts.any(|(index, _)| starts_pair_after_inline(w, nodes, index, mark)) && {
        let below = visit_below(w, node, mark);
        let braces = below.closer != EarlyCloser::Raw;
        below.settled(w, nodes, (mark, PairingText::Direct), braces)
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
