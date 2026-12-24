//! C2-M-041: a `style` read as declarations, shared by the readings that take
//! facts out of a `style` (C2-M-040, C2-M-121).

pub(crate) struct Declaration {
    /// The property name, trimmed and in ASCII lower case.
    pub name: String,
    /// The value, trimmed, without its important mark, in ASCII lower case.
    pub value: String,
    pub important: bool,
    /// The piece as written, trimmed.
    pub text: String,
}

/// C2-M-041: the `style` split at each `;`, an empty piece skipped.
pub(crate) fn declarations(style: &str) -> Vec<Declaration> {
    style.split(';').filter_map(Declaration::read).collect()
}

impl Declaration {
    /// One piece of a `style`; an empty piece gives `None`.
    pub(crate) fn read(part: &str) -> Option<Self> {
        Self::read_bare(part, part)
    }

    /// C2-M-122: a piece as written, compared by its text without comments.
    pub(super) fn read_bare(text: &str, bare: &str) -> Option<Self> {
        let text = text.trim_matches(css_space);
        if text.is_empty() {
            return None;
        }
        let (name, raw) = bare.split_once(':').unwrap_or(("", ""));
        let raw = raw.trim_matches(css_space);
        let lower = raw.to_ascii_lowercase();
        let mark = lower
            .rfind('!')
            .filter(|&at| lower[at + 1..].trim_matches(css_space) == "important");
        let value = raw
            .get(..mark.unwrap_or(raw.len()))
            .unwrap_or(raw)
            .trim_matches(css_space)
            .to_ascii_lowercase();
        Some(Self {
            name: name.trim_matches(css_space).to_ascii_lowercase(),
            value,
            important: mark.is_some(),
            text: text.to_string(),
        })
    }
}

/// C2-M-041: the declaration of `property` that applies is the last one marked
/// important, or else the last one.
pub(crate) fn applying<'a>(all: &'a [Declaration], property: &str) -> Option<&'a Declaration> {
    let mut last = None;
    let mut important = None;
    for d in all.iter().filter(|d| d.name == property) {
        if d.important {
            important = Some(d);
        } else {
            last = Some(d);
        }
    }
    important.or(last)
}

pub(crate) fn css_space(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\x0c' | '\r' | ' ')
}

/// C2-M-040: what a table cell's `style` gives.
pub(crate) struct CellStyle {
    pub align: Option<&'static str>,
    pub valign: Option<&'static str>,
    /// The declarations left, joined by `; `; `None` when none is left.
    pub rest: Option<String>,
}

/// C2-M-040: each axis whose applying declaration holds a value of its set
/// gives the alignment, and every declaration of its property is taken out.
/// A `style` that gives neither axis gives `None` and stays as written.
pub(crate) fn cell_style(
    style: &str,
    aligns: &[&'static str],
    valigns: &[&'static str],
) -> Option<CellStyle> {
    let all = declarations(style);
    let axis = |property: &str, set: &[&'static str]| {
        let value = &applying(&all, property)?.value;
        set.iter().copied().find(|v| v == value)
    };
    let align = axis("text-align", aligns);
    let valign = axis("vertical-align", valigns);
    if align.is_none() && valign.is_none() {
        return None;
    }
    let kept: Vec<&str> = all
        .iter()
        .filter(|d| {
            !(align.is_some() && d.name == "text-align"
                || valign.is_some() && d.name == "vertical-align")
        })
        .map(|d| d.text.as_str())
        .collect();
    Some(CellStyle {
        align,
        valign,
        rest: (!kept.is_empty()).then(|| kept.join("; ")),
    })
}
