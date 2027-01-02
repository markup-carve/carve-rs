//! Findings are cached by file, slice and the projection expansion accepted.
use super::{Context, Diagnostic, V, included_options, lint_core};

#[derive(Clone, Eq, PartialEq, Hash)]
pub(super) enum Payload {
    Document,
    Section,
    Literal,
    Table(crate::include::Projection),
}

impl Payload {
    pub(super) fn of(node: V<'_>) -> Self {
        use crate::ast::{Node, owned::IncludeOptions};
        use serde::Deserialize;
        let V::Node(Node::Include(inc)) = node else {
            return Self::Document;
        };
        let Some(options) = inc
            .options
            .and_then(|opts| IncludeOptions::deserialize(opts).ok())
        else {
            return Self::Document;
        };
        if options.code.is_none() {
            return Self::Document;
        }
        // A matcher may have claimed the code block since expansion.
        if let Some([Node::Table(table)]) = inc.children.as_deref()
            && let Some(projection) = crate::include::Projection::of(table, options)
        {
            return Self::Table(projection);
        }
        Self::Literal
    }
}

impl Context<'_> {
    /// The findings of `slice` of `file` in the slice's own positions, linted once per slice.
    pub(super) fn findings(
        &mut self,
        file: &str,
        slice: &str,
        start: usize,
        payload: Payload,
    ) -> Vec<Diagnostic> {
        self.linted
            .entry((file.to_string(), start, slice.len(), payload.clone()))
            .or_insert_with(|| {
                match payload {
                    Payload::Literal => {
                        return super::super::nodes::code_payload(slice, self.options);
                    }
                    Payload::Table(projection) => {
                        let Some(text) = self
                            .sources
                            .get(file)
                            .and_then(|b| std::str::from_utf8(b).ok())
                        else {
                            return Vec::new();
                        };
                        let mut findings = super::super::nodes::code_payload(text, self.options);
                        if !findings.is_empty() {
                            let fields = projection.fields(text, start..start + slice.len());
                            findings.retain(|d| {
                                d.pos.is_some_and(|pos| {
                                    let at = pos.start();
                                    let index = fields.partition_point(|field| field.end <= at);
                                    fields.get(index).is_some_and(|field| field.contains(&at))
                                })
                            });
                        }
                        return findings;
                    }
                    Payload::Document | Payload::Section => {}
                }
                let (mut findings, parsed) = crate::with_lint_tree_keeping(
                    slice,
                    &self.defaults,
                    &self.defaults,
                    true,
                    None,
                    &self.options.extensions,
                    |tree, arena, original| {
                        if matches!(payload, Payload::Section)
                            && let Some(view) = tree
                        {
                            self.places
                                .insert(file.to_owned(), super::file_places(view));
                        }
                        let child_options = included_options(self.options, start, tree);
                        lint_core(slice, &child_options, tree, arena, original)
                    },
                );
                // C2-N-086: the expansion compares the ids of the selected blocks alone.
                let is_kept = |d: &Diagnostic| {
                    super::super::is_repeated_definition(d)
                        || matches!(payload, Payload::Section)
                            && d.code == crate::parse_paths::duplicates::CODE
                };
                findings.extend(parsed.into_iter().filter(is_kept));
                findings
            })
            .clone()
    }
}
