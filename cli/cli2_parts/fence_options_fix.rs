//! The bounded C2-T-049 fixer for foreign code fence line options.
use crate::api::{self, LintOptions, PreparedLint, Tree};
use crate::ast::owned::{Attrs, Document, Node};
use crate::fence_line_options::LineOptions;
use crate::tables::TAB_STOP;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
struct Fences {
    by_start: BTreeMap<usize, Fence>,
    /// The containers around the node that is read.
    depth: usize,
    /// The start of the outermost block, or of the item in it, that is read.
    group: usize,
}

struct Fence {
    end: usize,
    attrs: Attrs,
    depth: usize,
    group: usize,
    front: Front,
}

/// The block in front of another one, comments aside.
#[derive(Clone, Copy, Default)]
struct Front {
    end: usize,
    /// The column of a heading. It goes on in a line directly below that starts further right.
    heading: Option<u32>,
}

impl Fences {
    fn collect(document: &Document) -> Self {
        let mut fences = Self::default();
        let mut front = Front::default();
        for node in &document.children {
            fences.visit(node, &mut front);
        }
        fences
    }

    fn visit(&mut self, node: &Node, front: &mut Front) {
        let pos = node.pos().filter(|pos| pos.file.is_none());
        if let Some(pos) = pos.filter(|_| self.depth < 2) {
            self.group = pos.start_offset as usize;
        }
        if let Node::CodeBlock(code) = node
            && let Some(pos) = pos
        {
            let mut attrs = code.attrs.as_deref().cloned().unwrap_or_default();
            for (key, _) in &mut attrs.key_values {
                key.make_ascii_lowercase();
            }
            let fence = Fence {
                end: pos.end_offset as usize,
                attrs,
                depth: self.depth,
                group: self.group,
                front: Front {
                    heading: front.heading.filter(|column| *column < pos.start_column),
                    ..*front
                },
            };
            self.by_start.insert(pos.start_offset as usize, fence);
        }
        let mut within = Front::default();
        self.depth += 1;
        node.for_each_child(&mut |child| self.visit(child, &mut within));
        self.depth -= 1;
        if let Some(pos) = pos.filter(|_| !matches!(node, Node::Comment(_))) {
            *front = Front {
                end: pos.end_offset as usize,
                heading: matches!(node, Node::Heading(_)).then_some(pos.start_column),
            };
        }
    }

    fn containing(&self, offset: usize) -> Option<(usize, &Fence)> {
        let (start, fence) = self.by_start.range(..=offset).next_back()?;
        (fence.end > offset).then_some((*start, fence))
    }
}

/// The parses that may look for edits that change the document, in one source. What they do not settle is left out.
const MAX_CHECKS: usize = 24;

/// Those of them that change only the first edit that fails in an item.
const FIRST_CHECKS: usize = 4;

/// The parses that may look for edits that failed only because of one in front of them.
const LATE_CHECKS: usize = 8;

/// The edit of a finding: the range it replaces and the new text.
pub(super) type Edit = ((usize, usize), String);

#[derive(Clone)]
struct Move {
    /// The start of the finding.
    finding: usize,
    /// The start of the code block.
    block: usize,
    /// The containers around it.
    depth: usize,
    group: usize,
    edit: Edit,
    /// The new text with a blank line where `edit` has none, or the other way round.
    other: Option<String>,
    added: Attrs,
}

/// The edits of the options in one source, by the start of their finding. With all of them made, the document is the
/// same but for the attributes of these code blocks.
pub(super) struct FenceEdits {
    edits: BTreeMap<usize, Edit>,
    fixed: RefCell<Option<Fixed>>,
}

/// A source with moved options and its lint.
type Fixed = (String, PreparedLint);

