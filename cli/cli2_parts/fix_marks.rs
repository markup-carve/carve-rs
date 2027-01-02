//! The fixes that write a bare `*` or `/`. Where that mark would not open or close (C2-I-047, C2-I-048), they write the
//! braced form, which has no condition on the characters around it (C2-I-055).
use super::super::fix_map::EditMap;
use super::super::fix_references::{region, visit};
use super::{Finding, Replaced, Replacement, Replacements, replaced};
use crate::api;
use crate::ast::owned::Node;
use crate::chars::is_word;
use crate::tables::INLINE_DEPTH;
use std::collections::{BTreeSet, HashMap};
use std::ops::Range;

/// Runs that each brace or leave out only the spans that failed. After them every bare one that can fail is braced, and
/// after as many again every braced one is left out.
const SPAN_ROUNDS: usize = 10;

/// What a rule replaces at both ends of a span, and the bare mark it writes there.
#[derive(Clone, Copy)]
struct Marks {
    old: &'static str,
    new: char,
}

fn marks(rule: &str) -> Option<Marks> {
    let (old, new) = match rule {
        "markdown-strong-double-star" => ("**", '*'),
        "djot-emphasis-underscore" => ("_", '/'),
        _ => return None,
    };
    Some(Marks { old, new })
}

/// The content of a span between its old marks.
fn content(source: &str, range: &Range<usize>, marks: Marks) -> Option<Range<usize>> {
    let text = source.get(range.clone())?;
    let inner = text.strip_prefix(marks.old)?.strip_suffix(marks.old)?;
    let start = range.start + marks.old.len();
    (!inner.is_empty()).then(|| start..start + inner.len())
}

fn beside(source: &str, range: &Range<usize>) -> [Option<char>; 2] {
    let before = source
        .get(..range.start)
        .and_then(|text| text.chars().next_back());
    let after = source.get(range.end..).and_then(|text| text.chars().next());
    [before, after]
}

fn written(source: &str, range: &Range<usize>, marks: Marks, braced: bool) -> Option<String> {
    let inner = source.get(content(source, range, marks)?)?;
    let mark = marks.new;
    Some(if braced {
        format!("{{{mark}{inner}{mark}}}")
    } else {
        format!("{mark}{inner}{mark}")
    })
}

/// The new text of a finding of the two rules, braced next to a word character. `None` for another rule.
pub(super) fn span_text(source: &str, rule: &str, range: &Range<usize>) -> Option<Option<String>> {
    let marks = marks(rule)?;
    let braced = beside(source, range).into_iter().flatten().any(is_word);
    Some(written(source, range, marks, braced))
}

/// ASCII words between whitespace, or in the braced form also between words: these marks always make a span.
fn always_holds(source: &str, range: &Range<usize>, marks: Marks, braced: bool) -> bool {
    let inner = content(source, range, marks).and_then(|inner| source.get(inner));
    let plain = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b' ')
            && !text.starts_with(' ')
            && !text.ends_with(' ')
    };
    inner.is_some_and(plain)
        && beside(source, range)
            .into_iter()
            .flatten()
            .all(|own| own.is_whitespace() || (braced && is_word(own)))
}

/// What a source makes of the marks in it.
struct Spans {
    /// The ends of each span that a bare mark can write and of its content, by the mark and where the span starts.
    ends: HashMap<(char, usize), (usize, usize)>,
    /// The titles of its code blocks, which hold no spans: there the mark is only text. In source order.
    titles: Vec<Range<usize>>,
}

impl Spans {
    fn read(source: &str) -> Option<Self> {
        let tree = api::parse(source.as_bytes(), &api::ParseOptions::default()).ok()?;
        let (mut ends, mut titles) = (HashMap::new(), Vec::new());
        for node in &tree.document().children {
            visit(node, &mut |node| {
                let (mark, content) = match node {
                    Node::Strong(span) => ('*', &span.children),
                    Node::Emphasis(span) => ('/', &span.children),
                    Node::CodeBlock(code) => {
                        let title = code.title.iter().flatten();
                        titles.extend(title.filter_map(|text| region(text.pos())));
                        return;
                    }
                    _ => return,
                };
                if let Some(own) = region(node.pos()) {
                    let last = region(content.last().and_then(Node::pos));
                    let inner = last.map_or(own.start, |last| last.end);
                    ends.insert((mark, own.start), (own.end, inner));
                }
            });
        }
        titles.sort_by_key(|title| title.start);
        Some(Self { ends, titles })
    }

    fn in_title(&self, at: usize) -> bool {
        let next = self.titles.partition_point(|title| title.start <= at);
        next.checked_sub(1)
            .and_then(|own| self.titles.get(own))
            .is_some_and(|title| at < title.end)
    }

    /// A span starts and ends where the fix wrote its marks. Its range takes in the attributes behind the last mark, but
    /// its content ends before that mark.
    fn holds(&self, own: &Unsure, place: &Range<usize>) -> bool {
        let mark = if own.braced { 2 } else { 1 };
        let ends = self.ends.get(&(own.marks.new, place.start));
        ends.is_some_and(|(end, inner)| {
            *end == place.end || (*end > place.end && *inner + mark <= place.end)
        })
    }
}

