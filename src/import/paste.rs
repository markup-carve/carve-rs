//! Producer-specific clipboard HTML normalization before generic mapping.

use super::dom::{Dom, Id, Kind, NodeData};
use crate::api::ImportAdapter;
use html5ever::LocalName;
use std::collections::{HashMap, HashSet};

fn element(dom: &mut Dom, name: &str, attrs: Vec<(String, String)>, children: Vec<Id>) -> Id {
    let id = dom.push(NodeData {
        kind: Kind::Element {
            name: LocalName::from(name),
            html: true,
            attrs,
        },
        children: children.clone(),
        parent: None,
        content: None,
        span: None,
        close_tag: None,
        merged_tag_end: None,
    });
    for child in children {
        dom.set_parent(child, Some(id));
    }
    id
}

fn replace(dom: &mut Dom, parent: Id, children: Vec<Id>) {
    for &child in &children {
        dom.set_parent(child, Some(parent));
    }
    dom.set_children(parent, children);
}

fn set_name(dom: &mut Dom, id: Id, name: &str) {
    let Some(node) = dom.nodes.get_mut(id) else {
        return;
    };
    if let Kind::Element { name: tag, .. } = &mut node.kind {
        *tag = LocalName::from(name);
    }
}

fn set_attrs(dom: &mut Dom, id: Id, attrs: Vec<(String, String)>) {
    let Some(node) = dom.nodes.get_mut(id) else {
        return;
    };
    if let Kind::Element { attrs: old, .. } = &mut node.kind {
        *old = attrs;
    }
}

// A CSS declaration ends only outside strings and parentheses. Clipboard styles
// often contain data URLs with semicolons, so a plain split would corrupt them.
fn declarations(style: &str) -> Vec<(String, String)> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut quote = None;
    let mut escaped = false;
    for (at, ch) in style.char_indices() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ';' if depth == 0 => {
                parts.push(&style[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&style[start..]);
    parts
        .into_iter()
        .filter_map(|part| {
            let (key, value) = part.split_once(':')?;
            Some((key.trim().to_ascii_lowercase(), value.trim().to_string()))
        })
        .collect()
}

fn style(dom: &Dom, id: Id, key: &str) -> Option<String> {
    declarations(dom.attr(id, "style").unwrap_or(""))
        .into_iter()
        .rev()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v)
}

