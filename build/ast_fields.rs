const COMMON: [&str; 8] = [
    "type", "attrs", "data", "pos", "segments", "metadata", "dir", "lang",
];

enum FieldKind {
    Nodes,
    NodeBox,
    Str,
    Int,
    Num,
    Bool,
    Enum(Vec<String>),
    Strings,
    Json,
    /// A schema-defined owned value; the arena keeps its borrowed wire value.
    Typed(&'static str),
    Marker,
    Task,
    /// An extension node field with a hand-written type in `src/ast/extension.rs`.
    Ext(Ext),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ext {
    Slots,
    Source,
    Payload,
    Props,
}

fn is_node_list(p: &Value) -> bool {
    let Some(items) = p.get("items") else {
        return false;
    };
    if let Some(r) = items.get("$ref").and_then(Value::as_str) {
        return r.starts_with("#/$defs/");
    }
    items
        .get("oneOf")
        .and_then(Value::as_array)
        .is_some_and(|a| {
            a.iter().all(|x| {
                x.get("$ref")
                    .and_then(Value::as_str)
                    .is_some_and(|r| r.starts_with("#/$defs/"))
            })
        })
}

fn field_kind(name: &str, p: &Value) -> FieldKind {
    if name == "marker" {
        return FieldKind::Marker;
    }
    if name == "task" {
        return FieldKind::Task;
    }
    let object = p.get("type").and_then(Value::as_str) == Some("object");
    match name {
        "slots" if object => return FieldKind::Ext(Ext::Slots),
        "source" if object => return FieldKind::Ext(Ext::Source),
        "props" if object => return FieldKind::Ext(Ext::Props),
        "payload" if p.get("type").and_then(Value::as_str) == Some("array") => {
            return FieldKind::Ext(Ext::Payload);
        }
        _ => {}
    }
    if p.get("$ref")
        .and_then(Value::as_str)
        .is_some_and(|r| r.starts_with("#/$defs/"))
    {
        return FieldKind::NodeBox;
    }
    if let Some(values) = p.get("enum").and_then(Value::as_array) {
        return FieldKind::Enum(
            values
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect(),
        );
    }
    if let Some(c) = p.get("const") {
        return if c.is_boolean() {
            FieldKind::Bool
        } else {
            FieldKind::Str
        };
    }
    field_kind_from_type(p)
}

fn field_kind_from_type(p: &Value) -> FieldKind {
    match p.get("type").and_then(Value::as_str) {
        Some("array") if is_node_list(p) => FieldKind::Nodes,
        Some("array") => {
            let items = p.get("items").cloned().unwrap_or(Value::Null);
            let scalar = items.get("type").and_then(Value::as_str) == Some("string")
                || items.get("enum").is_some();
            if scalar {
                FieldKind::Strings
            } else {
                FieldKind::Json
            }
        }
        Some("string") => FieldKind::Str,
        Some("integer") => FieldKind::Int,
        Some("number") => FieldKind::Num,
        Some("boolean") => FieldKind::Bool,
        _ => FieldKind::Json,
    }
}

struct Field {
    json: String,
    rust: String,
    required: bool,
    /// One of the common fields only a deserialized tree carries (`RARE`).
    rare: bool,
    common: bool,
    kind: FieldKind,
    /// The Rust name of the field's enum type.
    enum_ty: Option<String>,
}

/// The two families of tree types: the arena tree the engine builds and the
/// owned tree for callers that keep or deserialize one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fam {
    Arena,
    Owned,
}

impl Fam {
    /// The path of a hand-written value type of the family.
    fn hand(self, name: &str) -> String {
        match self {
            Fam::Arena => format!("crate::ast::{name}<'a>"),
            Fam::Owned => format!("crate::ast::owned::{name}"),
        }
    }
}

fn rust_ident(name: &str) -> String {
    let s = snake(name);
    match s.as_str() {
        "type" | "box" | "ref" | "match" | "mod" | "use" | "where" => format!("r#{s}"),
        _ => s,
    }
}

struct NodeDef {
    name: String,
    ty: String,
    fields: Vec<Field>,
}

fn string_set(v: Option<&Value>) -> BTreeSet<String> {
    v.and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn node_defs(defs: &Map<String, Value>, enums: &mut String) -> Vec<NodeDef> {
    let mut out = Vec::new();
    for (name, def) in defs {
        let ty = camel(name);
        let props = def
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let required = string_set(def.get("required"));
        let fields = collect_fields(&ty, &props, &required, enums);
        out.push(NodeDef {
            name: name.clone(),
            ty,
            fields,
        });
    }
    out
}

/// The arena tree (`ast_gen.rs`), the owned tree (`ast_owned_gen.rs`), the
/// converters between them (`ast_conv_gen.rs`) and the lint view of the arena
/// tree (`ast_view_gen.rs`).
pub(super) fn gen_ast(schema: &Value, slots: &Value) -> [String; 4] {
    let defs = schema
        .get("$defs")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let head = "// @generated by build.rs from spec-data/ast-schema.json and node-slots.json.\n\n";
    let mut enums = String::new();
    let nodes = node_defs(&defs, &mut enums);
    let mut arena = String::from(head);
    let mut owned = String::from(head);
    let mut conv = String::from(head);
    for n in &nodes {
        write_struct(&mut arena, n, Fam::Arena);
        write_struct(&mut owned, n, Fam::Owned);
        write_conv(&mut conv, n);
    }
    arena.push_str(&enums);
    write_node_enum(&mut arena, &nodes, Fam::Arena);
    write_node_enum(&mut owned, &nodes, Fam::Owned);
    write_node_conv(&mut conv, &nodes);
    write_slots(&mut arena, &defs, slots, Fam::Arena);
    write_slots(&mut owned, &defs, slots, Fam::Owned);
    let mut view = String::from(head);
    for n in &nodes {
        write_view(&mut view, n);
    }
    write_node_view(&mut view, &nodes);
    [arena, owned, conv, view]
}

// ---------------------------------------------------------------- lint view

/// The view of a field `x` (a reference to the field's value without its `Option`), as serde writes it.
fn view_expr(f: &Field) -> String {
    match &f.kind {
        FieldKind::Nodes => "V::Nodes(x)".into(),
        FieldKind::NodeBox => "V::Node(x)".into(),
        FieldKind::Str => "V::Str(x)".into(),
        FieldKind::Strings => "V::Strs(x)".into(),
        FieldKind::Int => "V::Int(*x)".into(),
        FieldKind::Num => "V::num(*x)".into(),
        FieldKind::Bool => "V::Bool(*x)".into(),
        FieldKind::Enum(_) => "V::Str(x.as_str())".into(),
        FieldKind::Typed(name) => typed_view_expr(name).into(),
        FieldKind::Json => json_view_expr(&f.json).into(),
        FieldKind::Marker => "V::Marker(x)".into(),
        FieldKind::Task => "V::Task(x)".into(),
        FieldKind::Ext(ext) => ext_view(*ext).into(),
    }
}

fn json_view_expr(name: &str) -> &'static str {
    match name {
        "attrs" => "V::Attrs(x)",
        "pos" => "V::Pos(x)",
        "segments" => "V::Segments(x)",
        _ => "V::Json(x)",
    }
}

fn typed_view_expr(name: &str) -> &'static str {
    match name {
        "Dir" => "V::Str(x)",
        "Stages" => "V::Strs(x)",
        _ => "V::Json(x)",
    }
}

