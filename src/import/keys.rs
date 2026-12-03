//! C2-H-185, carve#7492: the carrier of a reference whose key no label spells is ignored.

use super::Cx;
use super::alt::is_block_image;
use super::dom::{Dom, Id};
use super::inline::{coalesce, spelled_url, strip_sources, ty, with_destination};
use super::value::{Map, Value, obj};
use crate::chars::fold_label;
use std::collections::{HashMap, HashSet};

pub(super) const UNSPELLABLE_KEY: &str = "no label spells the key";

/// Marks a link or image whose key fits no definition label with its element.
pub(super) const BRACKET_KEY: &str = "__bracketKey";

/// The rebuilt definitions in document order, found by key.
#[derive(Clone, Default)]
pub(super) struct Definitions {
    all: Vec<(String, Value)>,
    places: HashMap<String, usize>,
}

impl Definitions {
    pub fn href(&self, key: &str) -> Option<&str> {
        let &at = self.places.get(key)?;
        self.all.get(at)?.1.get("href")?.as_str()
    }

    pub fn push(&mut self, key: &str, definition: Value) {
        self.places.insert(key.to_string(), self.all.len());
        self.all.push((key.to_string(), definition));
    }

    pub fn iter(&self) -> std::slice::Iter<'_, (String, Value)> {
        self.all.iter()
    }

    pub fn len(&self) -> usize {
        self.all.len()
    }

    pub fn truncate(&mut self, len: usize) {
        for (key, _) in self.all.drain(len.min(self.all.len())..) {
            self.places.remove(&key);
        }
    }
}

/// Whether one of `brackets` has no backslash before it; a backslash stays in the key (C2-I-079).
fn holds_bracket(key: &str, brackets: &[char]) -> bool {
    let mut chars = key.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if brackets.contains(&c) {
            return true;
        }
    }
    false
}

/// C2-I-077: `%%` after a space starts a comment, also in a label.
pub(crate) fn holds_comment(key: &str) -> bool {
    key.contains(" %%") || key.contains("\u{a0}%%")
}

/// C2-I-076: an unescaped `]` ends the label of a full reference.
pub(crate) fn unspellable_key(key: &str) -> bool {
    holds_bracket(key, &[']']) || holds_comment(key)
}

/// C2-B-083: no definition label holds an unescaped bracket.
pub(super) fn undefinable_key(key: &str) -> bool {
    holds_bracket(key, &['[', ']'])
}

/// Whether no label spells `key` where the element `id` stands.
pub(super) fn unspelled_label(dom: &Dom, id: Id, key: &str) -> bool {
    (unspellable_key(key) && !spelled_by_text(dom, id, key)) || splits_cell(dom, id, key)
}

/// C2-I-072: the text of a collapsed reference spells its key, with the brackets in it; a heading
/// may resolve it (C2-H-198). C2-I-074: alt text is not parsed, so no comment starts in it.
fn spelled_by_text(dom: &Dom, id: Id, key: &str) -> bool {
    let collapsed = dom.has(id, "data-carve-ref-collapsed");
    let shortcut = dom.has(id, "data-carve-ref-shortcut");
    if dom.is(id, "img") && !holds_bracket(key, &[']']) {
        return collapsed != shortcut && fold_label(dom.attr(id, "alt").unwrap_or("")) == key;
    }
    collapsed && !shortcut && !holds_comment(key)
}

/// C2-B-169: in a table cell a backslash before `|` escapes the pipe, so none can stay in the key there.
fn splits_cell(dom: &Dom, id: Id, key: &str) -> bool {
    let mut escaped = false;
    let pipe = key.chars().any(|c| {
        let found = escaped && c == '|';
        escaped = c == '\\' && !escaped;
        found
    });
    pipe && std::iter::successors(dom.parent(id), |&at| dom.parent(at))
        .any(|at| dom.is(at, "td") || dom.is(at, "th"))
}

/// What a node made inline changes in the list around it.
#[derive(Default)]
enum Outcome {
    #[default]
    Kept,
    /// A shortcut image is inline now.
    Image,
    /// The node of this element has no destination.
    Unwrapped(Id),
}

/// Makes the references `pick` names inline links and images with their own destination.
pub(super) struct Inliner<'a, P> {
    pub cx: &'a mut Cx,
    /// A reference split at the line ends of a stanza is one element.
    pub reported: &'a mut HashSet<Id>,
    pub pick: P,
}

