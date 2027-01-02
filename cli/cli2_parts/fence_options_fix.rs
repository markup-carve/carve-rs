//! The bounded C2-T-049 fixer for foreign code fence line options.
use crate::api::{self, LintOptions, Tree};
use crate::ast::owned::{Attrs, Document, Node};
use crate::fence_line_options::LineOptions;
use crate::tables::TAB_STOP;
use std::collections::BTreeMap;

#[derive(Default)]
struct Fences(BTreeMap<usize, Fence>);

struct Fence {
    end: usize,
    attrs: Attrs,
    /// The end of the block in front, comments aside.
    behind: usize,
}

impl Fences {
    fn collect(document: &Document) -> Self {
        let mut fences = Self::default();
        let mut behind = 0;
        for node in &document.children {
            fences.visit(node, &mut behind);
        }
        fences
    }

    fn visit(&mut self, node: &Node, behind: &mut usize) {
        let pos = node.pos().filter(|pos| pos.file.is_none());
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
                behind: *behind,
            };
            self.0.insert(pos.start_offset as usize, fence);
        }
        let mut within = 0;
        node.for_each_child(&mut |child| self.visit(child, &mut within));
        if let Some(pos) = pos.filter(|_| !matches!(node, Node::Comment(_))) {
            *behind = pos.end_offset as usize;
        }
    }

    fn containing(&self, offset: usize) -> Option<(usize, &Fence)> {
        let (start, fence) = self.0.range(..=offset).next_back()?;
        (fence.end > offset).then_some((*start, fence))
    }
}

/// The parses that may look for edits that change the document, in one source. What they do not settle is left out.
const MAX_CHECKS: usize = 24;

/// The edit of a finding: the range it replaces and the new text.
pub(super) type Edit = ((usize, usize), String);

#[derive(Clone)]
struct Move {
    /// The start of the finding.
    finding: usize,
    /// The start of the code block.
    block: usize,
    edit: Edit,
    added: Attrs,
}

/// The edits of the options in one source, by the start of their finding. With all of them made, the document is the
/// same but for the attributes of these code blocks.
pub(super) struct FenceEdits(BTreeMap<usize, Edit>);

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
        };
        let sound = check.sound(&moves);
        Self(
            sound
                .into_iter()
                .map(|own| (own.finding, own.edit))
                .collect(),
        )
    }

    pub(super) fn get(&self, finding: usize) -> Option<Edit> {
        self.0.get(&finding).cloned()
    }
}

struct Check<'a> {
    source: &'a str,
    tree: &'a Tree,
    options: &'a LintOptions,
    left: usize,
}

impl Check<'_> {
    /// The moves that change nothing but the attributes of their code blocks.
    fn sound(&mut self, moves: &[Move]) -> Vec<Move> {
        if moves.is_empty() || self.left == 0 {
            return Vec::new();
        }
        self.left -= 1;
        if self.keeps_document(moves) {
            return moves.to_vec();
        }
        if moves.len() == 1 {
            return Vec::new();
        }
        let (first, second) = moves.split_at(moves.len() / 2);
        let mut sound = self.sound(first);
        let other = self.sound(second);
        // Each half holds on its own, but both go into one source.
        let joined = !sound.is_empty() && !other.is_empty();
        sound.extend(other);
        if !joined || self.keeps_document(&sound) {
            sound
        } else {
            Vec::new()
        }
    }

    fn keeps_document(&self, moves: &[Move]) -> bool {
        let mut fixed = String::with_capacity(self.source.len());
        let mut at = 0;
        for own in moves {
            let ((start, end), text) = &own.edit;
            let Some(before) = self.source.get(at..*start) else {
                return false;
            };
            fixed.push_str(before);
            fixed.push_str(text);
            at = *end;
        }
        fixed.push_str(self.source.get(at..).unwrap_or_default());
        let Ok(read) = api::prepare_lint(fixed.as_bytes(), self.options) else {
            return false;
        };
        let added = moves
            .iter()
            .map(|own| (own.block, own.added.clone()))
            .collect();
        api::adds_only_code_attrs(self.tree, &added, read.document())
    }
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
    let edit = if added.is_empty() {
        ((suffix_start, end), String::new())
    } else if attributes_above {
        let close = attribute_close(source, block, line_start)?;
        let tail = source.get(close..suffix_start)?;
        ((close, end), format!(" {}{tail}", spelled(&added)))
    } else {
        let prefix = source.get(line_start..fence_start)?;
        let opener = source.get(fence_start..suffix_start)?;
        let text = below_attributes(source, line_start, own.behind, prefix, opener, &added);
        ((line_start, end), text)
    };
    Some(Move {
        finding: start,
        block,
        edit,
        added,
    })
}

/// The fence line with a new attribute line above it. The fence keeps its column.
fn below_attributes(
    source: &str,
    line_start: usize,
    behind: usize,
    prefix: &str,
    opener: &str,
    added: &Attrs,
) -> String {
    let continuation = continuation(prefix);
    let separator = if continuation == prefix {
        separator(source, line_start, prefix, behind)
    } else {
        String::new()
    };
    let attributes = spelled(added);
    let br = line_break(source.get(line_start..).unwrap_or_default());
    format!("{separator}{prefix}{{{attributes}}}{br}{continuation}{opener}")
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

/// Another block directly above would take the attribute line, or hold it as text, so a blank line comes between. Below
/// a plus that attaches the code block it would end the attachment.
fn separator(source: &str, line_start: usize, prefix: &str, behind: usize) -> String {
    let above = source.get(..line_start).unwrap_or_default();
    let mut lines = above.split_inclusive('\n').rev();
    let content = |line: &str| line.trim_matches([' ', '\t', '>', '\r', '\n']).to_string();
    let Some(last) = lines.next().filter(|line| !content(line).is_empty()) else {
        return String::new();
    };
    let mut at = line_start;
    for line in std::iter::once(last).chain(lines) {
        at -= line.len();
        let text = content(line);
        if text == "+" && at >= behind {
            return String::new();
        }
        if !text.starts_with("%%") {
            break;
        }
    }
    format!("{}{}", prefix.trim_end(), line_break(last))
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
    let mut rest = prefix;
    while let Some(first) = rest.chars().next() {
        let length = match first {
            ' ' | '\t' | '>' => 1,
            // A byte order mark has no column.
            '\u{FEFF}' => first.len_utf8(),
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
        '\u{FEFF}' => column,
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