impl FenceEdits {
    pub(super) fn read(
        source: &str,
        tree: &Tree,
        findings: impl Iterator<Item = (usize, usize)>,
        options: &LintOptions,
    ) -> Self {
        let mut fences = None;
        let moves: Vec<Move> = findings
            .filter_map(|(start, end)| {
                let words = LineOptions::parse(source.get(start..end)?)?;
                let fences = fences.get_or_insert_with(|| Fences::collect(tree.document()));
                candidate(source, fences, &words, start, end)
            })
            .collect();
        let mut check = Check {
            source,
            tree,
            options,
            left: MAX_CHECKS,
            fixed: None,
        };
        let sound = check.sound(moves.clone());
        let sound = check.sound_late(sound, moves);
        Self {
            edits: sound
                .into_iter()
                .map(|own| (own.finding, own.edit))
                .collect(),
            fixed: RefCell::new(check.fixed),
        }
    }

    pub(super) fn get(&self, finding: usize) -> Option<Edit> {
        self.edits.get(&finding).cloned()
    }

    /// The lint of this source, where the check of the edits has made it.
    pub(super) fn take_lint(&self, source: &str) -> Option<PreparedLint> {
        let mut fixed = self.fixed.borrow_mut();
        fixed
            .take_if(|(own, _)| own == source)
            .map(|(_, lint)| lint)
    }
}

struct Check<'a> {
    source: &'a str,
    tree: &'a Tree,
    options: &'a LintOptions,
    left: usize,
    /// The last source that kept the document.
    fixed: Option<Fixed>,
}

/// What the document is after some moves.
enum Outcome {
    Kept,
    /// For each move, whether its code block lacks the attributes or left a container.
    Changed(Vec<bool>),
}

impl Check<'_> {
    /// The moves that change nothing but the attributes of their code blocks. One that fails gets its other text first.
    fn sound(&mut self, mut moves: Vec<Move>) -> Vec<Move> {
        while !moves.is_empty() && self.left > 0 {
            self.left -= 1;
            let lacking = match self.outcome(&moves) {
                Some(Outcome::Kept) => return moves,
                Some(Outcome::Changed(lacking)) => lacking,
                None => return Vec::new(),
            };
            if moves.len() > 1 && !lacking.contains(&true) {
                return self.sound_halves(moves);
            }
            let alone = moves.len() == 1;
            // One that fails can break the container of those behind it.
            let only_first = self.left >= MAX_CHECKS - FIRST_CHECKS;
            let mut lacking = lacking.into_iter();
            let mut failed = None;
            moves.retain_mut(|own| {
                let fails = alone || lacking.next() == Some(true);
                if !fails || (only_first && failed == Some(own.group)) {
                    return true;
                }
                failed = Some(own.group);
                let other = own.other.take();
                let spelled = other.is_some();
                own.edit.1 = other.unwrap_or_default();
                spelled
            });
        }
        Vec::new()
    }

    /// The sound moves and the last ones of the others that go with them.
    fn sound_late(&mut self, mut sound: Vec<Move>, mut others: Vec<Move>) -> Vec<Move> {
        let taken: BTreeSet<usize> = sound.iter().map(|own| own.finding).collect();
        others.retain(|own| !taken.contains(&own.finding));
        let mut count = 1;
        for _ in 0..LATE_CHECKS {
            if others.len() < 2 || count == 0 {
                break;
            }
            let start = others.len().saturating_sub(count);
            let late = others.get(start..).unwrap_or_default();
            let mut joined = sound.clone();
            joined.extend(late.iter().cloned());
            joined.sort_unstable_by_key(|own| own.finding);
            if matches!(self.outcome(&joined), Some(Outcome::Kept)) {
                sound = joined;
                others.truncate(start);
                count *= 2;
            } else {
                count = late.len() / 2;
            }
        }
        sound
    }

    fn sound_halves(&mut self, mut moves: Vec<Move>) -> Vec<Move> {
        let second = moves.split_off(moves.len() / 2);
        let mut sound = self.sound(moves);
        let other = self.sound(second);
        // Each half holds on its own, but both go into one source.
        let joined = !sound.is_empty() && !other.is_empty();
        sound.extend(other);
        if joined && !matches!(self.outcome(&sound), Some(Outcome::Kept)) {
            return Vec::new();
        }
        sound
    }

    fn outcome(&mut self, moves: &[Move]) -> Option<Outcome> {
        let mut fixed = String::with_capacity(self.source.len());
        let mut at = 0;
        let mut fence_ends = Vec::with_capacity(moves.len());
        for own in moves {
            let ((start, end), text) = &own.edit;
            fixed.push_str(self.source.get(at..*start)?);
            fixed.push_str(text);
            fence_ends.push(fixed.len());
            at = *end;
        }
        fixed.push_str(self.source.get(at..)?);
        let read = api::prepare_lint(fixed.as_bytes(), self.options).ok()?;
        let added = moves
            .iter()
            .map(|own| (own.block, own.added.clone()))
            .collect();
        if api::adds_only_code_attrs(self.tree, &added, read.document()) {
            self.fixed = Some((fixed, read));
            return Some(Outcome::Kept);
        }
        let fences = Fences::collect(read.document().document());
        let lacks = |(own, end): (&Move, usize)| {
            let fence = fences.containing(end.saturating_sub(1));
            fence.is_none_or(|(_, fence)| {
                fence.depth != own.depth || !holds(&fence.attrs, &own.added)
            })
        };
        Some(Outcome::Changed(
            moves.iter().zip(fence_ends).map(lacks).collect(),
        ))
    }
}

