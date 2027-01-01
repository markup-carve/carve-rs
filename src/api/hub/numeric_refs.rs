//! Keep valid numeric references that the pinned Comrak decoder rejects.
//! The replacement has the same source width, so Comrak's positions still
//! identify the authored text. Restore it after Comrak writes HTML.

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;

struct Reference {
    start: usize,
    end: usize,
    point: u32,
    radix: u32,
    digits: usize,
    upper: bool,
}

impl Reference {
    fn at(source: &str, start: usize) -> Option<Self> {
        let rest = source.get(start + 2..)?;
        let (radix, digits_start) = if rest.starts_with(['x', 'X']) {
            (16, start + 3)
        } else {
            (10, start + 2)
        };
        let digits = source
            .get(digits_start..)?
            .bytes()
            .take_while(|byte| match radix {
                16 => byte.is_ascii_hexdigit(),
                _ => byte.is_ascii_digit(),
            })
            .count();
        if !(if radix == 16 { 1..=6 } else { 1..=7 }).contains(&digits)
            || source.as_bytes().get(digits_start + digits) != Some(&b';')
        {
            return None;
        }
        let spelled = source.get(digits_start..digits_start + digits)?;
        Some(Self {
            start,
            end: digits_start + digits + 1,
            point: u32::from_str_radix(spelled, radix).ok()?,
            radix,
            digits,
            upper: spelled.bytes().any(|byte| byte.is_ascii_uppercase()),
        })
    }

    fn write_substitute(&self, source: &str, point: u32, output: &mut String) {
        let prefix = source
            .get(self.start..self.end - self.digits - 1)
            .unwrap_or_default();
        output.push_str(prefix);
        match (self.radix, self.upper) {
            (16, true) => {
                let _ = write!(output, "{point:0width$X}", width = self.digits);
            }
            (16, false) => {
                let _ = write!(output, "{point:0width$x}", width = self.digits);
            }
            _ => {
                let _ = write!(output, "{point:0width$}", width = self.digits);
            }
        }
        output.push(';');
    }
}

/// Comrak 0.55 includes U+E000 in its surrogate rejection range. Replace its
/// reference with one to a fresh, valid BMP scalar of the same spelled width.
pub(super) struct Repair {
    source: String,
    marker: char,
    spellings: BTreeMap<String, String>,
    percent_from: String,
    percent_to: String,
    percent_from_lower: String,
    percent_to_lower: String,
}

impl Repair {
    pub(super) fn new(source: &str) -> Option<Self> {
        if !source.contains("&#") {
            return None;
        }
        let references: Vec<_> = source
            .match_indices("&#")
            .filter_map(|(start, _)| Reference::at(source, start))
            .collect();
        if !references.iter().any(|reference| reference.point == 0xE000) {
            return None;
        }
        let affected: Vec<_> = references
            .iter()
            .filter(|reference| reference.point == 0xE000)
            .collect();
        let marker = if simple_marker_is_safe(source, affected.len()) {
            '\u{E001}'
        } else {
            let decoded = decoded_source(source);
            let forbidden = forbidden_markers(&decoded);
            (0xE001..=0xF8FF)
                .chain(0x2710..=0xD7FF)
                .chain(0xF900..=0xFDCF)
                .chain(0xFDF0..=0xFFFC)
                .filter_map(char::from_u32)
                .find(|&ch| !forbidden.contains(&u32::from(ch)))?
        };
        let mut output = String::with_capacity(source.len());
        let mut spellings = BTreeMap::new();
        let mut cursor = 0;
        for reference in affected {
            output.push_str(&source[cursor..reference.start]);
            let original = &source[reference.start..reference.end];
            let at = output.len();
            reference.write_substitute(source, u32::from(marker), &mut output);
            let substitute = output.get(at + 1..).unwrap_or_default();
            if !spellings.contains_key(substitute) {
                spellings.insert(substitute.to_owned(), original[1..].to_owned());
            }
            cursor = reference.end;
        }
        output.push_str(&source[cursor..]);
        let percent_from = percent_encoded(marker);
        let percent_to = percent_encoded('\u{E000}');
        Some(Self {
            source: output,
            marker,
            spellings,
            percent_from_lower: percent_from.to_lowercase(),
            percent_to_lower: percent_to.to_lowercase(),
            percent_from,
            percent_to,
        })
    }

    pub(super) fn source(&self) -> &str {
        &self.source
    }

    pub(super) fn restore_text(&self, text: &str) -> Option<String> {
        let has_hash = text.contains('#');
        let has_marker = text.contains(self.marker);
        let has_percent = text.contains('%');
        if !has_hash && !has_marker && !has_percent {
            return None;
        }
        let mut output = None;
        if has_hash {
            for (replacement, authored) in &self.spellings {
                let current = output.as_deref().unwrap_or(text);
                if current.contains(replacement) {
                    output = Some(current.replace(replacement, authored));
                }
                let shortened = replacement.trim_end_matches(';');
                let current = output.as_deref().unwrap_or(text);
                if current.contains(shortened) {
                    output = Some(current.replace(shortened, authored.trim_end_matches(';')));
                }
            }
        }
        if has_marker {
            let current = output.as_deref().unwrap_or(text);
            output = Some(current.replace(self.marker, "\u{E000}"));
        }
        if has_percent {
            let current = output.as_deref().unwrap_or(text);
            if current.contains(&self.percent_from) {
                output = Some(current.replace(&self.percent_from, &self.percent_to));
            }
            let current = output.as_deref().unwrap_or(text);
            if current.contains(&self.percent_from_lower) {
                output = Some(current.replace(&self.percent_from_lower, &self.percent_to_lower));
            }
        }
        output
    }
}