const fn ext_view(ext: Ext) -> &'static str {
    match ext {
        Ext::Slots => "V::Slots(x)",
        Ext::Source => "V::Source(x)",
        Ext::Payload => "V::Payload(x)",
        Ext::Props => "V::Map(x)",
    }
}

/// `view_get` and `view_each` of a node struct: its JSON keys, `type` included, in `serde_json` map order.
fn write_view(out: &mut String, n: &NodeDef) {
    let ty = &n.ty;
    let mut fields: Vec<&Field> = n.fields.iter().collect();
    fields.sort_by(|a, b| a.json.cmp(&b.json));
    // The keys grouped by their first byte, so a lookup compares only the keys that can match.
    let mut arms: BTreeMap<u8, Vec<(String, String)>> = BTreeMap::new();
    arms.entry(b't')
        .or_default()
        .push(("type".into(), format!("Some(V::Str({:?}))", n.name)));
    for f in &fields {
        let get = if f.required {
            format!("Some({{ let x = &self.{}; {} }})", f.rust, view_expr(f))
        } else {
            format!("self.{}.as_ref().map(|x| {})", f.rust, view_expr(f))
        };
        let first = f.json.as_bytes().first().copied().unwrap_or(0);
        arms.entry(first).or_default().push((f.json.clone(), get));
    }
    let _ = writeln!(
        out,
        "impl<'a> {ty}<'a> {{\n    pub(crate) fn view_get(&'a self, key: &str) -> Option<V<'a>> {{\n        match key.as_bytes().first() {{"
    );
    for (first, keys) in &arms {
        let _ = writeln!(out, "            Some({first}) => match key {{");
        for (key, get) in keys {
            let _ = writeln!(out, "                {key:?} => {get},");
        }
        let _ = writeln!(out, "                _ => None,\n            }},");
    }
    let _ = writeln!(
        out,
        "            _ => None,\n        }}\n    }}\n\n    pub(crate) fn view_each(&'a self, f: &mut dyn FnMut(&'a str, V<'a>)) {{"
    );
    let mut keys: Vec<(&str, Option<&Field>)> =
        fields.iter().map(|f| (f.json.as_str(), Some(*f))).collect();
    keys.push(("type", None));
    keys.sort_by(|a, b| a.0.cmp(b.0));
    write_view_each_fields(out, n, &keys);
    // `view_zip`: the keys of two nodes of this type in `view_each` order, each with the
    // value of either side; a key absent on both sides is skipped.
    let _ = writeln!(
        out,
        "    }}\n\n    pub(crate) fn view_zip<'b>(&'a self, o: &'b {ty}<'b>, f: &mut dyn FnMut(&'static str, Option<V<'a>>, Option<V<'b>>)) {{"
    );
    write_view_zip_fields(out, n, ty, &keys);
    let _ = writeln!(out, "    }}\n}}\n");
}