fn holds(attrs: &Attrs, added: &Attrs) -> bool {
    let named = |key: &String| attrs.key_values.iter().any(|(own, _)| own == key);
    added
        .classes
        .iter()
        .all(|name| attrs.classes.contains(name))
        && added.key_values.iter().all(|(key, _)| named(key))
}

fn candidate(
    source: &str,
    fences: &Fences,
    words: &LineOptions,
    start: usize,
    end: usize,
) -> Option<Move> {
    // A delimited table also has a fence, but is not a code block.
    let (block, own) = fences.containing(start)?;
    let line_start = line_start(source, start);
    let attributes_above = block < line_start;
    let fence_start = if attributes_above {
        line_start + source.get(line_start..start)?.find(['`', '~'])?
    } else {
        block
    };
    if !valid_info(source.get(fence_start..start)?) {
        return None;
    }
    let added = words.attributes(&own.attrs);
    let suffix_start = source.get(..start)?.trim_end_matches([' ', '\t']).len();
    let mut other = None;
    let edit = if added.is_empty() {
        ((suffix_start, end), String::new())
    } else if attributes_above {
        let close = attribute_close(source, block, line_start)?;
        let tail = source.get(close..suffix_start)?;
        ((close, end), format!(" {}{tail}", spelled(&added)))
    } else {
        let prefix = source.get(line_start..fence_start)?;
        let opener = source.get(fence_start..suffix_start)?;
        let text;
        (text, other) = below_attributes(source, line_start, own.front, prefix, opener, &added);
        ((line_start, end), text)
    };
    Some(Move {
        finding: start,
        block,
        depth: own.depth,
        group: own.group,
        edit,
        other,
        added,
    })
}

fn line_start(source: &str, at: usize) -> usize {
    source
        .get(..at)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |at| at + 1)
}

fn spelled(attrs: &Attrs) -> String {
    let classes = attrs.classes.iter().map(|name| format!(".{name}"));
    let keys = attrs
        .key_values
        .iter()
        .map(|(key, value)| format!("{key}={value}"));
    classes.chain(keys).collect::<Vec<_>>().join(" ")
}

/// The fence line with a new attribute line above it, and the same with or without a blank line between that one and the
/// text above, where there is some. Another block there can take the attribute line, or hold it as text. The fence keeps
/// its column.
fn below_attributes(
    source: &str,
    line_start: usize,
    front: Front,
    prefix: &str,
    opener: &str,
    added: &Attrs,
) -> (String, Option<String>) {
    let continuation = continuation(prefix);
    let attributes = spelled(added);
    let br = line_break(source.get(line_start..).unwrap_or_default());
    let direct = format!("{prefix}{{{attributes}}}{br}{continuation}{opener}");
    let above = source.get(..line_start).unwrap_or_default();
    let above = above.split_inclusive('\n').next_back().unwrap_or_default();
    if continuation != prefix || above.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        return (direct, None);
    }
    let apart = format!("{}{}{direct}", prefix.trim_end(), line_break(above));
    let in_heading = front.heading.is_some() && front.end + above.len() >= line_start;
    if in_heading || (prefix.is_empty() && !attaches(source, line_start, front.end)) {
        (apart, Some(direct))
    } else {
        (direct, Some(apart))
    }
}

