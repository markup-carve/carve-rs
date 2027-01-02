//! The blocks of the document in their sections, and the footnote section at its place.

use super::blocks::is_definition;
use super::fragment_context::holding;
use super::includes::in_place;
use super::layout::indent_html;
use super::link::Pair;
use super::old_identity::notes_directive;
use super::{
    Diff, Error, Kind, Source, Step, Tree, Value, align, block_marker, children, compatible, inert,
    kind,
};
use serde_json::json;

/// The marked footnote section, and which side writes one.
#[derive(Default)]
struct Notes {
    html: String,
    old: bool,
    next: bool,
}

/// The footnote section and the directive that places it on each side (C2-H-158).
struct Placement<'a> {
    notes: Notes,
    old: Option<&'a Value>,
    next: Option<&'a Value>,
}

fn is_node<T>(node: Option<&T>, other: Option<&T>) -> bool {
    node.zip(other).is_some_and(|(a, b)| std::ptr::eq(a, b))
}

fn depth(levels: usize) -> i32 {
    i32::try_from(levels).unwrap_or(i32::MAX)
}

/// A step of the document, or a run of definitions of the after tree, which `roundtrip` writes as one template.
enum Part<'a> {
    Step(Step<'a>),
    Template(Kind, Vec<&'a Value>),
}

/// The parts that write something, one below the other.
fn stacked(parts: impl IntoIterator<Item = String>) -> String {
    let written = parts.into_iter().filter(|part| !part.is_empty());
    written.collect::<Vec<_>>().join("\n")
}

fn heading_section(html: &str) -> Option<(String, String)> {
    let first = html.find('\n')?;
    let last = html.rfind('\n')?;
    if last <= first || !html.ends_with("</section>") {
        return None;
    }
    let body = indent_html(&html[first + 1..last], -1);
    Some((html[..first].to_string(), body))
}

/// The section at column 0. It ends at the closing lines of its own column, as raw HTML in a note can hold a tag of any
/// kind.
fn note_section(html: &str) -> String {
    let Some(start) = html.find("<section role=\"doc-endnotes\"") else {
        return String::new();
    };
    let line = html[..start].rfind('\n').map_or(0, |at| at + 1);
    let indent = &html[line..start];
    let close = format!("\n{indent}  </ol>\n{indent}</section>");
    html[start..].find(&close).map_or_else(String::new, |at| {
        let section = &html[line..start + at + close.len()];
        indent_html(section, -depth(indent.len() / 2))
    })
}

/// The open sections of the document, and its lines.
#[derive(Default)]
struct Sections {
    levels: Vec<i64>,
    out: Vec<String>,
}

impl Sections {
    fn write(&mut self, html: &str) {
        if !html.is_empty() {
            self.out.push(indent_html(html, depth(self.levels.len())));
        }
    }

    /// Closes the sections at `level` and below.
    fn close(&mut self, level: i64) {
        while self.levels.last().is_some_and(|last| *last >= level) {
            self.levels.pop();
            let indent = "  ".repeat(self.levels.len());
            self.out.push(format!("{indent}</section>"));
        }
    }

    fn open(&mut self, level: i64, tag: &str) {
        self.close(level);
        let indent = "  ".repeat(self.levels.len());
        self.out.push(format!("{indent}{tag}"));
        self.levels.push(level);
    }
}

impl Diff<'_> {
    fn notes(&self, before: &Tree, after: &Tree) -> Result<Notes, Error> {
        let deleted = || {
            let mut options = self.old_options();
            options.heading_shift = self.live_opts.heading_shift;
            self.old_host().render_tree(before, &options)
        };
        // The old side reports its losses under `strict_losses`, whether its notes changed or not.
        let strict = self.live_opts.strict_losses.then(deleted).transpose()?;
        let next = note_section(&self.host.render_tree(after, self.live_opts)?);
        let (live, comparable) = self.comparable_notes(before, after, &next)?;
        let sides = (!live.is_empty(), !next.is_empty());
        let html = if live == comparable {
            next
        } else {
            let old = note_section(&strict.map_or_else(deleted, Ok)?);
            stacked([
                block_marker(Kind::Old, &inert(&old)),
                block_marker(Kind::New, &next),
            ])
        };
        Ok(Notes {
            html,
            old: sides.0,
            next: sides.1,
        })
    }

    /// C2-H-220: both sides under the same options, as a deleted region omits what a live one writes.
    fn comparable_notes(
        &self,
        before: &Tree,
        after: &Tree,
        next: &str,
    ) -> Result<(String, String), Error> {
        let mut options = self.live_opts.clone();
        options.strict_losses = false;
        options.roundtrip = false;
        options.source_lines = false;
        let old = note_section(&self.host.render_tree(before, &options)?);
        let next = if self.live_opts.roundtrip || self.live_opts.source_lines {
            note_section(&self.host.render_tree(after, &options)?)
        } else {
            next.to_string()
        };
        Ok((old, next))
    }

    /// The document and its notes, below it or where a directive places them.
    pub(super) fn page(
        &self,
        before: &Tree,
        after: &Tree,
        with_notes: bool,
    ) -> Result<String, Error> {
        let notes = if with_notes {
            self.notes(before, after)?
        } else {
            Notes::default()
        };
        let (old, next) = (children(self.old), children(self.next));
        let mut placement = Placement {
            old: notes.old.then(|| notes_directive(old)).flatten(),
            next: (notes.old || notes.next)
                .then(|| notes_directive(next))
                .flatten(),
            notes,
        };
        let body = self.document(&placement)?;
        let below = match placement.next {
            None => std::mem::take(&mut placement.notes.html),
            Some(_) => String::new(),
        };
        Ok(self.bodies.written(stacked([body, below])))
    }

    fn document(&self, placement: &Placement<'_>) -> Result<String, Error> {
        let (old, next) = (children(self.old), children(self.next));
        let mut sections = Sections::default();
        for part in self.parts(align(in_place(old), in_place(next), Some(compatible))) {
            let step = match part {
                Part::Step(step) => step,
                Part::Template(kind, run) => {
                    sections.write(&self.template(kind, &run)?);
                    continue;
                }
            };
            if !self.section_heading(step, &mut sections)? {
                sections.write(&self.document_block(step, placement)?);
            }
        }
        sections.close(i64::MIN);
        Ok(sections.out.join("\n"))
    }

    /// C2-H-178, C2-H-216: a run stands at its first definition and is marked as that one is. A deleted block parts none.
    fn parts<'a>(&self, steps: Vec<Step<'a>>) -> Vec<Part<'a>> {
        let mut parts = Vec::new();
        let mut open = None;
        for step in steps {
            let Some(next) = step.next else {
                parts.push(Part::Step(step));
                continue;
            };
            if !self.in_template(next) {
                open = None;
                parts.push(Part::Step(step));
                continue;
            }
            match open.and_then(|at: usize| parts.get_mut(at)) {
                Some(Part::Template(_, run)) if kind(run[0]) == kind(next) => run.push(next),
                _ => {
                    open = Some(parts.len());
                    parts.push(Part::Template(step.kind, vec![next]));
                }
            }
        }
        parts
    }

    /// C2-N-079: an included abbreviation has no template.
    fn in_template(&self, node: &Value) -> bool {
        let bare = kind(node) == "abbreviation_def" && self.next_side.files.holds(node);
        self.opts.roundtrip && is_definition(node) && !bare
    }

    fn template(&self, mark: Kind, run: &[&Value]) -> Result<String, Error> {
        // C2-H-215: the template of an included definition carries its scope.
        let nodes = run.iter().map(|definition| {
            if self.next_side.files.holds(*definition) {
                json!({"type": "include", "path": "", "children": [definition]})
            } else {
                (*definition).clone()
            }
        });
        let view = holding(self.next, nodes.collect());
        let html = self.rendered(Source::Next, view)?;
        Ok(match mark {
            Kind::Same => html,
            _ => block_marker(Kind::New, &html),
        })
    }

    /// Opens the section of a heading of the after tree, `false` where `step` holds none.
    fn section_heading(&self, step: Step<'_>, sections: &mut Sections) -> Result<bool, Error> {
        let heading = step.next.filter(|node| kind(node) == "heading");
        let Some(heading) = heading.filter(|_| self.opts.sections) else {
            return Ok(false);
        };
        let html = if step.kind == Kind::New {
            self.fragment(Source::Next, heading)?
        } else {
            self.block(step)?
        };
        let Some((open, body)) = heading_section(&html) else {
            return Ok(false);
        };
        sections.open(heading["level"].as_i64().unwrap_or(1), &open);
        sections.write(&if step.kind == Kind::New {
            block_marker(Kind::New, &body)
        } else {
            body
        });
        Ok(true)
    }

    fn document_block(&self, step: Step<'_>, placement: &Placement<'_>) -> Result<String, Error> {
        if is_node(step.next, placement.next) {
            return self.placed_notes(step, placement);
        }
        match step.old {
            Some(old) if step.next.is_none() && is_node(Some(old), placement.old) => Ok(
                block_marker(Kind::Old, &self.directive_body(Source::Deleted, old)?),
            ),
            _ => self.block(step),
        }
    }

    /// C2-H-158: a directive that places the notes writes its blocks and the section, and no element of its own.
    fn placed_notes(&self, step: Step<'_>, placement: &Placement<'_>) -> Result<String, Error> {
        let notes = placement.notes.html.clone();
        let Some(next) = step.next.filter(|_| placement.notes.next) else {
            return self.unplaced_notes(step, placement);
        };
        if let Some(old) = step.old.filter(|old| is_node(Some(*old), placement.old)) {
            let pair = Pair { old, next };
            let body = self.in_files(pair, || self.with_inner(1, || self.blocks(pair)))?;
            return Ok(stacked([body, notes]));
        }
        // A directive that placed no notes wrote an element of its own.
        Ok(stacked([
            block_marker(Kind::Old, &self.lost_directive(step)?),
            block_marker(Kind::New, &self.directive_body(Source::Next, next)?),
            notes,
        ]))
    }

    /// The notes that only the old document has, and the directive, which writes its own element without them.
    fn unplaced_notes(&self, step: Step<'_>, placement: &Placement<'_>) -> Result<String, Error> {
        let notes = placement.notes.html.clone();
        let placed = step.old.filter(|old| is_node(Some(*old), placement.old));
        let Some(old) = placed else {
            return Ok(stacked([notes, self.block(step)?]));
        };
        // The deleted section has the title of the old directive.
        let body = self.directive_body(Source::Deleted, old)?;
        let added = Step {
            kind: Kind::New,
            old: None,
            ..step
        };
        Ok(stacked([
            block_marker(Kind::Old, &body),
            notes,
            self.block(added)?,
        ]))
    }

    /// The old directive of `step` as a deletion, empty where nothing but its own element is lost.
    fn lost_directive(&self, step: Step<'_>) -> Result<String, Error> {
        let Some(old) = step.old else {
            return Ok(String::new());
        };
        let html = self.fragment(Source::Deleted, old)?;
        let mut bare = holding(old, Vec::new());
        if let Some(fields) = bare.as_object_mut() {
            fields.remove("title");
        }
        let element = self.fragment_of(Source::Deleted, old, bare)?;
        Ok(if html == element { String::new() } else { html })
    }

    fn directive_body(&self, source: Source, directive: &Value) -> Result<String, Error> {
        let blocks = in_place(children(directive)).filter(|block| !is_definition(block));
        let written = || {
            let html = blocks.map(|block| self.fragment(source, block));
            html.collect::<Result<Vec<_>, _>>()
        };
        let files = &self.side(source).files;
        let html = files.within(directive, || self.with_inner(1, written))?;
        Ok(stacked(html))
    }
}
