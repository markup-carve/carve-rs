//! The punctuation scan over one run of adjacent text nodes (C2-T-061).

use crate::api::extensions::QuoteCharacters;
use crate::chars::{is_flank_space, is_word, js_space};
use crate::tables::QUOTE_OPENS_AFTER_CHARS;

/// What a quote sees before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Previous {
    /// The start of the slot, which reads as white space.
    Start,
    /// A character of prose, or the space a break or no-break space stands for.
    Char(char),
    /// A closed node, which closes a quote and is no word character (C2-I-104).
    Node,
}

/// The quote state carried along the text of one slot.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    pub previous: Previous,
    /// The node or glyph just before was an opening quote.
    pub converted_opener: bool,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            previous: Previous::Start,
            converted_opener: false,
        }
    }
}

impl Context {
    fn after_text(&mut self, text: &str) {
        if let Some(last) = text.chars().next_back() {
            self.previous = Previous::Char(last);
            self.converted_opener = false;
        }
    }

    fn opens(self) -> bool {
        self.converted_opener
            || match self.previous {
                Previous::Start => true,
                Previous::Node => false,
                Previous::Char(c) => is_flank_space(c) || QUOTE_OPENS_AFTER_CHARS.contains(c),
            }
    }

    fn word_before(self) -> bool {
        matches!(self.previous, Previous::Char(c) if is_word(c))
    }
}

/// The text of a run with its node boundaries moved through the replacements.
pub(super) struct Rewritten {
    pub text: String,
    /// The output offset of each source boundary; a boundary inside a replaced run moves to its end.
    pub cuts: Vec<usize>,
}

/// Replaces quotes, hyphen runs and dot runs in `text`, outside URL tokens.
pub(super) fn rewrite(
    text: &str,
    cuts: &[usize],
    quotes: &QuoteCharacters,
    context: &mut Context,
    following: Option<char>,
) -> Rewritten {
    let mut scan = Scan {
        text,
        urls: url_ranges(text),
        url_at: 0,
        cuts,
        cut_at: 0,
        out: Rewritten {
            text: String::with_capacity(text.len() + 8),
            cuts: Vec::with_capacity(cuts.len()),
        },
    };
    let mut end = 0;
    while let Some((start, len)) = next_token(text, end) {
        scan.copy(end, start, context);
        end = start + len;
        let next = text[end..].chars().next().or(following);
        scan.replace(start, end, quotes, context, next);
    }
    scan.copy(end, text.len(), context);
    scan.out
}

struct Scan<'t> {
    text: &'t str,
    urls: Vec<(usize, usize)>,
    url_at: usize,
    cuts: &'t [usize],
    cut_at: usize,
    out: Rewritten,
}

impl Scan<'_> {
    fn map_cuts(&mut self, source: (usize, usize), output: usize, replaced: Option<usize>) {
        while let Some(&cut) = self.cuts.get(self.cut_at) {
            if cut > source.1 {
                break;
            }
            let at = match replaced {
                Some(end) if cut > source.0 => end,
                _ => output + cut - source.0,
            };
            self.out.cuts.push(at);
            self.cut_at += 1;
        }
    }

    fn copy(&mut self, from: usize, to: usize, context: &mut Context) {
        let between = &self.text[from..to];
        self.map_cuts((from, to), self.out.text.len(), None);
        self.out.text.push_str(between);
        context.after_text(between);
    }

    fn replace(
        &mut self,
        start: usize,
        end: usize,
        quotes: &QuoteCharacters,
        context: &mut Context,
        next: Option<char>,
    ) {
        let token = &self.text[start..end];
        let kept = self.protected_prefix(start, token.len());
        let output = self.out.text.len();
        let mut opened = false;
        if kept == token.len() {
            self.out.text.push_str(token);
        } else if let Some(mark) = quote_mark(token) {
            let (glyph, opens) = quote_glyph(mark, *context, next, quotes);
            self.out.text.push_str(glyph);
            opened = opens;
        } else {
            self.out.text.push_str(&token[..kept]);
            push_run(&mut self.out.text, &token[kept..]);
        }
        let output_end = self.out.text.len();
        self.map_cuts((start, end), output, Some(output_end));
        context.after_text(&self.out.text[output..]);
        context.converted_opener = opened;
    }

    /// How much of the token at `start` lies inside a URL token.
    fn protected_prefix(&mut self, start: usize, len: usize) -> usize {
        while self
            .urls
            .get(self.url_at)
            .is_some_and(|&(_, end)| end <= start)
        {
            self.url_at += 1;
        }
        match self.urls.get(self.url_at) {
            Some(&(from, end)) if from <= start && start < end => len.min(end - start),
            _ => 0,
        }
    }
}

