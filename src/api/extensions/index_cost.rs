//! What an index entry writes beside its text, which each index that shows it repeats.

use super::apparatus as app;
use super::index_headings::IndexHeadings;
use crate::api::RenderOptions;
use crate::ast::Attrs;
use crate::html::attrs::{El, Filter, Val};
use crate::html::profile::admits;
use crate::html::{block_text, esc, url};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A link definition, which gives a reference its destination and its attributes (C2-H-141).
#[derive(Deserialize)]
struct Definition {
    key: String,
    href: String,
    tooltip: Option<String>,
    lang: Option<String>,
    #[serde(default)]
    attrs: DefinitionAttrs,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct DefinitionAttrs {
    id: Option<String>,
    classes: Vec<String>,
    key_values: Vec<(String, String)>,
}

impl Definition {
    /// C2-H-139: the attributes and the language as one attribute block.
    fn block(&self) -> String {
        let classes: Vec<_> = self.attrs.classes.iter().map(String::as_str).collect();
        let pairs = self.attrs.key_values.iter();
        let key_values: Vec<_> = pairs.map(|(k, v)| (k.as_str(), v.as_str())).collect();
        let attrs = Attrs {
            id: self.attrs.id.as_deref(),
            classes: &classes,
            key_values: &key_values,
        };
        block_text(Some(&attrs), self.lang.as_deref())
    }
}

#[derive(Default)]
struct File {
    /// The including file; the document has none.
    outer: Option<usize>,
    /// The first definition of each key.
    links: BTreeMap<String, Definition>,
    notes: BTreeSet<String>,
}

/// The link definitions and the notes of each file, and the file of each `::: index` in document order.
pub(super) struct IndexFiles {
    files: Vec<File>,
    indexes: Vec<usize>,
}

impl IndexFiles {
    pub(super) fn read(doc: &mut Value) -> Self {
        let mut found = Self {
            files: vec![File::default()],
            indexes: Vec::new(),
        };
        app::walk_files(doc, &mut |node, file| {
            match app::ty(node) {
                "include" => found.files.push(File {
                    outer: Some(file),
                    ..File::default()
                }),
                "link_reference_definition" => {
                    if let (Some(file), Ok(definition)) =
                        (found.files.get_mut(file), Definition::deserialize(&*node))
                    {
                        let key = definition.key.clone();
                        file.links.entry(key).or_insert(definition);
                    }
                }
                "footnote" => {
                    let key = node.get("key").and_then(|key| key.as_str());
                    if let (Some(file), Some(key)) = (found.files.get_mut(file), key) {
                        file.notes.insert(key.to_string());
                    }
                }
                "directive" if node.get("kind").is_some_and(|kind| kind == "index") => {
                    found.indexes.push(file);
                    return false;
                }
                _ => {}
            }
            true
        });
        found
    }

    pub(super) fn indexes(&self) -> impl Iterator<Item = usize> {
        self.indexes.iter().copied()
    }

    /// The keys of the references in `displays` that the document itself does not define, so that a heading may
    /// resolve them (C2-H-083, C2-I-081, C2-I-083).
    pub(super) fn open_keys<'v>(
        &self,
        displays: impl Iterator<Item = &'v Value>,
    ) -> BTreeSet<String> {
        let mut keys = BTreeSet::new();
        let mut pending: Vec<_> = displays.collect();
        while let Some(value) = pending.pop() {
            if let Some(key) = Shown::deserialize(value).ok().and_then(|n| n.heading_key())
                && self
                    .files
                    .first()
                    .is_none_or(|top| !top.links.contains_key(key))
            {
                keys.insert(key.to_string());
            }
            pending.extend(value.as_array().into_iter().flatten());
            let fields = value.as_object().into_iter().flatten();
            pending.extend(fields.filter(|(key, _)| *key != "attrs").map(|(_, v)| v));
        }
        keys
    }

    /// `file` and the files around it (C2-N-054).
    fn chain(&self, file: usize) -> impl Iterator<Item = (usize, &File)> {
        std::iter::successors(self.files.get(file).map(|f| (file, f)), |(_, inner)| {
            let outer = inner.outer?;
            Some((outer, self.files.get(outer)?))
        })
    }
}

/// The cost of entries in the indexes of one file under one render.
pub(super) struct IndexCost<'r> {
    files: &'r IndexFiles,
    headings: &'r IndexHeadings,
    file: usize,
    opts: &'r RenderOptions,
}

impl<'r> IndexCost<'r> {
    pub(super) fn new(
        files: &'r IndexFiles,
        headings: &'r IndexHeadings,
        file: usize,
        opts: &'r RenderOptions,
    ) -> Self {
        // A file without definitions resolves as the one around it, so an entry is measured once for both.
        let near = files
            .chain(file)
            .find(|(_, f)| !(f.links.is_empty() && f.notes.is_empty()));
        Self {
            files,
            headings,
            file: near.map_or(0, |(at, _)| at),
            opts,
        }
    }