fn write_view_each_fields(out: &mut String, n: &NodeDef, keys: &[(&str, Option<&Field>)]) {
    for (index, &(key, f)) in keys.iter().enumerate() {
        if keys.len() > 12 && index == keys.len() / 2 {
            let _ = writeln!(
                out,
                "        self.view_each_rest(f);\n    }}\n\n    fn view_each_rest(&'a self, f: &mut dyn FnMut(&'a str, V<'a>)) {{"
            );
        }
        match f {
            None => {
                let _ = writeln!(out, "        f(\"type\", V::Str({:?}));", n.name);
            }
            Some(f) if f.required => {
                let _ = writeln!(
                    out,
                    "        {{ let x = &self.{}; f({key:?}, {}); }}",
                    f.rust,
                    view_expr(f)
                );
            }
            Some(f) => {
                let _ = writeln!(
                    out,
                    "        if let Some(x) = &self.{} {{ f({key:?}, {}); }}",
                    f.rust,
                    view_expr(f)
                );
            }
        }
    }
}

fn write_view_zip_fields(out: &mut String, n: &NodeDef, ty: &str, keys: &[(&str, Option<&Field>)]) {
    for (index, &(key, f)) in keys.iter().enumerate() {
        if keys.len() > 12 && index == keys.len() / 2 {
            let _ = writeln!(
                out,
                "        self.view_zip_rest(o, f);\n    }}\n\n    fn view_zip_rest<'b>(&'a self, o: &'b {ty}<'b>, f: &mut dyn FnMut(&'static str, Option<V<'a>>, Option<V<'b>>)) {{"
            );
        }
        match f {
            None => {
                let _ = writeln!(
                    out,
                    "        f(\"type\", Some(V::Str({0:?})), Some(V::Str({0:?})));",
                    n.name
                );
            }
            Some(f) if f.required => {
                let _ = writeln!(
                    out,
                    "        f({key:?}, Some({{ let x = &self.{0}; {1} }}), Some({{ let x = &o.{0}; {1} }}));",
                    f.rust,
                    view_expr(f)
                );
            }
            Some(f) => {
                let _ = writeln!(
                    out,
                    "        if self.{0}.is_some() || o.{0}.is_some() {{ f({key:?}, self.{0}.as_ref().map(|x| {1}), o.{0}.as_ref().map(|x| {1})); }}",
                    f.rust,
                    view_expr(f)
                );
            }
        }
    }
}

