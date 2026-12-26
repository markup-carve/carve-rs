//! C2-X-005, C2-X-049: what the matchers of the enabled standard extensions make of an inline node.

use super::{ExtensionDeclaration, Form, Matchers, Pass, standard as bundle};
use crate::write::SourceScope;
use serde_json::Value;

/// The inline matchers of the enabled standard extensions.
#[derive(Default)]
pub(crate) struct InlineClaims {
    matchers: Matchers,
    declarations: Vec<ExtensionDeclaration>,
}

impl InlineClaims {
    pub(crate) fn of(enabled: &[String]) -> Self {
        let mut claims = Self::default();
        for bundle in enabled.iter().filter_map(|name| bundle(name)) {
            for extension in bundle.extensions {
                claims.declarations.push(extension.declaration);
            }
            for matcher in bundle.matchers {
                // Two enabled names can bring one bundle.
                if matcher.form == Form::Inline && claims.matchers.check(&matcher).is_ok() {
                    claims.matchers.push(matcher);
                }
            }
        }
        claims
    }

    /// Whether a bundle matcher gives nodes of the qualified name `name`.
    pub(crate) fn gives(&self, name: &str) -> bool {
        self.matchers.list.iter().any(|m| m.extension == name)
    }

    /// The core node `core` and the nodes in it as the matchers claim them in a document that defines `scope`.
    pub(crate) fn claim(&self, mut core: Value, scope: &SourceScope) -> Value {
        let mut pass = Pass {
            matchers: &self.matchers,
            opener: &|_, _| None,
            declared: &|name| self.declarations.iter().find(|d| d.name == name).cloned(),
            scope: scope.clone(),
            used: Vec::new(),
            entries: Vec::new(),
            lines: crate::write::ClaimLines::default(),
            chain: super::claim_chain::Chain::default(),
        };
        // Engine claimers give no result that is claimed without end.
        let _ = pass.claim_tree(&mut core);
        core
    }
}
