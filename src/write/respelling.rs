//! What a second write of a tree changes, so that the links beside a loss stay.

use super::Settings;
use super::cited_links::EscapedCitations;
use super::code_runs::JoinedCode;
use super::stray_code::Written;
use crate::api::LayoutRecord;
use crate::ast::owned::Document;
use crate::view::V;

#[derive(Clone, Copy)]
pub(crate) struct Respelling<'a> {
    pub(super) citations: Option<&'a EscapedCitations>,
    pub(super) code: &'a JoinedCode,
}

impl Respelling<'_> {
    /// The paths of the citations are those of the tree with all of its code spans, so they come first.
    pub(crate) fn put_in_document(&self, doc: &mut Document) {
        if let Some(citations) = self.citations {
            citations.put_in_document(doc);
        }
        self.code.put_in_document(doc);
    }

    /// Moves the entries of a layout record to the nodes of the changed tree.
    pub(crate) fn put_in_layout(&self, layout: &mut LayoutRecord) {
        self.code.put_in_layout(layout);
    }

    /// The write of the JSON form of `doc` with the changes.
    pub(crate) fn write_json(&self, doc: V<'_>, settings: &Settings) -> Written {
        let Some(citations) = self.citations else {
            return self.code.write_json(doc, settings);
        };
        let mut escaped = doc.to_value();
        for path in citations.paths() {
            if let Some(raw) = escaped.pointer_mut(&format!("{path}/raw")) {
                *raw = format!("\\{}", raw.as_str().unwrap_or_default()).into();
            }
        }
        self.code.write_json(V::Json(&escaped), settings)
    }
}