fn write_node_view(out: &mut String, nodes: &[NodeDef]) {
    out.push_str("impl<'a> Node<'a> {\n    pub(crate) fn view_get(&'a self, key: &str) -> Option<V<'a>> {\n        match self {\n");
    for n in nodes {
        let _ = writeln!(out, "            Self::{}(n) => n.view_get(key),", n.ty);
    }
    out.push_str("        }\n    }\n\n    pub(crate) fn view_each(&'a self, f: &mut dyn FnMut(&'a str, V<'a>)) {\n        match self {\n");
    for n in nodes {
        let _ = writeln!(out, "            Self::{}(n) => n.view_each(f),", n.ty);
    }
    out.push_str("        }\n    }\n\n    /// [`view_zip`] of two nodes of one type; false, without a call, for two types.\n    pub(crate) fn view_zip<'b>(&'a self, o: &'b Node<'b>, f: &mut dyn FnMut(&'static str, Option<V<'a>>, Option<V<'b>>)) -> bool {\n        match (self, o) {\n");
    for n in nodes {
        let _ = writeln!(
            out,
            "            (Self::{0}(a), Node::{0}(b)) => {{ a.view_zip(b, f); true }}",
            n.ty
        );
    }
    out.push_str("            _ => false,\n        }\n    }\n}\n");
}

fn collect_fields(
    ty: &str,
    props: &Map<String, Value>,
    required: &BTreeSet<String>,
    enums: &mut String,
) -> Vec<Field> {
    let mut fields = Vec::new();
    for (pname, p) in props {
        if pname == "type" {
            continue;
        }
        let common = COMMON.contains(&pname.as_str());
        let typed = match (ty, pname.as_str()) {
            (_, "metadata") => Some("Metadata"),
            (_, "dir") => Some("Dir"),
            ("Document", "extensions") => Some("ExtensionDeclarations"),
            ("Document", "resources") => Some("Resources"),
            ("Document", "stages") => Some("Stages"),
            ("Include", "options") => Some("IncludeOptions"),
            ("Citation", "locator") => Some("CitationLocator"),
            _ => None,
        };
        let kind = if let Some(name) = typed {
            FieldKind::Typed(name)
        } else if common {
            common_kind(pname)
        } else {
            field_kind(pname, p)
        };
        let enum_ty = if let FieldKind::Enum(values) = &kind {
            let ename = format!("{ty}{}", camel(pname));
            write_enum(enums, &ename, values);
            Some(ename)
        } else {
            None
        };
        fields.push(Field {
            json: pname.clone(),
            rust: rust_ident(pname),
            required: required.contains(pname),
            rare: common && RARE.contains(&pname.as_str()),
            common,
            kind,
            enum_ty,
        });
    }
    fields
}