/// With no other `&`, only the affected references can decode into new text.
/// The candidate is safe when none of its scalar, numeric-tail, or percent
/// spellings occur literally in the source.
fn simple_marker_is_safe(source: &str, affected: usize) -> bool {
    source.matches('&').count() == affected
        && !source.contains('\u{E001}')
        && !source.contains("E001")
        && !source.contains("e001")
        && !source.contains("57345")
        && !source.contains('%')
}

/// A one-pass view of text Comrak can make by decoding entities. It keeps
/// marker-like strings assembled from multiple references out of the marker
/// choice as well as strings already literal in the source.
pub(super) fn decoded_source(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut cursor = 0;
    for (at, _) in source.match_indices('&') {
        if at < cursor {
            continue;
        }
        output.push_str(&source[cursor..at]);
        if let Some((value, end)) = character_reference(source, at) {
            output.push_str(&value);
            cursor = end;
        } else {
            output.push('&');
            cursor = at + 1;
        }
    }
    output.push_str(&source[cursor..]);
    output
}

/// The first of `candidates` that `source` neither holds nor spells as a character reference, so that it can stand in
/// for another character while comrak reads.
pub(super) fn unheld(source: &str, candidates: impl IntoIterator<Item = char>) -> Option<char> {
    let decoded = source.contains('&').then(|| decoded_source(source));
    let text = decoded.as_deref().unwrap_or(source);
    let held: HashSet<char> = text.chars().filter(|ch| !ch.is_ascii()).collect();
    candidates.into_iter().find(|key| !held.contains(key))
}

/// The text of the `CommonMark` character reference at the `&` at `at`, and its end.
pub(in crate::api) fn character_reference(source: &str, at: usize) -> Option<(String, usize)> {
    if let Some(reference) = numeric_at(source, at) {
        let ch = char::from_u32(reference.point)
            .filter(|&ch| ch != '\0')
            .unwrap_or('\u{FFFD}');
        return Some((ch.to_string(), reference.end));
    }
    let tail = source.get(at..)?;
    let end = tail.bytes().take(34).position(|byte| byte == b';')? + 1;
    let value = named_reference(tail.get(..end)?)?;
    Some((value.to_owned(), at + end))
}

fn numeric_at(source: &str, at: usize) -> Option<Reference> {
    source.get(at..)?.starts_with("&#").then_some(())?;
    Reference::at(source, at)
}

/// `ENTITIES` is sorted by name without regard to case.
fn named_reference(entity: &str) -> Option<&'static str> {
    let first = entities::ENTITIES
        .partition_point(|entry| folded_name(entry.entity).lt(folded_name(entity)));
    entities::ENTITIES
        .get(first..)?
        .iter()
        .take_while(|entry| folded_name(entry.entity).eq(folded_name(entity)))
        .find(|entry| entry.entity == entity)
        .map(|entry| entry.characters)
}

fn folded_name(entity: &str) -> impl Iterator<Item = u8> {
    entity
        .trim_end_matches(';')
        .bytes()
        .map(|byte| byte.to_ascii_lowercase())
}

/// A marker is unavailable if one decoding pass can make the scalar itself,
/// a numeric-reference tail we later restore, or its UTF-8 URL spelling.
fn forbidden_markers(decoded: &str) -> HashSet<u32> {
    let mut forbidden = HashSet::new();
    forbidden.extend(decoded.chars().map(u32::from));
    for (at, _) in decoded.match_indices('#') {
        forbid_numeric_prefixes(decoded, at, &mut forbidden);
    }
    forbidden.extend(
        decoded
            .match_indices('%')
            .filter_map(|(at, _)| percent_scalar(decoded, at)),
    );
    forbidden
}

fn forbid_numeric_prefixes(source: &str, at: usize, forbidden: &mut HashSet<u32>) {
    let Some(rest) = source.get(at + 1..) else {
        return;
    };
    let (radix, digits) = if let Some(tail) = rest.strip_prefix(['x', 'X']) {
        (16, tail)
    } else {
        (10, rest)
    };
    let mut point = 0;
    for byte in digits.bytes().take(if radix == 16 { 6 } else { 7 }) {
        let Some(digit) = hex_value(byte)
            .map(u32::from)
            .filter(|&value| value < radix)
        else {
            break;
        };
        point = point * radix + digit;
        forbidden.insert(point);
    }
}

fn percent_scalar(source: &str, at: usize) -> Option<u32> {
    let mut utf8 = [0; 3];
    let encoded = source.as_bytes().get(at..at + 9)?;
    for (byte, triplet) in utf8.iter_mut().zip(encoded.chunks_exact(3)) {
        if triplet.first() != Some(&b'%') {
            return None;
        }
        *byte = hex_value(*triplet.get(1)?)? * 16 + hex_value(*triplet.get(2)?)?;
    }
    let decoded = std::str::from_utf8(&utf8).ok()?;
    let mut chars = decoded.chars();
    let scalar = chars.next()?;
    chars.next().is_none().then_some(u32::from(scalar))
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_encoded(ch: char) -> String {
    let mut buffer = [0; 4];
    let mut output = String::with_capacity(ch.len_utf8() * 3);
    for byte in ch.encode_utf8(&mut buffer).bytes() {
        output.push('%');
        output.push(hex_digit(byte >> 4));
        output.push(hex_digit(byte & 0x0F));
    }
    output
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => char::from(b'0' + nibble),
        10..=15 => char::from(b'A' + nibble - 10),
        _ => '0',
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_named_reference_is_found() {
        for entry in &entities::ENTITIES {
            assert_eq!(
                super::named_reference(entry.entity),
                Some(entry.characters),
                "{}",
                entry.entity
            );
        }
        assert_eq!(super::named_reference("&notit;"), None);
        assert_eq!(super::named_reference("&zzzz;"), None);
    }
}
