//! Source ranges for character tokens, including foreign-content CDATA.

use super::super::literal::{literal_piece_at, literal_piece_len, one_character_reference_prefix};
use super::{Built, Current, Id, Located, Sink, ns};

impl Sink {
    /// The located token reaches the text node `id`: its span starts at the first and ends at the last.
    pub(super) fn text(&self, id: Id) {
        self.t.chars_placed.set(true);
        let Some((start, end)) = self.t.text_span() else {
            return;
        };
        let cdata_span = self.cdata_text_span(id, start);
        if let Some(n) = self.nodes.borrow_mut().get_mut(id) {
            if let Some((from, to)) = cdata_span {
                n.span = Some(n.span.map_or((from, to.max(end)), |(s, e)| {
                    (s.min(from), e.max(to).max(end))
                }));
                self.t.char_cursor.set(end);
                return;
            }
            // The tree builder may split a character token between an implied
            // head and body. Locate each literal piece inside that token.
            let first_start = match &n.data {
                Built::Text(value) if n.span.is_none() => {
                    let cursor = self.t.char_cursor.get().clamp(start, end);
                    let raw = self.t.input.get(cursor..end).unwrap_or("");
                    if raw.len() == value.len() {
                        self.t.char_cursor.set(end);
                        n.span = Some((cursor, end));
                        return;
                    }
                    if let Some(prefix_len) = one_character_reference_prefix(raw, value) {
                        self.t.char_cursor.set(cursor + prefix_len);
                        n.span = Some((cursor, end));
                        return;
                    }
                    let piece = literal_piece_len(raw, value)
                        .map(|len| (0, len))
                        .or_else(|| {
                            if value.chars().all(char::is_whitespace) {
                                None
                            } else {
                                literal_piece_at(raw, value)
                            }
                        });
                    if let Some((skip, len)) = piece {
                        self.t.char_cursor.set(cursor + skip + len);
                        cursor + skip
                    } else {
                        cursor
                    }
                }
                _ => start,
            };
            n.span = Some(n.span.map_or((first_start, end), |(s, e)| (s, e.max(end))));
        }
    }

    fn cdata_text_span(&self, id: Id, start: usize) -> Option<(usize, usize)> {
        let span = self
            .t
            .cdata_span
            .get()
            .filter(|&(from, to)| start >= from && start <= to)?;
        let nodes = self.nodes.borrow();
        let parent = nodes.get(id)?.parent.and_then(|id| nodes.get(id))?;
        matches!(&parent.data, Built::Element { name, .. } if name.ns != ns!(html)).then_some(span)
    }
}

impl Located {
    pub(super) fn chars(&self, end: usize, text: Option<&str>) {
        let t = &self.t;
        let start = t.last_end.get().min(end);
        // A character reference may flush when the next `<` chunk is already
        // being tokenized. A literal `<` in that chunk, however, belongs to it.
        let (chunk_start, _, tag_chunk) = t.chunk.get();
        let deferred = t
            .input
            .get(start..chunk_start)
            .is_some_and(|source| source.starts_with('&'));
        // CDATA may be emitted at the start of its chunk without an inner `<`.
        // Its opener still belongs to the text token, so do not clamp its end.
        let cdata = t
            .cdata_span
            .get()
            .is_some_and(|(from, to)| start >= from && start < to);
        let continuation =
            start == chunk_start && !cdata && text.is_some_and(|part| !part.contains('<'));
        let end = if tag_chunk && (deferred || continuation) {
            end.min(chunk_start)
        } else {
            end
        };
        // The tokenizer emits a CR as a line feed before it reads the LF of the pair, which belongs to this token too.
        let bytes = t.input.as_bytes();
        let end = if end > start
            && bytes.get(end - 1) == Some(&b'\r')
            && bytes.get(end) == Some(&b'\n')
        {
            end + 1
        } else {
            end
        };
        t.current.set(Current::Chars(start, end));
        t.char_cursor.set(start);
        t.last_end.set(end);
        let (chunk_start, _, lt) = t.chunk.get();
        let in_cdata = t
            .cdata_span
            .get()
            .is_some_and(|(from, to)| chunk_start >= from && chunk_start < to);
        t.tag_start
            .set((lt && !in_cdata && !t.chunk_spoiled.get()).then_some(chunk_start));
    }
}
