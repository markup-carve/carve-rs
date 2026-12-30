//! Public tree reader calls with host extension declarations.

use super::deep_view::{is_held_deep, on_deep_stack};
use super::{AnnotationRanges, Error, Tree, Value, deep_json, extension};

/// The reader settings every tree call takes (C2-T-005, C2-A-203):
/// declarations of host extensions and an optional annotation sidecar.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TreeReadOptions<'a> {
    /// Annotation ranges to check against this tree.
    pub annotations: Option<&'a AnnotationRanges>,
    /// Host extension declarations accepted by this reader.
    pub extensions: &'a [extension::ExtensionDeclaration],
}

impl Tree {
    /// A tree from an owned AST a host built or edited, through the same
    /// reader checks as [`decode_tree`] (C2-A-188).
    ///
    /// # Errors
    ///
    /// [`Error::Tree`] for a tree, declaration or sidecar the reader refuses.
    pub fn try_from_document(
        document: &crate::ast::owned::Document,
        options: &TreeReadOptions<'_>,
    ) -> Result<Tree, Error> {
        let build = || {
            let mut value = crate::ast::owned::to_value(document)
                .map_err(|e| crate::reader::TreeError::json(e.to_string()))?;
            if let Some(map) = value.as_object_mut() {
                map.insert("type".into(), "document".into());
            }
            let mut read = decode_tree(&crate::api::value_json(&value), options)?.into_document();
            // The reader caps `srcByteLength` at the JSON length; the document keeps its own.
            read.src_byte_length = document.src_byte_length;
            Tree::from_owned(read, None)
        };
        if is_held_deep(&document.children) {
            on_deep_stack(build)
        } else {
            build()
        }
    }
}

/// `decodeTree`: reads the JSON text of a tree or envelope (C2-A-188) and
/// checks the annotation ranges of `options`.
///
/// # Errors
///
/// [`Error::Tree`] for a tree, declaration or sidecar the reader refuses.
pub fn decode_tree(json: &str, options: &TreeReadOptions<'_>) -> Result<Tree, Error> {
    let tree = Tree::read_with(json, None, options.extensions)?;
    if let Some(annotations) = options.annotations {
        let root: Value = deep_json(tree.json())
            .map_err(|e: serde_json::Error| crate::reader::TreeError::json(e.to_string()))?;
        check_typed_annotations(&root, annotations, options.extensions)?;
    }
    Ok(tree)
}

/// `validateTree`: runs the reader checks on a tree (C2-A-188) and checks the
/// annotation ranges of `options`.
///
/// # Errors
///
/// [`Error::Tree`] for a refused tree, declaration or sidecar.
pub fn validate_tree(tree: &Tree, options: &TreeReadOptions<'_>) -> Result<(), Error> {
    crate::reader::read_tree_json_with(tree.json(), options.extensions)?;
    if let Some(annotations) = options.annotations {
        let root: Value = deep_json(tree.json())
            .map_err(|e: serde_json::Error| crate::reader::TreeError::json(e.to_string()))?;
        check_typed_annotations(&root, annotations, options.extensions)?;
    }
    Ok(())
}

fn check_typed_annotations(
    root: &Value,
    annotations: &AnnotationRanges,
    extensions: &[extension::ExtensionDeclaration],
) -> Result<(), Error> {
    let wire = annotations.to_value();
    let result = crate::reader::check_annotations(root, &wire, extensions);
    super::json_payload::drop_value_iteratively(wire);
    result.map_err(Into::into)
}