fn quote_mark(token: &str) -> Option<char> {
    match token {
        "\"" => Some('"'),
        "'" => Some('\''),
        _ => None,
    }
}

/// C2-I-104 and C2-I-105: the glyph of a straight quote, and whether it opens.
fn quote_glyph(
    mark: char,
    context: Context,
    next: Option<char>,
    quotes: &QuoteCharacters,
) -> (&'static str, bool) {
    let after_word = next.is_some_and(is_word);
    if mark == '\''
        && (next.is_some_and(|c| c.is_ascii_digit()) || context.word_before() && after_word)
    {
        return ("\u{2019}", false);
    }
    let opens = context.opens();
    let [open_double, close_double, open_single, close_single] = *quotes;
    let glyph = match (mark == '"', opens) {
        (true, true) => open_double,
        (true, false) => close_double,
        (false, true) => open_single,
        (false, false) => close_single,
    };
    (glyph, opens)
}

/// C2-I-111 and C2-I-114: a hyphen run of two or more, or a dot run of three or more.
fn push_run(out: &mut String, run: &str) {
    if run.starts_with('-') {
        push_dashes(out, run.len());
        return;
    }
    for _ in 0..run.len() / 3 {
        out.push('\u{2026}');
    }
    for _ in 0..run.len() % 3 {
        out.push('.');
    }
}

/// Em dashes for runs of three, en dashes for runs of two, an em dash first otherwise.
fn push_dashes(out: &mut String, mut len: usize) {
    while len > 1 && !len.is_multiple_of(3) && !len.is_multiple_of(2) {
        out.push('\u{2014}');
        len -= 3;
    }
    let (glyph, width) = if len.is_multiple_of(3) {
        ('\u{2014}', 3)
    } else {
        ('\u{2013}', 2)
    };
    for _ in 0..len / width {
        out.push(glyph);
    }
}

/// The next quote, hyphen run of two or more, or dot run of three or more at or after `from`.
fn next_token(text: &str, from: usize) -> Option<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut at = from;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'"' | b'\'' => return Some((at, 1)),
            mark @ (b'-' | b'.') => {
                let run = bytes
                    .get(at..)
                    .unwrap_or_default()
                    .iter()
                    .take_while(|&&b| b == mark)
                    .count();
                if run >= if mark == b'-' { 2 } else { 3 } {
                    return Some((at, run));
                }
                at += run;
            }
            _ => at += 1,
        }
    }
    None
}

const URL_PREFIXES: [&str; 3] = ["https://", "http://", "www."];

/// The URL tokens of `text`: `http://`, `https://` or `www.` after no word character or `_`,
/// through the next white space, straight quote or angle bracket. An apostrophe before a word
/// character stays inside. A closing three-dot run is left out unless the URL has `?` or `#`.
fn url_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut previous: Option<char> = None;
    let mut at = 0;
    while let Some(c) = text[at..].chars().next() {
        if let Some(end) = url_at(text, at, previous) {
            let token = &text[at..end];
            let keep = if !token.contains(['?', '#']) && token.ends_with("...") {
                end - 3
            } else {
                end
            };
            ranges.push((at, keep));
            previous = text[..end].chars().next_back();
            at = end;
            continue;
        }
        previous = Some(c);
        at += c.len_utf8();
    }
    ranges
}

fn url_at(text: &str, at: usize, previous: Option<char>) -> Option<usize> {
    if previous.is_some_and(|c| is_word(c) || c == '_') {
        return None;
    }
    let rest = &text[at..];
    let prefix = URL_PREFIXES.iter().find(|p| rest.starts_with(**p))?;
    let mut end = at + prefix.len();
    let body = url_chars(&text[end..]);
    if body == 0 {
        return None;
    }
    end += body;
    while text[end..].starts_with('\'') && text[end + 1..].chars().next().is_some_and(is_word) {
        end += 1 + url_chars(&text[end + 1..]);
    }
    Some(end)
}

fn url_chars(text: &str) -> usize {
    text.find(|c: char| js_space(c) || matches!(c, '"' | '\'' | '<' | '>'))
        .unwrap_or(text.len())
}