/// The common fields only a deserialized tree carries.
const RARE: [&str; 5] = ["attrs", "data", "dir", "metadata", "segments"];

fn common_kind(name: &str) -> FieldKind {
    match name {
        "dir" | "lang" => FieldKind::Str,
        _ => FieldKind::Json,
    }
}

fn common_type(name: &str, fam: Fam) -> String {
    match (name, fam) {
        ("attrs", Fam::Arena) => "&'a crate::ast::Attrs<'a>".into(),
        ("attrs", Fam::Owned) => "crate::ast::owned::Attrs".into(),
        ("pos", Fam::Arena) => "crate::ast::Pos".into(),
        ("pos", Fam::Owned) => "crate::ast::owned::Pos".into(),
        ("segments", Fam::Arena) => "&'a [crate::ast::Pos]".into(),
        ("segments", Fam::Owned) => "[crate::ast::owned::Pos]".into(),
        (_, Fam::Arena) => "&'a serde_json::Value".into(),
        (_, Fam::Owned) => "serde_json::Value".into(),
    }
}

fn typed_type(name: &str, fam: Fam) -> String {
    match (name, fam) {
        ("Dir", Fam::Arena) => "&'a str".into(),
        ("Stages", Fam::Arena) => "&'a [&'a str]".into(),
        (_, Fam::Arena) => "&'a serde_json::Value".into(),
        ("ExtensionDeclarations", Fam::Owned) => "Vec<crate::api::ExtensionDeclaration>".into(),
        ("Resources", Fam::Owned) => "Vec<crate::ast::owned::Resource>".into(),
        ("Stages", Fam::Owned) => "Vec<crate::ast::owned::Stage>".into(),
        (_, Fam::Owned) => format!("crate::ast::owned::{name}"),
    }
}

/// The Rust type of a field without its `Option`.
fn base_type(f: &Field, fam: Fam) -> String {
    let arena = fam == Fam::Arena;
    let base = match &f.kind {
        FieldKind::Nodes | FieldKind::NodeBox | FieldKind::Str | FieldKind::Strings => {
            plain_type(&f.kind, arena).to_string()
        }
        FieldKind::Int => "i64".to_string(),
        FieldKind::Num => "f64".to_string(),
        FieldKind::Bool => "bool".to_string(),
        FieldKind::Json if f.common => common_type(&f.json, fam),
        FieldKind::Json => common_type("", fam),
        FieldKind::Typed(name) => typed_type(name, fam),
        FieldKind::Marker => fam.hand("Marker"),
        FieldKind::Task => fam.hand("Task"),
        FieldKind::Ext(ext) => ext_type(*ext, fam).into(),
        FieldKind::Enum(_) => format!("crate::ast::{}", f.enum_ty.as_deref().unwrap_or("")),
    };
    // Owned: the fields the engine never sets are boxed, so each node is smaller.
    if f.rare && !arena {
        format!("Box<{base}>")
    } else {
        base
    }
}

/// The Rust type of an extension field, by family (`src/ast/extension.rs`).
const fn ext_type(ext: Ext, fam: Fam) -> &'static str {
    match (ext, fam) {
        (Ext::Slots, Fam::Arena) => "&'a mut [crate::ast::ExtensionSlot<'a>]",
        (Ext::Slots, Fam::Owned) => "crate::ast::owned::ExtensionSlots",
        (Ext::Source, Fam::Arena) => "&'a crate::ast::ExtensionSource<'a>",
        (Ext::Source, Fam::Owned) => "crate::ast::owned::ExtensionSource",
        (Ext::Payload, Fam::Arena) => "&'a [crate::ast::ExtensionPayload<'a>]",
        (Ext::Payload, Fam::Owned) => "Vec<crate::ast::owned::ExtensionPayload>",
        (Ext::Props, Fam::Arena) => "&'a serde_json::Map<String, serde_json::Value>",
        (Ext::Props, Fam::Owned) => "serde_json::Map<String, serde_json::Value>",
    }
}