/// Whether a plus above, with only comments between, attaches the block at this line: a blank line would end that.
fn attaches(source: &str, line_start: usize, behind: usize) -> bool {
    let above = source.get(..line_start).unwrap_or_default();
    let mut at = line_start;
    for line in above.split_inclusive('\n').rev() {
        at -= line.len();
        let text = line.trim();
        if !text.starts_with("%%") {
            return text == "+" && at >= behind;
        }
    }
    false
}

/// The ending of the first line.
fn line_break(text: &str) -> &'static str {
    let line = text.split_inclusive('\n').next().unwrap_or_default();
    if line.ends_with("\r\n") { "\r\n" } else { "\n" }
}

// Comment-only lines can intervene, and the comment itself may contain braces.
fn attribute_close(source: &str, start: usize, end: usize) -> Option<usize> {
    let mut at = end;
    for line in source.get(start..end)?.split_inclusive('\n').rev() {
        at -= line.len();
        if let Some((prefix, _)) = line.split_once('{')
            && !prefix.contains("%%")
        {
            return Some(at + line.rfind('}')?);
        }
    }
    None
}

/// Whether what stands before the options is a fence, a language and at most a title and a label.
fn valid_info(opener: &str) -> bool {
    let info = opener.trim_start_matches(['`', '~']).trim();
    let language_end = info.find(char::is_whitespace).unwrap_or(info.len());
    let (language, rest) = info.split_at(language_end);
    !language.is_empty()
        && language
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_+.-".contains(&b))
        && valid_title_and_label(rest.trim())
}

fn valid_title_and_label(mut tail: &str) -> bool {
    if let Some(title) = tail.strip_prefix('"') {
        let Some(close) = title_end(title) else {
            return false;
        };
        tail = title.get(close + 1..).unwrap_or_default().trim();
    }
    if let Some(label) = tail.strip_prefix('[') {
        let Some(close) = label.find(']') else {
            return false;
        };
        tail = label.get(close + 1..).unwrap_or_default().trim();
    }
    tail.is_empty()
}

/// The closing quote of a title, past escaped ones.
fn title_end(title: &str) -> Option<usize> {
    let mut escaped = false;
    title.bytes().position(|byte| {
        let closes = byte == b'"' && !escaped;
        escaped = byte == b'\\' && !escaped;
        closes
    })
}

/// The start of the next line of the same containers: a quote mark stays, and each column of another marker, with its
/// attributes or its task box, is a space.
fn continuation(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len());
    let mut column = 0;
    // A byte order mark has no column.
    let mut rest = prefix.strip_prefix('\u{FEFF}').unwrap_or(prefix);
    while let Some(first) = rest.chars().next() {
        let length = match first {
            ' ' | '\t' | '>' => 1,
            _ => marker_length(rest),
        };
        let (own, behind) = rest.split_at(length);
        let end = own.chars().fold(column, column_after);
        if matches!(first, ' ' | '\t' | '>') {
            out.push(first);
        } else {
            out.extend(std::iter::repeat_n(' ', end - column));
        }
        (column, rest) = (end, behind);
    }
    out
}

const fn column_after(column: usize, c: char) -> usize {
    match c {
        '\t' => column + TAB_STOP - column % TAB_STOP,
        _ => column + 1,
    }
}

/// The bytes up to the first space outside brackets, braces and quotes.
fn marker_length(text: &str) -> usize {
    let mut close = None;
    let mut quoted = false;
    let mut chars = text.char_indices();
    while let Some((at, c)) = chars.next() {
        match (c, close) {
            ('\\', _) => {
                chars.next();
            }
            ('"', Some('}')) => quoted = !quoted,
            _ if quoted => {}
            ('{', None) => close = Some('}'),
            ('[', None) => close = Some(']'),
            (c, Some(end)) if c == end => close = None,
            (' ' | '\t', None) => return at,
            _ => {}
        }
    }
    text.len()
}