/// Another form of a span that failed: a bare one is braced, and a braced one is left out. In a `title` it is bare.
fn respell(source: &str, found: &mut Vec<Replacement>, range: &Range<usize>, title: bool) -> bool {
    for own in found.iter_mut() {
        let Some(marks) = marks(&own.finding.key.rule) else {
            continue;
        };
        match written(source, range, marks, !title) {
            Some(text) if text != own.text => own.text = text,
            _ => {
                found.clear();
                return false;
            }
        }
    }
    true
}

/// A pair that the fixed source must show to be a span.
struct Unsure {
    range: Range<usize>,
    marks: Marks,
    braced: bool,
    /// It fails only at the depth cap, or where another pair fails first.
    capped: bool,
}

/// Counts what can stand open before a pair, as a mark opens no more than [`INLINE_DEPTH`] constructs deep (C2-I-118).
struct Room<'s> {
    source: &'s str,
    at: usize,
    line: usize,
    open: usize,
}

impl Room<'_> {
    /// Whether a pair at `start`, behind the pairs passed before, has room. Every opener has one of these characters or
    /// gets it from another fix, and none stays open over a blank line.
    fn reaches(&mut self, start: usize) -> bool {
        let text = self.source.as_bytes().get(self.at..start).unwrap_or(&[]);
        for (at, byte) in (self.at..).zip(text) {
            match byte {
                b'\n' => {
                    let line = self.source.get(self.line..at).unwrap_or("x");
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    if line.bytes().all(|byte| matches!(byte, b' ' | b'\t')) {
                        self.open = 0;
                    }
                    self.line = at + 1;
                }
                b'{' | b'[' | b'*' | b'/' | b'_' | b'~' | b'=' => self.open += 1,
                _ => {}
            }
        }
        self.at = self.at.max(start);
        self.open < INLINE_DEPTH
    }

    /// Leaves out a pair that holds, which closes what it opens.
    fn pass(&mut self, range: &Range<usize>) {
        self.at = self.at.max(range.end);
    }
}

fn unsure_spans(source: &str, findings: &[Finding], replacements: &Replacements) -> Vec<Unsure> {
    let titles = source.contains("```");
    let mut room = Room {
        source,
        at: 0,
        line: 0,
        open: 0,
    };
    let spans = findings.iter().filter_map(|finding| {
        let (marks, range) = (marks(&finding.key.rule)?, finding.edit.clone());
        let own = replacements.get(&(range.start, range.end))?.first()?;
        let braced = own.text.starts_with('{');
        let capped = !room.reaches(range.start);
        let plain = !(titles && braced) && always_holds(source, &range, marks, braced);
        if plain && !capped {
            room.pass(&range);
            return None;
        }
        Some(Unsure {
            range,
            marks,
            braced,
            capped: plain,
        })
    });
    spans.collect()
}

/// For each pair whether it holds and whether it stands in a title.
fn read_spans(fixed: &str, map: &EditMap, unsure: &[Unsure]) -> Option<Vec<(bool, bool)>> {
    let spans = Spans::read(fixed)?;
    let read = unsure.iter().map(|own| {
        let place = map.before(own.range.start)..map.before(own.range.end);
        let title = spans.in_title(place.start);
        let holds = if title {
            !own.braced
        } else {
            spans.holds(own, &place)
        };
        (holds, title)
    });
    Some(read.collect())
}

/// [`replaced`], with each span of the two rules in a form that the fixed source reads as that span. `left` takes the
/// starts of the findings that make no span in either form.
pub(super) fn replaced_spans(
    source: &str,
    mut replacements: Replacements,
    left: &mut BTreeSet<usize>,
) -> Option<Replaced> {
    for round in 0.. {
        let result = replaced(source, &replacements)?;
        let (fixed, findings, edits, _) = &result;
        let unsure = unsure_spans(source, findings, &replacements);
        if unsure.is_empty() {
            return Some(result);
        }
        let read = read_spans(fixed, &EditMap::new(edits.clone()), &unsure)?;
        if read.iter().all(|(holds, _)| *holds) {
            return Some(result);
        }
        let tried = |braced: bool| round >= if braced { 2 * SPAN_ROUNDS } else { SPAN_ROUNDS };
        let mut others = unsure.iter().zip(&read).filter(|(own, _)| !own.capped);
        let settled = others.all(|(_, (holds, _))| *holds);
        for (own, (holds, title)) in unsure.iter().zip(read) {
            let Unsure { range, braced, .. } = own;
            if holds && (title || !tried(*braced)) || own.capped && !settled {
                continue;
            }
            let key = (range.start, range.end);
            let kept = replacements
                .get_mut(&key)
                .is_none_or(|found| respell(source, found, range, title));
            if !kept {
                replacements.remove(&key);
                left.insert(range.start);
            }
        }
    }
    None
}