/// The types that differ between the families only by borrowing.
fn plain_type(kind: &FieldKind, arena: bool) -> &'static str {
    let (a, o) = match kind {
        FieldKind::Nodes => ("&'a mut [Node<'a>]", "crate::ast::owned::Children"),
        FieldKind::NodeBox => ("&'a mut Node<'a>", "Box<Node>"),
        FieldKind::Strings => ("&'a [&'a str]", "Vec<String>"),
        _ => ("&'a str", "crate::ast::owned::Str"),
    };
    if arena {
        a
    } else {
        o
    }
}

fn field_type(f: &Field, fam: Fam) -> String {
    let base = base_type(f, fam);
    if f.required {
        base
    } else {
        format!("Option<{base}>")
    }
}

fn serde_attrs(f: &Field, fam: Fam) -> Vec<String> {
    let mut attrs = Vec::new();
    if f.json != f.rust.trim_start_matches("r#") {
        attrs.push(format!("rename = {:?}", f.json));
    }
    let owned = fam == Fam::Owned;
    if !owned && matches!(f.kind, FieldKind::Ext(Ext::Slots)) {
        attrs.push("serialize_with = \"crate::ast::extension::serialize_slots\"".into());
    }
    if !owned && f.required && f.json == "children" && matches!(f.kind, FieldKind::Nodes) {
        attrs.push("serialize_with = \"crate::ast::deep::serialize_children\"".into());
    }
    if !f.required {
        if owned {
            attrs.push("default".into());
        }
        attrs.push("skip_serializing_if = \"Option::is_none\"".into());
    } else if owned && matches!(f.kind, FieldKind::Nodes) {
        attrs.push("default".into());
    }
    attrs
}

fn write_enum(out: &mut String, name: &str, values: &[String]) {
    // The schema may group newly added spellings with related values. Keep the
    // public 0.2.0 discriminants stable when generating this Rust enum.
    const SMART_020: &[&str] = &[
        "not_equal",
        "trademark",
        "plus_minus",
        "rightwards_arrow",
        "ellipsis",
        "leftwards_arrow",
        "left_right_arrow",
        "less_than_or_equal",
        "leftwards_double_arrow",
        "left_right_double_arrow",
        "rightwards_double_arrow",
        "greater_than_or_equal",
        "left_double_quote",
        "left_single_quote",
        "right_double_quote",
        "right_single_quote",
        "apostrophe",
        "em_dash",
        "en_dash",
    ];
    let mut ordered = values.to_vec();
    if name == "SmartPunctuationKind" {
        ordered.sort_by_key(|value| {
            SMART_020
                .iter()
                .position(|old| *old == value)
                .unwrap_or(usize::MAX)
        });
    }
    let values = &ordered;
    let _ = writeln!(
        out,
        concat!(
            "#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]\n",
            "#[non_exhaustive]\npub enum {name} {{"
        ),
        name = name,
    );
    for (i, v) in values.iter().enumerate() {
        let default = if i == 0 { "#[default]\n    " } else { "" };
        let _ = writeln!(
            out,
            "    {default}#[serde(rename = {v:?})]\n    {},",
            camel(v)
        );
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl {name} {{\n    #[must_use]\n    pub const fn as_str(self) -> &'static str {{\n        match self {{"
    );
    for v in values {
        let _ = writeln!(out, "            Self::{} => {v:?},", camel(v));
    }
    let _ = writeln!(
        out,
        concat!(
            "        }}\n    }}\n\n    /// The value the schema spells `name`.\n    #[must_use]\n",
            "    pub fn from_name(name: &str) -> Option<Self> {{\n        match name {{",
        )
    );
    for v in values {
        let _ = writeln!(out, "            {v:?} => Some(Self::{}),", camel(v));
    }
    let _ = writeln!(out, "            _ => None,\n        }}\n    }}\n}}\n");
}
