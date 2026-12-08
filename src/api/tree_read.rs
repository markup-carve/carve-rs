//! Public tree reader calls with host extension declarations.

use super::{Error, Tree, Value, deep_json, extension};

/// The reader settings every tree call takes (C2-T-005, C2-A-203):
/// declarations of host extensions and an optional annotation sidecar.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct TreeReadOptions<'a> {
    /// Annotation ranges to check against this tree.
    pub annotations: Option<&'a Value>,
    /// Host extension declarations accepted by this reader.
    pub extensions: &'a [extension::ExtensionDeclaration],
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
        crate::reader::check_annotations(&root, annotations, options.extensions)?;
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
        crate::reader::check_annotations(&root, annotations, options.extensions)?;
    }
    Ok(())
}
