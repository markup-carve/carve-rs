//! Code fence opening run and its source-backed info string.

use super::{
    AttrBlock, Cursor, fence_run, further_start, parse_glued, skip_glued, title_and_label,
};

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
    pub attrs: Option<AttrBlock>,
    pub attrs_start: Option<usize>,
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
    let end = title_and_label(info, i, base, n == 0, &mut fi.title, &mut fi.label);
    if let Some((attrs, start)) = terminal_attrs(info, end, base) {
        fi.attrs = Some(attrs);
        fi.attrs_start = Some(start);
        return fi;
    }
    fi.further = if info.starts_with('\t') {
        Some(base)
    } else {
        further_start(info, end, base)
    };
    fi
}

/// C2-B-254: only spaces separate parts. Tabs may follow the complete run.
pub(super) fn terminal_attrs(text: &str, at: usize, base: usize) -> Option<(AttrBlock, usize)> {
    let tail = text.get(at..)?.trim_start_matches(' ');
    if !tail.starts_with('{') {
        return None;
    }
    let (attrs, end) = parse_glued(tail, 0).filter(|(attrs, _)| !attrs.empty)?;
    crate::chars::is_blank_line(tail.get(end..)?).then_some((attrs, base + text.len() - tail.len()))
}

/// What a div opener holds (C2-B-119).
#[derive(Debug, Clone, Default)]
pub struct DivInfo {
    pub name: Option<String>,
    pub sigil: Option<char>,
    pub title: Option<(usize, usize)>,
    pub label: Option<String>,
    pub attrs: Option<AttrBlock>,
    /// C2-B-122: further words after the opener's parts.
    pub further: Option<usize>,
    pub attrs_start: Option<usize>,
}

impl DivInfo {
    /// A div opener with no name and no sigil (C2-B-119).
    #[must_use]
    pub fn is_anonymous(&self) -> bool {
        self.name.is_none() && self.sigil.is_none()
    }
}

/// A div opener or a bare colon run (C2-B-119, C2-B-125, C2-B-196).
#[must_use]
pub fn div_opener(c: &Cursor<'_>) -> Option<(usize, DivInfo)> {
    let n = fence_run(c, b':');
    if n < 3 {
        return None;
    }
    let rest = c.rest().get(n..)?;
    let base = c.offset() + n;
    let mut info = DivInfo::default();
    if crate::chars::is_blank_line(rest) {
        return Some((n, info));
    }
    let b = rest.as_bytes();
    let sp = b.iter().take_while(|&&x| x == b' ').count();
    let i = sp;
    if sp == 0
        && !b
            .first()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
    {
        return None;
    }
    let name_len = b.get(i..).map_or(0, |r| {
        r.iter()
            .take_while(|&&x| x.is_ascii_alphanumeric() || x == b'_' || x == b'-')
            .count()
    });
    let end = if name_len > 0 {
        info.name = rest.get(i..i + name_len).map(String::from);
        title_and_label(
            rest,
            i + name_len,
            base,
            false,
            &mut info.title,
            &mut info.label,
        )
    } else if let Some(&s @ (b'>' | b'\\' | b'|')) = b.get(i) {
        info.sigil = Some(char::from(s));
        i + 1
    } else {
        title_and_label(rest, 0, base, false, &mut info.title, &mut info.label)
    };
    if info.sigil.is_none()
        && let Some((attrs, start)) = terminal_attrs(rest, end, base)
    {
        info.attrs = Some(attrs);
        info.attrs_start = Some(start);
    } else {
        info.further = further_start(rest, end, base);
    }
    Some((n, info))
}

impl FenceInfo {
    pub(crate) fn table(head: &str) -> Self {
        fence_info(head.trim_start_matches('`'), 0)
    }

    pub(crate) fn table_format(&self) -> &'static str {
        if self.language.as_deref() == Some("tsv") {
            "tsv"
        } else {
            "csv"
        }
    }

    /// C2-L-057: whether the attribute lines give `header-rows` a valid count (C2-B-210).
    pub(crate) fn declares_header_rows(&self, text: &str) -> bool {
        if let Some(value) = self.attrs.as_ref().and_then(|a| a.attrs.get("header-rows")) {
            return !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit());
        }
        if !text.contains("header-rows") {
            return false;
        }
        let mut block = crate::attr::AttrBlock::default();
        for line in text.lines() {
            if let Some((parsed, _)) = line
                .find('{')
                .filter(|&at| line.get(..at).is_some_and(|p| !p.contains("%%")))
                .and_then(|at| crate::attr::parse_glued(line, at))
            {
                block.merge(parsed);
            }
        }
        block
            .attrs
            .get("header-rows")
            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
    }
}