impl<P: FnMut(&mut Map) -> Option<Id>> Inliner<'_, P> {
    pub fn run(&mut self, nodes: &mut [Value]) {
        for node in nodes {
            self.node(node);
        }
    }

    fn node(&mut self, value: &mut Value) -> Outcome {
        match value {
            Value::Array(items) => {
                self.list(items);
                Outcome::Kept
            }
            Value::Object(map) => {
                let picked = (self.pick)(map);
                let outcome = picked.map_or(Outcome::Kept, |id| self.make_inline(map, id));
                self.fields(map);
                outcome
            }
            _ => Outcome::Kept,
        }
    }

    fn fields(&mut self, map: &mut Map) {
        let mut only = Outcome::Kept;
        for (name, value) in map.iter_mut() {
            match value {
                Value::Array(items) if name.as_str() == "children" => only = self.list(items),
                _ => {
                    self.node(value);
                }
            }
        }
        if map.get("type").and_then(Value::as_str) == Some("paragraph") {
            settle_role(map, &only);
        }
    }

    /// The outcome of the only item.
    fn list(&mut self, items: &mut Vec<Value>) -> Outcome {
        let mut unwrapped = Vec::new();
        let mut last = Outcome::Kept;
        for (index, item) in items.iter_mut().enumerate() {
            last = self.node(item);
            if let Outcome::Unwrapped(id) = last {
                unwrapped.push((index, id));
            }
        }
        let lone = items.len() == 1;
        if !unwrapped.is_empty() {
            self.unwrap(items, &unwrapped);
        }
        if lone { last } else { Outcome::Kept }
    }

    /// C2-M-050, C2-M-051: without its carrier, a link with no destination is its content and a denied image its alt text.
    fn unwrap(&mut self, items: &mut Vec<Value>, unwrapped: &[(usize, Id)]) {
        let mut next = unwrapped.iter().peekable();
        let mut out = Vec::with_capacity(items.len());
        for (index, item) in std::mem::take(items).into_iter().enumerate() {
            match next.next_if(|(at, _)| *at == index) {
                None => out.push(item),
                Some(&(_, id)) if ty(&item) == "image" => out.extend(self.denied_again(id)),
                Some(_) => out.extend(with_destination(item)),
            }
        }
        *items = coalesce(out);
    }

    /// The fallback of a denied image; its first reading reported the losses.
    fn denied_again(&mut self, id: Id) -> Vec<Value> {
        let reported = self.cx.diagnostics.len();
        let long = self.cx.dom.attr(id, "longdesc").map(str::to_string);
        let allowed = long.is_some_and(|url| self.cx.safe_url(id, &url).is_some());
        let mut fallback = self.cx.denied_image(id, allowed);
        self.cx.diagnostics.truncate(reported);
        strip_sources(&mut fallback);
        fallback
    }

    fn make_inline(&mut self, map: &mut Map, id: Id) -> Outcome {
        if self.reported.insert(id) {
            self.cx
                .ignored_carrier(id, "data-carve-ref", UNSPELLABLE_KEY);
        }
        let image = map.get("type").and_then(Value::as_str) == Some("image");
        let shortcut = map.get("refForm").and_then(Value::as_str) == Some("shortcut");
        for field in ["__carrierId", "key", "namespace", "refForm"] {
            map.remove(field);
        }
        let field = if image { "src" } else { "href" };
        let placed = map.contains_key(field);
        if placed && let Some(own) = self.cx.dom.attr(id, field) {
            map.insert(field.into(), spelled_url(own).into());
        }
        if image || placed {
            if let Some(title) = self.cx.link_title(id) {
                map.insert("tooltip".into(), title.into());
            }
        } else if let Some(title) = self.cx.dom.attr(id, "title") {
            push_title(map, title);
        }
        if !placed && (!image || self.cx.dom.has(id, "src")) {
            Outcome::Unwrapped(id)
        } else if image && shortcut {
            Outcome::Image
        } else {
            Outcome::Kept
        }
    }
}

/// C2-H-020: an inline image alone in a paragraph is a block image, which its shortcut form could not
/// spell (C2-B-197). The alt text of a denied one is none, and a figure group holds it with its caption.
fn settle_role(paragraph: &mut Map, only: &Outcome) {
    match only {
        Outcome::Image
            if !paragraph.contains_key("role")
                && paragraph
                    .get("children")
                    .and_then(Value::as_array)
                    .is_some_and(|children| is_block_image(children)) =>
        {
            paragraph.insert("role".into(), "image".into());
        }
        Outcome::Unwrapped(_) if paragraph.remove("role").is_some() => {
            if paragraph.contains_key("caption") {
                paragraph.insert("type".into(), "figure_group".into());
                let text = paragraph.get_mut("children").map(Value::take);
                let empty = text
                    .as_ref()
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty);
                let blocks = text
                    .filter(|_| !empty)
                    .map(|text| obj! { "type" => "paragraph", "children" => text });
                paragraph.insert(
                    "children".into(),
                    Value::Array(blocks.into_iter().collect()),
                );
            }
        }
        _ => {}
    }
}

fn push_title(map: &mut Map, title: &str) {
    let pair = Value::Array(vec!["title".into(), title.into()]);
    let Some(attrs) = map.entry_or_insert_with("attrs".into(), || Value::Object(Map::default()))
    else {
        return;
    };
    if let Some(pairs) = attrs.get_mut("keyValues").and_then(Value::as_array_mut) {
        pairs.push(pair);
    } else {
        attrs.set("keyValues", Value::Array(vec![pair]));
    }
}

/// C2-H-185: a reference whose key needs a definition that no label spells is inline. Run on the
/// finished tree, since a key that finds a heading needs none (C2-H-198). Returns the definitions that stay.
pub(super) fn inline_bracket_keys(
    cx: &mut Cx,
    children: &mut [Value],
    definitions: Vec<Value>,
) -> Vec<Value> {
    if cx.bracket_keys == 0 {
        return definitions;
    }
    let (dropped, kept): (Vec<Value>, Vec<Value>) = definitions
        .into_iter()
        .partition(|definition| definition["key"].as_str().is_some_and(undefinable_key));
    let keys: HashSet<&str> = dropped.iter().filter_map(|d| d["key"].as_str()).collect();
    let mut notes = std::mem::take(&mut cx.footnotes);
    let mut inliner = Inliner {
        cx,
        reported: &mut HashSet::new(),
        pick: |map: &mut Map| {
            let id = map.remove(BRACKET_KEY)?.as_u64()?;
            let key = map.get("key")?.as_str()?;
            keys.contains(key).then(|| Id::try_from(id).ok())?
        },
    };
    inliner.run(children);
    inliner.run(&mut notes);
    cx.footnotes = notes;
    kept
}
