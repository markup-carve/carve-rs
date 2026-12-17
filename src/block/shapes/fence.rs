//! Code fence opening run and its source-backed info string.

use super::{Cursor, fence_run, further_start, skip_glued, title_and_label};

/// The parts of a code fence info string (C2-B-117).
#[derive(Debug, Clone, Default)]
pub struct FenceInfo {
    /// Source offset just after the opening run, before removing any body prefixes.
    pub info_start: usize,
    pub language: Option<String>,
    pub raw: Option<String>,
    pub title: Option<(usize, usize)>,
    pub label: Option<String>,
    /// C2-B-122: further words after the opener's parts, which it does not read.
    pub further: Option<usize>,
    pub glued: Option<(usize, usize)>,
}

/// A code fence opener: the run length and the info (C2-B-108, C2-B-118).
#[must_use]
pub fn code_fence_opener(c: &Cursor<'_>) -> Option<(usize, FenceInfo)> {
    let n = fence_run(c, b'`');
    if n < 3 {
        return None;
    }
    let info = c.rest().get(n..)?;
    if info.contains('`') {
        return None;
    }
    Some((n, fence_info(info, c.offset() + n)))
}

fn is_lang_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'#' | b'+' | b'-' | b'.' | b'/' | b'_')
}

fn is_raw_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')
}

fn fence_info(info: &str, base: usize) -> FenceInfo {
    let mut fi = FenceInfo {
        info_start: base,
        ..FenceInfo::default()
    };
    // C2-B-122: a second space behind the run leaves no language; what follows is further words.
    if info.starts_with("  ") {
        fi.further = further_start(info, 1, base);
        return fi;
    }
    let b = info.as_bytes();
    let mut i = 0;
    if b.first() == Some(&b' ') {
        i = 1;
    }
    if b.get(i) == Some(&b'=') {
        let n = b
            .get(i + 1..)
            .map_or(0, |r| r.iter().take_while(|&&x| is_raw_char(x)).count());
        if n > 0 && b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            fi.raw = info.get(i + 1..i + 1 + n).map(String::from);
            let end = skip_glued(info, i + 1 + n, base, &mut fi.glued);
            // C2-B-122: a glued raw attribute is reported only by C2-B-105.
            if fi.glued.is_none() {
                fi.further = further_start(info, end, base);
            }
            return fi;
        }
    }
    let n = b
        .get(i..)
        .map_or(0, |r| r.iter().take_while(|&&x| is_lang_char(x)).count());
    if n > 0 {
        fi.language = info.get(i..i + n).map(String::from);
        i += n;
    }
    // C2-B-105: a brace block after the language is further words (C2-B-122).
    i = skip_glued(info, i, base, &mut fi.glued);
    let end = title_and_label(info, i, base, n == 0, &mut fi.title, &mut fi.label);
    fi.further = if info.starts_with('\t') {
        Some(base)
    } else {
        further_start(info, end, base)
    };
    fi
}
