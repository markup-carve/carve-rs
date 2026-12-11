//! The envelope a migration returns for an envelope input.

/// The 3.0 envelope of a migrated envelope input (C2-A-012): the tree, its
/// declarations and the envelope members the tree does not carry.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TreeEnvelope {
    json: String,
    ast_version: String,
    document: crate::api::Document,
    extensions: Option<Vec<crate::api::extension::ExtensionDeclaration>>,
}

impl TreeEnvelope {
    pub(super) fn new(value: &serde_json::Value) -> Result<Self, crate::api::Error> {
        let document = value
            .get("document")
            .ok_or_else(|| {
                super::refuse(
                    crate::api::TreeErrorReason::InvalidValue,
                    "missing envelope document",
                )
            })
            .and_then(|member| {
                let mut bare = member.clone();
                if let Some(fields) = bare.as_object_mut() {
                    fields.remove("type");
                }
                crate::ast::owned::wire::from_value(bare).map_err(|error| {
                    super::refuse(crate::api::TreeErrorReason::InvalidValue, error.to_string())
                })
            })?;
        let ast_version = value
            .get("astVersion")
            .and_then(|member| member.as_str())
            .unwrap_or("3.0")
            .to_owned();
        let extensions = value
            .get("extensions")
            .and_then(|list| serde_json::from_value(list.clone()).ok());
        let json = value.to_string();
        Ok(Self {
            json,
            ast_version,
            document,
            extensions,
        })
    }

    /// The envelope contract version.
    #[must_use]
    pub fn ast_version(&self) -> &str {
        &self.ast_version
    }

    /// The decoded document carried by this envelope.
    #[must_use]
    pub fn document(&self) -> &crate::api::Document {
        &self.document
    }

    /// The envelope's extension declarations, when present.
    #[must_use]
    pub fn extensions(&self) -> Option<&[crate::api::extension::ExtensionDeclaration]> {
        self.extensions.as_deref()
    }

    /// The JSON text of the envelope.
    #[must_use]
    pub fn json(&self) -> &str {
        &self.json
    }
}
