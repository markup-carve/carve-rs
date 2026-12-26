//! Feeds the tokenizer one chunk per `<`, so that each token's end can be read from what is left of its chunk.

use super::super::wide_tags::{WideTag, next_tag};
use super::{Located, Tracker};
use html5ever::TokenizerResult;
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{Token, TokenSink, Tokenizer};

const BOM: char = '\u{feff}';

fn feed(tok: &Tokenizer<Located>, t: &Tracker, chunk: StrTendril) {
    t.queue.push_back(chunk);
    // It also stops behind a script and behind a `<meta>` that names an encoding.
    while !matches!(tok.feed(&t.queue), TokenizerResult::Done) {}
}

/// The tag that starts at `at`, if it has many attributes.
fn wide_tag(input: &str, at: usize, tok: &Tokenizer<Located>, t: &Tracker) -> Option<WideTag> {
    // No markup is open in front of `at`, at most an unfinished character reference. So a `<` there starts a tag.
    let is_open = input
        .get(t.last_end.get()..at)
        .is_none_or(|rest| rest.contains('<'));
    (!is_open && !tok.sink.joiner.in_raw_text())
        .then(|| WideTag::read(input.get(at..).unwrap_or("")))
        .flatten()
}

/// Whether the `<` at `at` belongs to a CDATA section, which starts here or before.
fn in_cdata(input: &str, at: usize, tok: &Tokenizer<Located>, t: &Tracker) -> bool {
    if t.cdata_span.get().is_some_and(|(_, end)| at >= end) {
        t.cdata_span.set(None);
    }
    let rest = input.get(at..).unwrap_or("");
    if t.cdata_span.get().is_none()
        && t.tag_start.get().is_none()
        && tok
            .sink
            .tb
            .adjusted_current_node_present_but_not_in_html_namespace()
        && rest.starts_with("<![CDATA[")
    {
        let end = rest.find("]]>").map_or(input.len(), |close| at + close + 3);
        t.cdata_span.set(Some((at, end)));
    }
    t.cdata_span
        .get()
        .is_some_and(|(from, to)| at >= from && at < to)
}

/// Feeds all parts but the last of a tag with many attributes. Gives where the last one starts and the tag ends.
fn feed_parts(
    input: &str,
    at: usize,
    tok: &Tokenizer<Located>,
    t: &Tracker,
) -> Option<(usize, usize)> {
    let tag = wide_tag(input, at, tok, t)?;
    // Behind a `&lt;` that is not a token yet, a later `<` in the tag counts as its start. So it is read as it is.
    if t.last_end.get() < at && next_tag(input, at + 1) < at + tag.end {
        return None;
    }
    tok.sink.joiner.expect_more(true);
    for part in tag.parts(input.get(at..).unwrap_or("")) {
        // Text that was left in front of the tag becomes a token now, and ends at `at`.
        t.chunk.set((at, at + part.len(), true));
        feed(tok, t, part);
    }
    if tag.has_error {
        let error = Token::ParseError("Unexpected character in tag".into());
        let _ = tok.sink.process_token(error, 0);
    }
    tok.sink.joiner.expect_more(false);
    Some((at + tag.last, at + tag.end))
}

pub(super) fn run(input: &str, tok: &Tokenizer<Located>, t: &Tracker) {
    // One shared buffer: each chunk is a view of it, not a copy.
    let whole = StrTendril::from_slice(input);
    let mut check = tok.sink.limit;
    let mut at = if input.starts_with(BOM) {
        BOM.len_utf8()
    } else {
        0
    };
    while at < input.len() {
        let mut next = next_tag(input, at + 1);
        let lt = input.as_bytes().get(at) == Some(&b'<');
        let is_tag = !in_cdata(input, at, tok, t) && lt;
        t.chunk.set((at, next, lt));
        t.chunk_spoiled.set(false);
        if is_tag && t.tag_start.get().is_none() {
            t.tag_start.set(Some(at));
        }
        let mut from = at;
        if is_tag && let Some((last, end)) = feed_parts(input, at, tok, t) {
            from = last;
            next = next_tag(input, end);
            t.chunk.set((at, next, lt));
        }
        let chunk = match (u32::try_from(from), u32::try_from(next - from)) {
            (Ok(from), Ok(len)) => whole.subtendril(from, len),
            _ => StrTendril::from_slice(input.get(from..next).unwrap_or("")),
        };
        feed(tok, t, chunk);
        at = next;
        if tok.sink.ends_at(&mut check, input.get(at..).unwrap_or("")) {
            return;
        }
    }
    tok.end();
}
