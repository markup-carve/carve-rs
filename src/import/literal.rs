//! Where the literal bytes of a decoded text value lie in the HTML source.

pub(crate) fn literal_piece_len(raw: &str, value: &str) -> Option<usize> {
    if raw.starts_with(value) {
        return Some(value.len());
    }
    let mut consumed = 0;
    for ch in value.chars() {
        let rest = raw.get(consumed..)?;
        consumed += if ch == '\n' && rest.starts_with("\r\n") {
            2
        } else if (ch == '\n' && rest.starts_with('\r'))
            || (ch == '\u{fffd}' && rest.starts_with('\0'))
        {
            1
        } else if rest.starts_with(ch) {
            ch.len_utf8()
        } else {
            return None;
        };
    }
    Some(consumed)
}

pub(crate) fn literal_piece_at(raw: &str, value: &str) -> Option<(usize, usize)> {
    let mut reference_end = 0;
    raw.char_indices().find_map(|(skip, ch)| {
        if skip < reference_end {
            return None;
        }
        let piece = literal_piece_len(raw.get(skip..)?, value).map(|len| (skip, len));
        if ch == '&' {
            reference_end = character_reference_end(raw, skip).unwrap_or(0);
        }
        piece
    })
}

fn character_reference_end(raw: &str, start: usize) -> Option<usize> {
    let tail = raw.get(start + 1..)?;
    for (offset, ch) in tail.char_indices().take(65) {
        if ch == ';' {
            return (offset > 0).then_some(start + offset + 2);
        }
        if !ch.is_ascii_alphanumeric() && ch != '#' {
            return None;
        }
    }
    None
}

pub(crate) fn one_character_reference_prefix(raw: &str, value: &str) -> Option<usize> {
    let end = character_reference_end(raw, 0)?;
    let name = raw.get(1..end)?;
    let &(first, second) = html5ever::data::NAMED_ENTITIES.get(name)?;
    if second != 0
        || value.chars().count() != 1
        || char::from_u32(first)? != value.chars().next()?
    {
        return None;
    }
    Some(end)
}