fn css_text(parts: &[(String, String)]) -> String {
    parts
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn clean_style(dom: &mut Dom, id: Id, keep: impl Fn(&str) -> bool) {
    let attrs = dom
        .attrs(id)
        .iter()
        .flat_map(|(key, value)| {
            if key != "style" {
                return vec![(key.clone(), value.clone())];
            }
            let kept: Vec<_> = declarations(value)
                .into_iter()
                .filter(|(name, _)| keep(name))
                .collect();
            if kept.is_empty() {
                Vec::new()
            } else {
                vec![(key.clone(), css_text(&kept))]
            }
        })
        .collect();
    set_attrs(dom, id, attrs);
}

fn is_normal(weight: &str) -> bool {
    weight.eq_ignore_ascii_case("normal") || weight.parse::<u16>().is_ok_and(|value| value < 600)
}

fn is_bold(weight: &str) -> bool {
    weight.eq_ignore_ascii_case("bold") || weight.parse::<u16>().is_ok_and(|value| value >= 600)
}

fn docs_span(dom: &mut Dom, id: Id, overrides: &mut HashSet<Id>) -> Vec<Id> {
    let weight = style(dom, id, "font-weight").unwrap_or_default();
    if is_normal(&weight) {
        overrides.insert(id);
    }
    let bold = is_bold(&weight);
    let italic = style(dom, id, "font-style").is_some_and(|s| s.eq_ignore_ascii_case("italic"));
    if !bold && !italic {
        return vec![id];
    }
    clean_style(dom, id, |name| {
        name != "font-weight" && name != "font-style"
    });
    if bold
        && dom
            .children(id)
            .iter()
            .any(|&child| normal_weight_child(dom, child, overrides))
    {
        return split_bold(dom, id, italic, overrides);
    }
    set_name(dom, id, if bold { "strong" } else { "em" });
    if bold && italic {
        let children = dom.children(id).to_vec();
        let em = element(dom, "em", Vec::new(), children);
        replace(dom, id, vec![em]);
    }
    vec![id]
}

fn normal_weight_child(dom: &Dom, id: Id, overrides: &HashSet<Id>) -> bool {
    overrides.contains(&id)
        || dom.is(id, "span") && style(dom, id, "font-weight").is_some_and(|s| is_normal(&s))
}

struct BoldSplit {
    output: Vec<Id>,
    pending: Vec<Id>,
    italic: bool,
}

impl BoldSplit {
    fn flush(&mut self, dom: &mut Dom) {
        if self.pending.is_empty() {
            return;
        }
        let children = std::mem::take(&mut self.pending);
        let inner = if self.italic {
            vec![element(dom, "em", Vec::new(), children)]
        } else {
            children
        };
        self.output.push(element(dom, "strong", Vec::new(), inner));
    }
}

fn split_bold(dom: &mut Dom, id: Id, italic: bool, overrides: &HashSet<Id>) -> Vec<Id> {
    let mut split = BoldSplit {
        output: Vec::new(),
        pending: Vec::new(),
        italic,
    };
    for child in dom.children(id).to_vec() {
        if !normal_weight_child(dom, child, overrides) {
            split.pending.push(child);
            continue;
        }
        split.flush(dom);
        clean_style(dom, child, |name| name != "font-weight");
        if dom.is(child, "span") && dom.attrs(child).is_empty() {
            split.output.extend(dom.children(child).iter().copied());
        } else {
            split.output.push(child);
        }
    }
    split.flush(dom);
    if dom.attrs(id).is_empty() {
        split.output
    } else {
        replace(dom, id, split.output);
        vec![id]
    }
}

fn visit_docs(dom: &mut Dom, parent: Id, overrides: &mut HashSet<Id>) {
    let mut output = Vec::new();
    for child in dom.children(parent).to_vec() {
        if !dom.is_element(child) {
            output.push(child);
            continue;
        }
        visit_docs(dom, child, overrides);
        let wrapper = dom.is(child, "b")
            && dom
                .attr(child, "id")
                .is_some_and(|id| id.starts_with("docs-internal-guid-"));
        if wrapper {
            output.extend(dom.children(child).iter().copied());
        } else if dom.is(child, "span") {
            output.extend(docs_span(dom, child, overrides));
        } else {
            output.push(child);
        }
    }
    replace(dom, parent, output);
}

pub(crate) fn normalize(dom: &mut Dom, adapter: ImportAdapter, raw_html: bool) {
    match adapter {
        ImportAdapter::Word => word(dom, raw_html),
        ImportAdapter::GoogleDocs => visit_docs(dom, dom.root, &mut HashSet::new()),
        _ => {}
    }
}

#[derive(Clone, PartialEq, Eq)]
struct WordItem {
    key: String,
    level: usize,
    marker: String,
    list: ListKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ListTag {
    Ordered,
    Bullet,
}

impl ListTag {
    const fn html(self) -> &'static str {
        match self {
            Self::Ordered => "ol",
            Self::Bullet => "ul",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ListKind {
    tag: ListTag,
    style: Option<char>,
    delimiter: Option<char>,
    start: Option<usize>,
}

struct Frame {
    list: Id,
    last: Id,
    key: String,
    kind: ListKind,
    next: Option<usize>,
}

fn word_item(dom: &Dom, id: Id) -> Option<WordItem> {
    let tag = dom.tag(id)?;
    if tag != "p" && !matches!(tag, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
        return None;
    }
    let value = style(dom, id, "mso-list")?;
    let mut parts = value.split_ascii_whitespace();
    let list = parts.next()?;
    let level = parts.next()?;
    let group = parts.next()?;
    if !list.starts_with('l') || !group.starts_with("lfo") {
        return None;
    }
    let level = level.strip_prefix("level")?.parse().ok()?;
    let marker = word_marker(dom, id).unwrap_or_default();
    let kind = ordered_marker(&marker, None);
    Some(WordItem {
        key: format!("{list}:{group}"),
        level,
        marker,
        list: kind,
    })
}

fn word_marker(dom: &Dom, id: Id) -> Option<String> {
    let mut pending = dom.children(id).to_vec();
    while let Some(node) = pending.pop() {
        if !dom.is_element(node) {
            continue;
        }
        if style(dom, node, "mso-list").is_some_and(|s| s.eq_ignore_ascii_case("ignore")) {
            return Some(dom.plain(node).trim().to_string());
        }
        pending.extend(dom.children(node));
    }
    None
}

fn marker_parts(marker: &str) -> Option<(&str, char)> {
    let bytes = marker.as_bytes();
    let mut parts = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        while at < bytes.len() && bytes.get(at).is_some_and(u8::is_ascii_alphanumeric) {
            at += 1;
        }
        if at == start || at == bytes.len() || !matches!(bytes.get(at), Some(b'.' | b')')) {
            break;
        }
        parts.push((marker.get(start..at)?, char::from(*bytes.get(at)?)));
        at += 1;
    }
    if parts.len() > 1 {
        return parts.last().copied();
    }
    let marker = marker.trim_start_matches('(');
    let end = marker.find(|ch: char| !ch.is_ascii_alphanumeric())?;
    if end == 0 {
        return None;
    }
    let delimiter = marker[end..].chars().next()?;
    if !matches!(delimiter, '.' | ')') {
        return None;
    }
    Some((&marker[..end], delimiter))
}

fn roman_digit(ch: char) -> Option<usize> {
    match ch {
        'I' => Some(1),
        'V' => Some(5),
        'X' => Some(10),
        'L' => Some(50),
        'C' => Some(100),
        'D' => Some(500),
        'M' => Some(1000),
        _ => None,
    }
}

fn roman_spelling(mut number: usize) -> String {
    let mut canonical = String::new();
    for (value, digit) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while number >= value {
            canonical.push_str(digit);
            number -= value;
        }
    }
    canonical
}

fn roman_value(value: &str) -> Option<usize> {
    let roman = value.to_ascii_uppercase();
    let chars: Vec<_> = roman.chars().collect();
    let mut total = 0usize;
    for (at, ch) in chars.iter().enumerate() {
        let digit = roman_digit(*ch)?;
        let next = chars
            .get(at + 1)
            .and_then(|next| roman_digit(*next))
            .unwrap_or(0);
        if digit < next {
            total = total.saturating_sub(digit);
        } else {
            total += digit;
        }
    }
    (roman_spelling(total) == roman && total > 0).then_some(total)
}

fn alpha_value(value: &str) -> usize {
    value.bytes().fold(0usize, |total, ch| {
        total
            .saturating_mul(26)
            .saturating_add(usize::from(ch.to_ascii_uppercase() - b'A' + 1))
    })
}

fn ordered_marker(marker: &str, hint: Option<char>) -> ListKind {
    let Some((value, delimiter)) = marker_parts(marker) else {
        return ListKind {
            tag: ListTag::Bullet,
            style: None,
            delimiter: None,
            start: None,
        };
    };
    if !value
        .bytes()
        .all(|c| c.is_ascii_alphabetic() || c.is_ascii_digit())
        || value.bytes().any(|c| c.is_ascii_alphabetic())
            && value.bytes().any(|c| c.is_ascii_digit())
    {
        return ListKind {
            tag: ListTag::Bullet,
            style: None,
            delimiter: None,
            start: None,
        };
    }
    let upper = value == value.to_ascii_uppercase();
    let (style, start) = if value.bytes().all(|c| c.is_ascii_digit()) {
        (None, value.parse().ok())
    } else if let Some(roman) = roman_value(value).filter(|_| {
        matches!(hint, Some('i' | 'I'))
            || !matches!(hint, Some('a' | 'A'))
                && (value.len() > 1 || value.eq_ignore_ascii_case("i"))
    }) {
        (Some(if upper { 'I' } else { 'i' }), Some(roman))
    } else {
        (
            Some(if upper { 'A' } else { 'a' }),
            Some(alpha_value(value)),
        )
    };
    ListKind {
        tag: ListTag::Ordered,
        style,
        delimiter: Some(delimiter),
        start,
    }
}

fn same_case(first: &str, second: &str) -> bool {
    (first == first.to_ascii_uppercase()) == (second == second.to_ascii_uppercase())
}

fn alphabetic_successor(first: &str, second: &str) -> bool {
    first.len() == 1
        && second.len() == 1
        && first.bytes().all(|c| c.is_ascii_alphabetic())
        && second.bytes().all(|c| c.is_ascii_alphabetic())
        && alpha_value(second) == alpha_value(first) + 1
}

fn roman_successor(first: &str, second: &str) -> bool {
    first.len() == 1
        && second.len() >= 2
        && roman_value(second) == roman_value(first).map(|n| n + 1)
}

fn sequence_hint(current: &WordItem, next: Option<&WordItem>) -> Option<char> {
    let next = next.filter(|n| n.key == current.key && n.level == current.level)?;
    let (first, delim) = marker_parts(&current.marker)?;
    let (second, next_delim) = marker_parts(&next.marker)?;
    if delim != next_delim || !same_case(first, second) {
        return None;
    }
    let upper = first == first.to_ascii_uppercase();
    if alphabetic_successor(first, second) {
        return Some(if upper { 'A' } else { 'a' });
    }
    if roman_successor(first, second) {
        return Some(if upper { 'I' } else { 'i' });
    }
    None
}

fn drop_marker(dom: &mut Dom, parent: Id) -> bool {
    let mut generated = false;
    let mut removed = false;
    let mut kept = Vec::new();
    for child in dom.children(parent).to_vec() {
        if let Kind::Comment(text) = &dom.node(child).kind {
            if text.contains("[if !supportLists]") {
                generated = true;
                removed = true;
                continue;
            }
            if text.contains("[endif]") {
                generated = false;
                removed = true;
                continue;
            }
        }
        if generated {
            removed = true;
            continue;
        }
        if dom.is_element(child) {
            if style(dom, child, "mso-list").is_some_and(|s| s.eq_ignore_ascii_case("ignore")) {
                removed = true;
                continue;
            }
            let inner = drop_marker(dom, child);
            if inner
                && dom.is(child, "span")
                && dom.children(child).is_empty()
                && !dom.has(child, "id")
                && !dom.has(child, "name")
            {
                removed = true;
                continue;
            }
            removed |= inner;
        }
        kept.push(child);
    }
    replace(dom, parent, kept);
    removed
}

fn clean_word_attrs(dom: &mut Dom, id: Id) {
    let attrs = dom
        .attrs(id)
        .iter()
        .flat_map(|(key, value)| {
            if key == "class" {
                let names = value
                    .split_ascii_whitespace()
                    .filter(|name| !name.to_ascii_lowercase().starts_with("mso"))
                    .collect::<Vec<_>>()
                    .join(" ");
                return if names.is_empty() {
                    Vec::new()
                } else {
                    vec![(key.clone(), names)]
                };
            }
            if key == "style" {
                let kept: Vec<_> = declarations(value)
                    .into_iter()
                    .filter(|(name, _)| !name.starts_with("mso-"))
                    .collect();
                return if kept.is_empty() {
                    Vec::new()
                } else {
                    vec![(key.clone(), css_text(&kept))]
                };
            }
            vec![(key.clone(), value.clone())]
        })
        .collect();
    set_attrs(dom, id, attrs);
}

fn new_list(dom: &mut Dom, info: &WordItem) -> Id {
    let mut attrs = Vec::new();
    if let Some(start) = info.list.start.filter(|&start| start != 1) {
        attrs.push(("start".into(), start.to_string()));
    }
    if let Some(style) = info.list.style {
        attrs.push(("type".into(), style.to_string()));
    }
    if info.list.delimiter == Some(')') {
        attrs.push(("data-delim".into(), ")".into()));
    }
    element(dom, info.list.tag.html(), attrs, Vec::new())
}

fn append(dom: &mut Dom, parent: Id, child: Id) {
    if let Some(node) = dom.nodes.get_mut(parent) {
        node.children.push(child);
        dom.set_parent(child, Some(parent));
    }
}

fn list_item(dom: &mut Dom, block: Id) -> Id {
    if dom.is(block, "p") {
        let attrs = dom.attrs(block).to_vec();
        let children = dom.children(block).to_vec();
        let item = element(dom, "li", attrs, children);
        clean_word_attrs(dom, item);
        item
    } else {
        clean_word_attrs(dom, block);
        element(dom, "li", Vec::new(), vec![block])
    }
}

struct WordRun {
    output: Vec<Id>,
    frames: Vec<Frame>,
    base: Option<usize>,
    raw_html: bool,
}

impl WordRun {
    fn new(raw_html: bool) -> Self {
        Self {
            output: Vec::new(),
            frames: Vec::new(),
            base: None,
            raw_html,
        }
    }

    fn add_other(&mut self, dom: &Dom, child: Id) {
        if !self.frames.is_empty() && dom.is_blank(child) {
            return;
        }
        if !dom.is_comment(child) || self.raw_html {
            self.frames.clear();
            self.base = None;
        }
        self.output.push(child);
    }

    fn add_item(
        &mut self,
        dom: &mut Dom,
        block: Id,
        mut info: WordItem,
        following: Option<&WordItem>,
    ) {
        drop_marker(dom, block);
        let first = *self.base.get_or_insert(info.level);
        let level = info
            .level
            .saturating_sub(first)
            .saturating_add(1)
            .clamp(1, self.frames.len() + 1);
        let hint = self
            .frames
            .get(level - 1)
            .filter(|frame| frame.key == info.key)
            .and_then(|frame| frame.kind.style)
            .or_else(|| sequence_hint(&info, following));
        info.list = ordered_marker(&info.marker, hint);
        self.frames.truncate(level);
        let continuing = self.frames.get(level - 1).is_some_and(|frame| {
            frame.key == info.key
                && frame.kind.tag == info.list.tag
                && frame.kind.style == info.list.style
                && frame.kind.delimiter == info.list.delimiter
                && (info.list.start.is_none()
                    || frame.next.is_none()
                    || frame.next == info.list.start)
        });
        if !continuing {
            let list = new_list(dom, &info);
            if level > 1 {
                if let Some(owner) = self.frames.get(level - 2) {
                    append(dom, owner.last, list);
                }
            } else {
                self.output.push(list);
            }
            self.frames.truncate(level - 1);
            self.frames.push(Frame {
                list,
                last: list,
                key: info.key.clone(),
                kind: info.list.clone(),
                next: None,
            });
        }
        let item = list_item(dom, block);
        if let Some(frame) = self.frames.last_mut() {
            append(dom, frame.list, item);
            frame.last = item;
            frame.next = info.list.start.map(|start| start + 1);
        }
    }
}

fn word_lists(dom: &mut Dom, parent: Id, raw_html: bool) {
    let children = dom.children(parent).to_vec();
    let items: Vec<_> = children.iter().map(|&id| word_item(dom, id)).collect();
    let mut following = vec![None; children.len()];
    let mut next_at_level: HashMap<(&str, usize), usize> = HashMap::new();
    for (at, (&child, info)) in children.iter().zip(&items).enumerate().rev() {
        if let Some(info) = info {
            let key = (info.key.as_str(), info.level);
            let next = next_at_level.insert(key, at);
            if let Some(slot) = following.get_mut(at) {
                *slot = next;
            }
        } else if !dom.is_blank(child) && (!dom.is_comment(child) || raw_html) {
            next_at_level.clear();
        }
    }
    let mut run = WordRun::new(raw_html);
    for (at, (&child, info)) in children.iter().zip(&items).enumerate() {
        if let Some(info) = info.clone() {
            let next = following
                .get(at)
                .copied()
                .flatten()
                .and_then(|next| items.get(next))
                .and_then(Option::as_ref);
            run.add_item(dom, child, info, next);
        } else {
            run.add_other(dom, child);
        }
    }
    replace(dom, parent, run.output);
}

fn visit_word(dom: &mut Dom, parent: Id, raw_html: bool) {
    word_lists(dom, parent, raw_html);
    for child in dom.children(parent).to_vec() {
        if dom.is_element(child) {
            clean_word_attrs(dom, child);
            visit_word(dom, child, raw_html);
        }
    }
}

fn word(dom: &mut Dom, raw_html: bool) {
    let mut pending = vec![dom.root];
    let mut recognized = false;
    while let Some(id) = pending.pop() {
        recognized |= word_item(dom, id).is_some()
            || matches!(&dom.node(id).kind, Kind::Comment(text) if text.contains("StartFragment"));
        if recognized {
            break;
        }
        pending.extend(dom.children(id));
    }
    if recognized {
        visit_word(dom, dom.root, raw_html);
    }
}
