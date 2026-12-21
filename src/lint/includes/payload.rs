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
        let Some([child]) = inc.children.as_deref() else {
            return Self::Document;
        };
        match child {
            Node::CodeBlock(_) if inc.options.is_some_and(|opts| opts.get("code").is_some()) => {
                Self::Literal
            }
            Node::Table(table) => inc
                .options
                .and_then(|opts| IncludeOptions::deserialize(opts).ok())
                .and_then(|opts| crate::include::Projection::of(table, opts))
                .map_or(Self::Document, Self::Table),
            _ => Self::Document,
        }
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
                crate::with_lint_tree_keeping(
                    slice,
                    &self.defaults,
                    &self.defaults,
                    true,
                    None,
                    &self.options.extensions,
                    |tree, arena| {
                        if matches!(payload, Payload::Section)
                            && let Some(view) = tree
                        {
                            self.places
                                .insert(file.to_owned(), super::file_places(view));
                        }
                        let child_options = included_options(self.options, start, tree);
                        lint_core(slice, &child_options, tree, arena)
                    },
                )
                .0
            })
            .clone()
    }
}