    /// The file whose definitions decide the cost.
    pub(super) fn file(&self) -> usize {
        self.file
    }

    pub(super) fn of(&self, display: &[Value]) -> usize {
        let mut bytes = 0;
        let mut pending: Vec<_> = display.iter().map(|value| (value, false)).collect();
        while let Some((value, in_link)) = pending.pop() {
            let mut below = in_link;
            if let Ok(node) = Shown::deserialize(value) {
                let target = self.target(&node);
                let anchor = node.kind != "image" && target.url.is_some() && target.certain;
                // C2-H-081: a link inside link text writes no element. An unresolved reference is written there too.
                if !in_link || !anchor {
                    let mut element = self.element(&node, &target);
                    if !target.certain {
                        element = element.max(node.literal_bytes());
                    }
                    bytes += element + self.silent(&node);
                    if node.kind == "inline_footnote" {
                        bytes += text_len(&app::plain(app::children(value)));
                    }
                }
                // A note stands outside the link that its mark is in.
                below = node.kind != "inline_footnote" && (below || node.kind == "link" && anchor);
            }
            pending.extend(value.as_array().into_iter().flatten().map(|v| (v, below)));
            for (key, field) in value.as_object().into_iter().flatten() {
                if key != "attrs" {
                    pending.push((field, below));
                }
            }
        }
        bytes
    }

    fn definition(&self, key: &str) -> Option<&'r Definition> {
        self.files
            .chain(self.file)
            .find_map(|(_, f)| f.links.get(key))
    }

    fn has_note(&self, node: &Shown<'_>) -> bool {
        let key = node.key.unwrap_or_default();
        self.files
            .chain(self.file)
            .any(|(_, f)| f.notes.contains(key))
    }

    fn target<'n>(&self, node: &Shown<'n>) -> Target<'n>
    where
        'r: 'n,
    {
        let reference = node.key.filter(|_| node.is_reference());
        let Some(key) = reference else {
            return Target {
                url: node.href,
                tooltip: node.tooltip,
                definition: None,
                certain: true,
            };
        };
        let Some(definition) = self.definition(key) else {
            // C2-H-083: a heading comes last.
            let heading = node
                .heading_key()
                .and_then(|key| self.headings.fallback(key));
            return Target {
                url: heading.map(|heading| heading.url.as_str()),
                tooltip: None,
                definition: None,
                certain: heading.is_none_or(|heading| heading.certain),
            };
        };
        Target {
            url: Some(&definition.href),
            tooltip: definition.tooltip.as_deref(),
            definition: Some(definition),
            certain: true,
        }
    }

    /// The bytes of the raw HTML or the symbol that a node writes, which give no plain text.
    fn silent(&self, node: &Shown<'_>) -> usize {
        match node.kind {
            // C2-H-165: a profile without raw content writes the content of every format as text.
            "raw_inline" if !admits(self.opts.profile, "raw_inline", false) => {
                text_len(node.value.unwrap_or_default())
            }
            "raw_inline" if node.format == Some("html") => {
                let html = node.value.unwrap_or_default();
                if self.opts.raw_html {
                    html.len()
                } else {
                    text_len(html)
                }
            }
            "symbol" => {
                let name = node.name.unwrap_or_default();
                self.opts.symbols.get(name).map_or(name.len(), String::len)
            }
            _ => 0,
        }
    }

    /// The bytes of the attributes as the HTML writer writes them, or of the source of an unresolved reference.
    fn element(&self, node: &Shown<'_>, target: &Target<'_>) -> usize {
        let undefined = node.kind == "footnote_ref" && !self.has_note(node);
        if undefined || target.url.is_none() && (node.is_reference() || node.kind == "xref") {
            return node.literal_bytes();
        }
        let definition = target.definition;
        let mut classes = node.attrs.classes.clone();
        let mut key_values = node.attrs.key_values.clone();
        if let Some(definition) = definition {
            classes.extend(definition.attrs.classes.iter().map(String::as_str));
            let added = definition.attrs.key_values.iter();
            key_values.extend(
                added
                    .filter(|(k, _)| !node.has_key(k))
                    .map(|(k, v)| (k.as_str(), v.as_str())),
            );
        }
        let attrs = Attrs {
            // A copy of the term drops its own id, never that of the definition.
            id: definition.and_then(|d| d.attrs.id.as_deref()),
            classes: &classes,
            key_values: &key_values,
        };
        // C2-H-141: a `lang` key of the reference replaces the definition's language too.
        let given = definition.filter(|_| !node.has_key("lang"));
        let lang = node.lang.or_else(|| given.and_then(|d| d.lang.as_deref()));
        let mut el = El::new(Some(&attrs), lang).with_dir(node.dir);
        el.structural = self.own_attributes(node, target);
        if self.opts.roundtrip {
            el.carriers = carriers(node, definition);
        }
        if node.kind == "image" && target.url.is_some() {
            // The text of the entry counts the alternative text.
            el.skip_keys = &["alt"];
        }
        if node.kind == "span" {
            // The empty key only names an element.
            el.skip_semantic_keys = &[("kbd", None)];
        }
        let filter = Filter {
            policy: Some(&self.opts.url_policy),
            id_prefix: "",
        };
        el.write(filter).len()
    }

    /// The attributes the node writes from its own fields, which win over an authored pair (C2-H-013).
    fn own_attributes<'n>(
        &self,
        node: &Shown<'n>,
        target: &Target<'n>,
    ) -> Vec<(&'static str, Val<'n>)> {
        let name = match node.kind {
            "link" | "autolink" | "xref" => "href",
            "image" => "src",
            _ => return Vec::new(),
        };
        let Some(destination) = target.url else {
            return Vec::new();
        };
        // C2-H-082: a denied destination is written empty.
        let allowed = url::allowed(destination, &self.opts.url_policy);
        let written = if allowed { destination } else { "" };
        let mut own = vec![(name, Some(written.into()))];
        if let Some(tooltip) = target.tooltip {
            own.push(("title", Some(tooltip.into())));
        }
        own
    }
}

