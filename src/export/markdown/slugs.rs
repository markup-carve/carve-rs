//! The anchors of the headings of an exported document.

use super::*;

/// GFM's slug of the text of a heading: lower case, punctuation dropped, spaces as hyphens.
fn gfm_slug(x: &Exporter<'_>, heading: NodeId<'_>) -> String {
    static DROP: Re = LazyLock::new(|| Regex::new(r"[^\p{L}\p{M}\p{N}\p{Pc} -]").ok());
    use unicode_normalization::UnicodeNormalization as _;
    let text: String = gfm_heading_text(x, children(heading.node()))
        .nfc()
        .collect();
    let lower = text.trim_matches([' ', '\t', '\n']).to_lowercase();
    match DROP.as_ref() {
        Some(r) => r.replace_all(&lower, "").replace(' ', "-"),
        None => lower.replace(' ', "-"),
    }
}

/// Whether the export writes a heading in `nodes`.
pub(super) fn holds_slug_heading(nodes: &[Value]) -> bool {
    let mut found = SlugHeadings {
        line_blocks: true,
        ..SlugHeadings::default()
    };
    found.visit(nodes, Place::BODY);
    !found.source.is_empty() || !found.body.is_empty()
}

#[derive(Clone, Copy)]
enum Written {
    Body,
    Note,
    /// A cell and a caption are one line each: their headings get no anchor.
    Line,
}

/// Where the export writes the headings of some blocks.
#[derive(Clone, Copy)]
struct Place {
    written: Written,
    /// Whether a reference resolves to the headings: it does in the fallback of an extension, not in its children.
    resolves: bool,
}

impl Place {
    const BODY: Self = Self {
        written: Written::Body,
        resolves: true,
    };

    fn on_one_line(self) -> Self {
        Self {
            written: Written::Line,
            ..self
        }
    }
}

/// The headings whose containing block contributes to the rendered document.
#[derive(Default)]
struct SlugHeadings<'v> {
    /// Whether a table cell or a caption holds more than text, so that it can hold a heading.
    line_blocks: bool,
    /// The definitions that the export writes and the document uses.
    notes: HashSet<NodeId<'v>>,
    /// Every heading in source order.
    source: Vec<NodeId<'v>>,
    body: Vec<NodeId<'v>>,
    noted: Vec<NodeId<'v>>,
}

impl<'v> SlugHeadings<'v> {
    fn visit(&mut self, nodes: &'v [Value], place: Place) {
        for child in nodes {
            if ty(child) == "heading" {
                if place.resolves {
                    self.source.push(NodeId::of(child));
                }
                match place.written {
                    Written::Body => self.body.push(NodeId::of(child)),
                    Written::Note => self.noted.push(NodeId::of(child)),
                    Written::Line => {}
                }
            } else if ty(child) == "footnote" {
                if self.notes.contains(&NodeId::of(child)) {
                    let written = Written::Note;
                    self.visit(
                        children(child),
                        Place {
                            written,
                            ..Place::BODY
                        },
                    );
                }
            } else if self.line_blocks || ty(child) != "table" {
                self.visit_below(child, place);
            }
        }
    }

    /// Visits the blocks below `node` and those of its caption that the export writes.
    fn visit_below(&mut self, node: &'v Value, place: Place) {
        let line = place.on_one_line();
        let (blocks, inner) = match ty(node) {
            "block_extension" => {
                let fallback = list(node, "fallback");
                let resolves = place.resolves && !fallback.is_empty();
                match (list_table_rows(node), fallback) {
                    (Some(rows), _) => (rows, Place { resolves, ..line }),
                    (None, []) => (children(node), Place { resolves, ..place }),
                    (None, fallback) => (fallback, place),
                }
            }
            "div" if list_table_rows(node).is_some() => (children(node), line),
            "table" => (children(node), line),
            "section"
            | "include"
            | "block_quote"
            | "div"
            | "admonition"
            | "directive"
            | "list"
            | "list_item"
            | "figure_group"
            | "definition_list"
            | "definition_description"
            | "table_head"
            | "table_body"
            | "table_foot"
            | "table_row"
            | "table_cell" => (children(node), place),
            _ => (&[][..], place),
        };
        self.visit(blocks, inner);
        // An expanded include writes the caption of its content.
        let expanded = ty(node) == "include" && node.get("children").is_some();
        if self.line_blocks
            && !expanded
            && let Some(caption) = slot(node, "caption")
        {
            self.visit(children(caption), line);
        }
    }
}

/// The anchors the written headings hold so far.
#[derive(Default)]
struct Anchors {
    taken: HashSet<String>,
    /// The last number tried for a repeated text.
    counts: HashMap<String, usize>,
}

impl Anchors {
    /// The anchor of the next heading: a repeat counts up until the anchor is free, as in 0.1.
    fn claim(&mut self, base: String) -> String {
        if self.taken.insert(base.clone()) {
            return base;
        }
        let count = self.counts.entry(base.clone()).or_default();
        loop {
            *count += 1;
            let mut anchor = base.clone();
            let _ = write!(anchor, "-{count}");
            if self.taken.insert(anchor.clone()) {
                return anchor;
            }
        }
    }
}

/// The GFM slug of each heading with an id, with GFM's numbering of repeats in
/// written order: the notes stand behind the body. An id used twice belongs to
/// the first heading of the source (C2-H-024).
pub(super) fn heading_slugs(
    x: &Exporter<'_>,
    document: &Value,
    used: &HashSet<&str>,
    line_blocks: bool,
) -> HashMap<String, String> {
    let notes = if used.is_empty() {
        Vec::new()
    } else {
        footnote_definitions(document, x.live_notes.as_ref())
    };
    let mut found = SlugHeadings {
        notes: notes
            .into_iter()
            .filter(|note| sv(note, "key").is_some_and(|key| used.contains(key)))
            .map(NodeId::of)
            .collect(),
        line_blocks,
        source: Vec::new(),
        body: Vec::new(),
        noted: Vec::new(),
    };
    found.visit(children(document), Place::BODY);
    let mut given = Anchors::default();
    let mut anchors = HashMap::new();
    for &heading in found.body.iter().chain(&found.noted) {
        anchors.insert(heading, given.claim(gfm_slug(x, heading)));
    }
    let mut slugs = HashMap::new();
    let mut claimed = HashSet::new();
    for heading in found.source {
        let node = heading.node();
        let id = node
            .get("attrs")
            .and_then(|a| sv(a, "id"))
            .or_else(|| sv(node, "generatedId"));
        if let Some(id) = id
            && claimed.insert(id)
            && let Some(anchor) = anchors.remove(&heading)
        {
            slugs.insert(id.to_string(), anchor);
        }
    }
    slugs
}
