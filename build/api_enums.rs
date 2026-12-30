//! Generated public discriminants from the pinned catalogs.

use super::{load, names::camel};
use serde_json::Value;
use std::fmt::Write;
use std::fs;
use std::path::Path;

/// `SPEC_COMMIT` and `NODE_TYPES` of the public library, from the pinned commit
/// and the children of `document` and `paragraph` in the tree schema.
pub(super) fn gen_package_info(dir: &Path) -> String {
    let commit = fs::read_to_string(dir.join("SOURCE_COMMIT")).unwrap_or_default();
    let schema = load(dir, "ast-schema.json");
    let types = |node: &str| -> String {
        schema["$defs"][node]["properties"]["children"]["items"]["oneOf"]
            .as_array()
            .unwrap_or_else(|| panic!("ast-schema.json: no children of {node}"))
            .iter()
            .filter_map(|e| e["$ref"].as_str()?.rsplit('/').next())
            .map(|t| format!("{t:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "pub(crate) const SPEC_COMMIT: &str = {:?};\npub(crate) const BLOCK_TYPES: &[&str] = &[{}];\npub(crate) const INLINE_TYPES: &[&str] = &[{}];\n",
        commit.trim(),
        types("document"),
        types("paragraph"),
    )
}

/// A public discriminant from the same schema that generates the typed AST.
pub(super) fn gen_node_types(schema: &Value) -> String {
    let mut variants = Vec::new();
    if let Some(defs) = schema["$defs"].as_object() {
        for definition in defs.values() {
            if let Some(name) = definition["properties"]["type"]["const"].as_str() {
                variants.push((camel(name), name.to_owned()));
            }
        }
    }
    let mut code = String::from(
        "// Generated from ast-schema.json.\n/// A node kind of the pinned AST schema.\n#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]\n#[non_exhaustive]\npub enum NodeType {\n",
    );
    for (variant, name) in &variants {
        let _ = writeln!(
            code,
            "    /// The `{name}` AST node.\n    #[serde(rename = {name:?})]\n    {variant},"
        );
    }
    code.push_str("}\nimpl NodeType {\n    /// The AST wire spelling.\n    #[must_use]\n    pub const fn as_str(self) -> &'static str {\n        match self {\n");
    for (variant, name) in &variants {
        let _ = writeln!(code, "            Self::{variant} => {name:?},");
    }
    code.push_str("        }\n    }\n}\nimpl std::str::FromStr for NodeType {\n    type Err = crate::api::Error;\n    fn from_str(name: &str) -> Result<Self, Self::Err> {\n        match name {\n");
    for (variant, name) in &variants {
        let _ = writeln!(code, "            {name:?} => Ok(Self::{variant}),");
    }
    code.push_str("            _ => Err(crate::api::Error::option(\"nodeType\", format!(\"unknown node type {name}\"))),\n        }\n    }\n}\nimpl std::fmt::Display for NodeType {\n    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n        f.write_str(self.as_str())\n    }\n}\n");
    code
}

/// Names added after 0.2.3, in the order they came. Their variants stand last, so that the discriminants of the
/// published ones stay; append only.
const ADDED_EXTENSIONS: &[&str] = &["carve.tableChart"];

/// Named standard extension choices from the pinned extension catalog.
pub(super) fn gen_standard_extensions(catalog: &Value) -> String {
    let mut names: Vec<_> = catalog["extensions"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row.get("parent").is_none())
        .filter_map(|row| row["name"].as_str())
        .chain([
            "carve.inlineFootnotesToParentheses",
            "carve.linkPolicy",
            "carve.references",
        ])
        .map(|name| (camel(name.trim_start_matches("carve.")), name.to_owned()))
        .collect();
    let added = |name: &str| ADDED_EXTENSIONS.iter().position(|row| *row == name);
    names.sort_by(|left, right| (added(&left.1), &left.1).cmp(&(added(&right.1), &right.1)));
    names.dedup_by(|left, right| left.1 == right.1);
    let mut code = String::from(
        "// Generated from extensions.json.\n/// A standard extension of the pinned catalog.\n#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\n#[non_exhaustive]\npub enum StandardExtension {\n",
    );
    for (variant, name) in &names {
        let _ = writeln!(code, "    /// The `{name}` extension.\n    {variant},");
    }
    code.push_str("}\nimpl StandardExtension {\n    /// The qualified extension name.\n    #[must_use]\n    pub const fn as_str(&self) -> &'static str {\n        match self {\n");
    for (variant, name) in &names {
        let _ = writeln!(code, "            Self::{variant} => {name:?},");
    }
    code.push_str("        }\n    }\n}\nimpl AsRef<str> for StandardExtension {\n    fn as_ref(&self) -> &str {\n        self.as_str()\n    }\n}\nimpl std::str::FromStr for StandardExtension {\n    type Err = crate::api::Error;\n    fn from_str(name: &str) -> Result<Self, Self::Err> {\n        match name {\n");
    for (variant, name) in &names {
        let _ = writeln!(code, "            {name:?} => Ok(Self::{variant}),");
    }
    code.push_str("            _ => Err(crate::api::Error::option(\"extensions\", format!(\"{name} is not a standard extension\"))),\n        }\n    }\n}\nimpl TryFrom<&str> for StandardExtension {\n    type Error = crate::api::Error;\n    fn try_from(name: &str) -> Result<Self, Self::Error> {\n        name.parse()\n    }\n}\nimpl TryFrom<String> for StandardExtension {\n    type Error = crate::api::Error;\n    fn try_from(name: String) -> Result<Self, Self::Error> {\n        name.parse()\n    }\n}\nimpl TryFrom<&String> for StandardExtension {\n    type Error = crate::api::Error;\n    fn try_from(name: &String) -> Result<Self, Self::Error> {\n        name.parse()\n    }\n}\nimpl std::fmt::Display for StandardExtension {\n    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n        f.write_str(self.as_str())\n    }\n}\n");
    code
}