/// What `roundtrip` adds to a reference (C2-H-139, C2-H-224).
fn carriers<'n>(node: &Shown<'n>, definition: Option<&Definition>) -> Vec<(&'static str, Val<'n>)> {
    let Some(key) = node.key else {
        return Vec::new();
    };
    if node.kind == "footnote_ref" {
        return vec![("data-carve-footnote-label", Some(key.into()))];
    }
    if !node.is_reference() {
        return Vec::new();
    }
    let mut own = vec![("data-carve-ref", Some(key.into()))];
    match node.ref_form {
        Some("collapsed") => own.push(("data-carve-ref-collapsed", None)),
        Some("shortcut") => own.push(("data-carve-ref-shortcut", None)),
        _ => {}
    }
    let block = definition.map(Definition::block).unwrap_or_default();
    if !block.is_empty() {
        own.push(("data-carve-ref-attrs", Some(block.into())));
    }
    own
}

fn text_len(value: &str) -> usize {
    let mut out = String::new();
    esc::text(value, &mut out);
    out.len()
}

/// What a link, an image or a cross-reference resolves to in the file of the index.
struct Target<'n> {
    url: Option<&'n str>,
    tooltip: Option<&'n str>,
    definition: Option<&'n Definition>,
    /// False where the render may also leave the reference unresolved: the costlier form counts.
    certain: bool,
}

/// The fields of a node of an entry that its element writes.
#[derive(Deserialize)]
struct Shown<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(default, borrow)]
    attrs: ShownAttrs<'a>,
    lang: Option<&'a str>,
    dir: Option<&'a str>,
    /// A reference without a target is written as its source, its attribute block included.
    #[serde(alias = "src")]
    href: Option<&'a str>,
    tooltip: Option<&'a str>,
    key: Option<&'a str>,
    #[serde(rename = "refForm")]
    ref_form: Option<&'a str>,
    format: Option<&'a str>,
    name: Option<&'a str>,
    value: Option<&'a str>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct ShownAttrs<'a> {
    #[serde(borrow)]
    classes: Vec<&'a str>,
    #[serde(borrow)]
    key_values: Vec<(&'a str, &'a str)>,
}

impl<'a> Shown<'a> {
    /// The key of a reference that a heading can resolve: no image and no shortcut (C2-I-081, C2-I-083).
    fn heading_key(&self) -> Option<&'a str> {
        let falls_back = self.kind == "link" && self.ref_form != Some("shortcut");
        self.key.filter(|_| falls_back)
    }

    fn is_reference(&self) -> bool {
        matches!(self.kind, "link" | "image")
    }

    fn has_key(&self, name: &str) -> bool {
        let mut pairs = self.attrs.key_values.iter();
        pairs.any(|(key, _)| key.eq_ignore_ascii_case(name))
    }

    /// C2-H-085, C2-H-086: an unresolved reference writes its attribute block as text, and its key unless it is
    /// collapsed.
    fn literal_bytes(&self) -> usize {
        let attrs = Attrs {
            id: None,
            classes: &self.attrs.classes,
            key_values: &self.attrs.key_values,
        };
        let block = text_len(&block_text(Some(&attrs), self.lang));
        let full = !self.is_reference() || self.ref_form == Some("full");
        let key = self.key.filter(|_| full).map_or(0, text_len);
        4 + block + key
    }
}
