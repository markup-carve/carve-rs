//! Public tree reader calls with host extension declarations.

use super::{Error, Tree, Value, deep_json, extension};

/// `decodeTree`: reads the JSON text of a 2.0 tree or envelope (C2-A-188).
///
/// # Errors
///
/// [`Error::Tree`] for a tree the schema or the reader refuses.
pub fn decode_tree(json: &str) -> Result<Tree, Error> {
    decode_tree_with(json, TreeReadOptions::default())
}

/// Optional sidecar passed to a tree reader (C2-T-005, C2-A-203).
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TreeReadOptions<'a> {
    /// Annotation ranges to check against this tree.
    pub annotations: Option<&'a Value>,
    /// Host extension declarations accepted by this reader.
    pub extensions: &'a [extension::ExtensionDeclaration],
}

/// Reads a tree and optionally checks its annotation ranges.
///
/// # Errors
///
/// [`Error::Tree`] for a refused tree or sidecar.
pub fn decode_tree_with(json: &str, options: TreeReadOptions<'_>) -> Result<Tree, Error> {
    let tree = Tree::read_with(json, None, options.extensions)?;
    if let Some(annotations) = options.annotations {
        let root: Value = deep_json(tree.json())
            .map_err(|e: serde_json::Error| crate::reader::TreeError::Json(e.to_string()))?;
        crate::reader::check_annotations(&root, annotations, options.extensions)?;
    }
    Ok(tree)
}

/// `validateTree`: runs the reader checks on a tree (C2-A-188).
///
/// # Errors
///
/// [`Error::Tree`] for the refusal.
pub fn validate_tree(tree: &Tree) -> Result<(), Error> {
    validate_tree_with(tree, TreeReadOptions::default())
}

/// Validates a tree and optionally checks its annotation ranges.
///
/// # Errors
///
/// [`Error::Tree`] for a refused tree or sidecar.
pub fn validate_tree_with(tree: &Tree, options: TreeReadOptions<'_>) -> Result<(), Error> {
    crate::reader::read_tree_json_with(tree.json(), options.extensions)?;
    if let Some(annotations) = options.annotations {
        let root: Value = deep_json(tree.json())
            .map_err(|e: serde_json::Error| crate::reader::TreeError::Json(e.to_string()))?;
        crate::reader::check_annotations(&root, annotations, options.extensions)?;
    }
    Ok(())
}
