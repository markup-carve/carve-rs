//! The text of inline nodes outside a profile (C2-H-165).

use super::Text;
use crate::view::JsonTree;

/// A resolved cross-reference inside degraded text.
#[non_exhaustive]
pub struct Xref<'a> {
    pub href: &'a str,
    pub key: &'a str,
    pub display: Option<&'a str>,
}

/// The text of a resolved cross-reference as the HTML render writes it.
pub type XrefLabel<'a> = &'a dyn Fn(&Xref<'_>) -> String;

/// A piece of the text that stands for one node.
pub(super) enum Part {
    Text(String),
    /// The mark of a footnote reference.
    Mark(String),
}

fn ty<T: JsonTree>(node: &T) -> &str {
    sv(node, "type").unwrap_or("")
}

fn sv<'n, T: JsonTree>(node: &'n T, key: &str) -> Option<&'n str> {
    node.field(key).and_then(T::string)
}

fn list<'n, T: JsonTree>(node: &'n T, key: &str) -> &'n [T] {
    node.field(key).and_then(T::items).unwrap_or(&[])
}

impl Text<'_> {
    pub(in crate::export) fn inlines<T: JsonTree>(&self, nodes: &[T], block: bool) -> String {
        self.text(nodes, block, None)
    }

    /// `inlines`, or with `label` the text that the HTML render writes for `nodes`.
    pub(super) fn text<T: JsonTree>(
        &self,
        nodes: &[T],
        block: bool,
        label: Option<XrefLabel<'_>>,
    ) -> String {
        let mut run = Run::new(self, block, label);
        run.nodes(nodes);
        run.out
    }

    /// The text of `node`, with each footnote reference in it apart, so its mark is no part of a changed text.
    pub(super) fn parts<T: JsonTree>(&self, node: &T, label: XrefLabel<'_>) -> Vec<Part> {
        let mut run = Run::new(self, false, Some(label));
        run.parts = Some(Vec::new());
        run.node(node);
        run.flush();
        run.parts.unwrap_or_default()
    }
}

/// The text written so far.
struct Run<'r> {
    text: &'r Text<'r>,
    block: bool,
    label: Option<XrefLabel<'r>>,
    out: String,
    parts: Option<Vec<Part>>,
}

impl<'r> Run<'r> {
    fn new(text: &'r Text<'r>, block: bool, label: Option<XrefLabel<'r>>) -> Self {
        Self {
            text,
            block,
            label,
            out: String::new(),
            parts: None,
        }
    }

    fn flush(&mut self) {
        if let Some(parts) = self.parts.as_mut()
            && !self.out.is_empty()
        {
            parts.push(Part::Text(std::mem::take(&mut self.out)));
        }
    }

    fn nodes<T: JsonTree>(&mut self, nodes: &[T]) {
        for node in nodes {
            self.node(node);
        }
    }

    fn node<T: JsonTree>(&mut self, node: &T) {
        let kind = ty(node);
        if self.parts.is_none() && self.omitted(node, kind) {
            return;
        }
        if kind == "footnote_ref" {
            self.reference(node);
        } else if let Some(text) = inline_leaf(node).or_else(|| self.named(node)) {
            self.out.push_str(&text);
        } else if kind == "ruby" {
            self.ruby(node);
        } else {
            let fallback = (kind == "inline_extension"
                && sv(node, "name").is_some_and(|name| name.contains('.')))
            .then(|| node.field("fallback").and_then(T::items))
            .flatten();
            self.nodes(fallback.unwrap_or_else(|| list(node, "children")));
        }
    }

    /// C2-H-165: inside a block degraded as a whole a note reference takes its C2-H-143 text, which is empty, and the
    /// render leaves out index entries too. It writes no citation and no missing number there or in a refused link.
    fn omitted<T: JsonTree>(&self, node: &T, kind: &str) -> bool {
        match kind {
            "footnote_ref" | "inline_footnote" => self.block,
            "citation_group" => self.label.is_some(),
            "caption_number" => self.label.is_some() && node.field("n").is_none(),
            "inline_extension" => {
                self.block && self.label.is_some() && sv(node, "name") == Some("index")
            }
            _ => false,
        }
    }

    fn reference<T: JsonTree>(&mut self, node: &T) {
        let mark = format!("[^{}]", sv(node, "key").unwrap_or(""));
        if self.parts.is_none() {
            self.out.push_str(&mark);
            return;
        }
        self.flush();
        if let Some(parts) = self.parts.as_mut() {
            parts.push(Part::Mark(mark));
        }
    }

    fn named<T: JsonTree>(&self, node: &T) -> Option<String> {
        match ty(node) {
            "smart_punctuation" => Some(self.punctuation(node)),
            "symbol" => Some(format!(":{}:", sv(node, "name").unwrap_or(""))),
            "xref" => Some(self.xref(node)),
            "mention" => Some(format!("@{}", sv(node, "target").unwrap_or(""))),
            "tag" => Some(format!("#{}", sv(node, "name").unwrap_or(""))),
            "caption_number" => Some(
                node.field("n")
                    .and_then(|n| n.view().as_u64())
                    .map_or_else(|| "#".into(), |number| number.to_string()),
            ),
            "abbreviation" => Some(sv(node, "key").unwrap_or("").into()),
            _ => None,
        }
    }

    fn xref<T: JsonTree>(&self, node: &T) -> String {
        let key = sv(node, "key").unwrap_or("");
        let written = sv(node, "href").and_then(|href| match self.label {
            Some(label) => Some(label(&Xref {
                href,
                key,
                display: sv(node, "display"),
            })),
            None => self.text.xrefs.get(href.trim_start_matches('#')).cloned(),
        });
        written.unwrap_or_else(|| format!("</#{key}>"))
    }

    fn punctuation<T: JsonTree>(&self, node: &T) -> String {
        if !self.text.smart {
            return sv(node, "source").unwrap_or("").into();
        }
        let glyph = sv(node, "glyph")
            .or_else(|| sv(node, "source"))
            .unwrap_or("");
        sv(node, "kind")
            .and_then(crate::ast::SmartPunctuationKind::from_name)
            .map_or(glyph, |kind| {
                crate::resolve::plain::quote_glyph(kind, glyph, self.text.quotes)
            })
            .into()
    }

    fn ruby<T: JsonTree>(&mut self, node: &T) {
        for pair in list(node, "pairs") {
            self.nodes(list(pair, "base"));
            self.out.push('(');
            self.nodes(list(pair, "annotation"));
            self.out.push(')');
        }
    }
}

fn inline_leaf<T: JsonTree>(node: &T) -> Option<String> {
    match ty(node) {
        "image" => Some(format!("[img: {}]", sv(node, "alt").unwrap_or(""))),
        "comment" | "critic_comment" => Some(String::new()),
        "text" | "literal_inline" | "code" | "math" | "raw_inline" => {
            Some(sv(node, "value").unwrap_or("").into())
        }
        "autolink" => Some(
            sv(node, "text")
                .or_else(|| sv(node, "href"))
                .unwrap_or("")
                .into(),
        ),
        "citation_group" => Some(sv(node, "raw").unwrap_or("").into()),
        "non_breaking_space" => Some("\u{a0}".into()),
        "soft_break" | "hard_break" => Some(" ".into()),
        _ => None,
    }
}
