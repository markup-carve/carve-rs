const fn cmark_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')
}

fn is_space(c: char) -> bool {
    c.is_ascii() && cmark_space(c as u8)
}

fn spaces_at(b: &[u8], at: usize) -> usize {
    b.get(at..).map_or(0, |rest| {
        rest.iter().take_while(|&&c| cmark_space(c)).count()
    })
}

/// Comrak trims the edges of a destination; micromark keeps the spaces of
/// `[x](< >)`, which the 0.1 importer writes as `%20`. `start..=end` is the
/// source comrak reports for one inline link or image (for a title on a later
/// line it ends with the first line); returns `url` with the trimmed edges back.
pub(super) fn untrimmed(text: &str, start: usize, end: usize, url: &str) -> Option<String> {
    let mut from = start;
    while let Some(at) = text.get(from..=end)?.find("](") {
        from += at + 2;
        if let Some((lt, gt)) = angle_destination(text.as_bytes(), from, end) {
            return padded(text.get(lt + 1..gt)?, url);
        }
    }
    None
}

/// The `<` and `>` of the angle destination opened after the `](` at `opener`,
/// when its link closes where comrak says it does.
fn angle_destination(b: &[u8], opener: usize, end: usize) -> Option<(usize, usize)> {
    let lt = opener + spaces_at(b, opener);
    if b.get(lt) != Some(&b'<') {
        return None;
    }
    let gt = angle_close(b, lt + 1)?;
    let close = link_close(b, gt + 1)?;
    // Comrak ends a link with a title on a later line at its first line.
    let cut = close > end && b.get(end + 1) == Some(&b'\n') && gt <= end;
    (close == end || cut).then_some((lt, gt))
}

/// `url` with the edges comrak trimmed off `content` put back.
fn padded(content: &str, url: &str) -> Option<String> {
    let core = content.trim_matches(is_space);
    if core.len() == content.len() || url.is_empty() != core.is_empty() {
        return None;
    }
    if core.is_empty() {
        return Some(content.to_owned());
    }
    let lead = content.len() - content.trim_start_matches(is_space).len();
    let tail = content.get(lead + core.len()..)?;
    Some(format!("{}{url}{tail}", content.get(..lead)?))
}

fn angle_close(b: &[u8], mut at: usize) -> Option<usize> {
    loop {
        match b.get(at)? {
            b'\\' => at += 2,
            b'>' => return Some(at),
            b'<' | b'\n' | b'\r' => return None,
            _ => at += 1,
        }
    }
}

/// The closing `)` after an angle destination: whitespace, an optional title
/// after whitespace, whitespace.
fn link_close(b: &[u8], at: usize) -> Option<usize> {
    let spaces = spaces_at(b, at);
    let at = at + spaces;
    let closer = match b.get(at)? {
        b')' => return Some(at),
        b'"' => b'"',
        b'\'' => b'\'',
        b'(' => b')',
        _ => return None,
    };
    if spaces == 0 {
        return None;
    }
    let after = title_close(b, at + 1, closer)? + 1;
    let at = after + spaces_at(b, after);
    (b.get(at) == Some(&b')')).then_some(at)
}

fn title_close(b: &[u8], mut at: usize, closer: u8) -> Option<usize> {
    loop {
        match b.get(at)? {
            b'\\' => at += 2,
            &c if c == closer => return Some(at),
            b'(' if closer == b')' => return None,
            _ => at += 1,
        }
    }
}

/// The source offset of `logical`, an offset comrak reports inside a table
/// cell that starts at `cell`: comrak reads each `\|` there as one byte.
pub(super) fn cell_offset(text: &str, cell: usize, logical: usize) -> usize {
    let b = text.as_bytes();
    let (mut raw, mut at) = (cell, cell);
    while at < logical {
        raw += if b.get(raw) == Some(&b'\\') && b.get(raw + 1) == Some(&b'|') {
            2
        } else {
            1
        };
        at += 1;
    }
    raw
}
