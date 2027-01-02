/// Whether the node has an identity, which no serialized tree holds (`src/ast/identity.rs`).
fn has_identity(n: &NodeDef) -> bool {
    matches!(n.ty.as_str(), "BlockExtension" | "InlineExtension")
}

fn write_struct(out: &mut String, n: &NodeDef, fam: Fam) {
    let (name, ty) = (&n.name, &n.ty);
    let (derive, generics) = match fam {
        Fam::Arena => ("Debug, Default, PartialEq, serde::Serialize", "<'a>"),
        Fam::Owned => ("Debug, Clone, Default, PartialEq", ""),
    };
    let _ = writeln!(
        out,
        "/// The `{name}` node.\n#[derive({derive})]\n#[non_exhaustive]\npub struct {ty}{generics} {{"
    );
    for f in &n.fields {
        if fam == Fam::Arena {
            write_serde_attrs(out, &serde_attrs(f, fam));
        }
        let _ = writeln!(out, "    pub {}: {},", f.rust, field_type(f, fam));
    }
    if has_identity(n) {
        out.push_str(match fam {
            Fam::Arena => "    #[serde(skip)]\n    pub(crate) identity: crate::ast::identity::LazyIdentity,\n",
            Fam::Owned => "    pub(crate) identity: crate::ast::identity::OwnedIdentity,\n",
        });
    }
    let _ = writeln!(out, "}}\n");
    if fam == Fam::Owned {
        write_wire_mirror(out, n);
    }
    if fam == Fam::Arena {
        // The bump allocator runs no destructors: a node type must own no heap memory.
        let _ = writeln!(
            out,
            "const _: () = assert!(!std::mem::needs_drop::<{ty}<'static>>());\n"
        );
    }
}

fn write_serde_attrs(out: &mut String, attrs: &[String]) {
    if !attrs.is_empty() {
        let _ = writeln!(out, "    #[serde({})]", attrs.join(", "));
    }
}

/// Fields whose owned type has no serde impl of its own (`wire.rs`).
fn wire_field(f: &Field) -> bool {
    matches!(
        f.kind,
        FieldKind::Nodes | FieldKind::NodeBox | FieldKind::Marker | FieldKind::Task
    ) || matches!(
        f.kind,
        FieldKind::Ext(Ext::Slots | Ext::Source | Ext::Payload)
    ) || matches!(f.json.as_str(), "attrs" | "pos" | "segments")
}

/// The private serde `remote` mirror the engine reads and writes an owned node through.
fn write_wire_mirror(out: &mut String, n: &NodeDef) {
    let ty = &n.ty;
    let _ = writeln!(
        out,
        "#[derive(serde::Serialize, serde::Deserialize)]\n#[serde(remote = \"{ty}\", deny_unknown_fields)]\nstruct {ty}Wire {{"
    );
    for f in &n.fields {
        let mut attrs = serde_attrs(f, Fam::Owned);
        if wire_field(f) {
            attrs.push("with = \"super::wire\"".into());
        }
        write_serde_attrs(out, &attrs);
        let _ = writeln!(out, "    {}: {},", f.rust, field_type(f, Fam::Owned));
    }
    if has_identity(n) {
        out.push_str("    #[serde(skip)]\n    identity: crate::ast::identity::OwnedIdentity,\n");
    }
    let _ = writeln!(out, "}}\n\nsuper::wire::remote!({ty} => {ty}Wire);\n");
}

fn write_node_enum(out: &mut String, nodes: &[NodeDef], fam: Fam) {
    let (derive, node, head) = match fam {
        Fam::Arena => ("Debug, PartialEq, serde::Serialize", "Node<'a>", "Node<'_>"),
        Fam::Owned => ("Debug, Clone, PartialEq", "Node", "Node"),
    };
    let tag = if fam == Fam::Arena {
        "#[serde(tag = \"type\")]\n"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "/// Every node type of the 2.0 contract (C2-A-050).\n#[derive({derive})]\n{tag}#[non_exhaustive]\npub enum {node} {{"
    );
    for n in nodes {
        let inner = match fam {
            Fam::Arena => format!("&'a mut {}<'a>", n.ty),
            Fam::Owned => format!("Box<{}>", n.ty),
        };
        if fam == Fam::Arena {
            let _ = writeln!(out, "    #[serde(rename = {:?})]", n.name);
        }
        let _ = writeln!(out, "    {}({inner}),", n.ty);
    }
    let _ = writeln!(
        out,
        concat!(
            "}}\n\nimpl {head} {{\n    /// The node type name as the schema spells it.\n    #[must_use]\n",
            "    #[inline]\n    pub const fn type_name(&self) -> &'static str {{\n        match self {{"
        ),
        head = head
    );
    for n in nodes {
        let _ = writeln!(out, "            Self::{}(_) => {:?},", n.ty, n.name);
    }
    out.push_str("        }\n    }\n}\n\n");
    if fam == Fam::Owned {
        write_node_wire(out, nodes);
        write_node_tag_dispatch(out, nodes);
    } else {
        write_node_kind(out, nodes);
    }
}

/// `NodeKind`: one variant per schema node type plus `Unknown`, the writer's dispatch key. A node
/// added to the schema adds a variant, so every exhaustive writer match fails to build until it is handled.
fn write_node_kind(out: &mut String, nodes: &[NodeDef]) {
    out.push_str(concat!(
        "/// The type of a node as the writer dispatches on it; `Unknown` is a supplied value whose\n",
        "/// `type` is missing or names no schema node.\n",
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]\npub(crate) enum NodeKind {\n"
    ));
    for n in nodes {
        let _ = writeln!(out, "    {},", n.ty);
    }
    out.push_str(concat!(
        "    Unknown,\n}\n\nimpl NodeKind {\n",
        "    /// The number of kinds, `Unknown` included; `kind as usize` indexes a table of this length.\n",
        "    pub(crate) const COUNT: usize = Self::Unknown as usize + 1;\n\n",
        "    /// The kind the type name `name` spells.\n    #[must_use]\n",
        "    pub(crate) fn from_name(name: &str) -> Self {\n        match name {\n"
    ));
    for n in nodes {
        let _ = writeln!(out, "            {:?} => Self::{},", n.name, n.ty);
    }
    out.push_str(concat!(
        "            _ => Self::Unknown,\n        }\n    }\n}\n\n",
        "impl Node<'_> {\n    /// The kind of the node.\n    #[must_use]\n    #[inline]\n",
        "    pub(crate) const fn kind(&self) -> NodeKind {\n        match self {\n"
    ));
    for n in nodes {
        let _ = writeln!(out, "            Self::{0}(_) => NodeKind::{0},", n.ty);
    }
    out.push_str("        }\n    }\n}\n\n");
}

/// The private mirror the owned `Node` serializes through; `node_de.rs` decodes it.
fn write_node_wire(out: &mut String, nodes: &[NodeDef]) {
    out.push_str(concat!(
        "#[derive(serde::Serialize)]\n#[serde(remote = \"Node\", tag = \"type\")]\n",
        "pub(super) enum NodeWire {\n"
    ));
    for n in nodes {
        let _ = writeln!(
            out,
            "    #[serde(rename = {:?})]\n    {}(#[serde(serialize_with = \"super::wire::serialize\")] Box<{}>),",
            n.name, n.ty, n.ty
        );
    }
    out.push_str("}\n\n");
}

/// The tag lookup and per-variant decode the owned `Node` deserializer in `src/ast.rs` calls.
fn write_node_tag_dispatch(out: &mut String, nodes: &[NodeDef]) {
    out.push_str("/// Every node type name, in tag index order.\npub(crate) const NODE_TYPES: &[&str] = &[\n");
    for n in nodes {
        let _ = writeln!(out, "    {:?},", n.name);
    }
    out.push_str(concat!(
        "];\n\nimpl Node {\n    /// The index of the node type `name` in [`NODE_TYPES`].\n",
        "    pub(crate) fn tag_index(name: &str) -> Option<u16> {\n        match name {\n"
    ));
    for (i, n) in nodes.iter().enumerate() {
        let _ = writeln!(out, "            {:?} => Some({i}),", n.name);
    }
    out.push_str(concat!(
        "            _ => None,\n        }\n    }\n\n",
        "    /// Decodes the variant at tag `index` from the node's other fields.\n",
        "    pub(crate) fn from_tagged_map<'de, A: serde::de::MapAccess<'de>>(\n",
        "        index: u16,\n        map: A,\n    ) -> Result<Self, A::Error> {\n",
        "        let de = serde::de::value::MapAccessDeserializer::new(map);\n",
        "        match index {\n"
    ));
    for (i, n) in nodes.iter().enumerate() {
        let _ = writeln!(
            out,
            "            {i} => <Box<{0}> as super::Wire>::de(de).map(Self::{0}),",
            n.ty
        );
    }
    out.push_str(concat!(
        "            _ => Err(serde::de::Error::custom(\"node tag index out of range\")),\n",
        "        }\n    }\n}\n\n"
    ));
}

// ---------------------------------------------------------------- converters

/// Whether an optional arena field is read through `as_ref`: it is not `Copy`.
const fn by_ref(kind: &FieldKind) -> bool {
    matches!(
        kind,
        FieldKind::Nodes | FieldKind::NodeBox | FieldKind::Ext(Ext::Slots)
    )
}

fn copy_kind(f: &Field) -> bool {
    matches!(
        f.kind,
        FieldKind::Int | FieldKind::Num | FieldKind::Bool | FieldKind::Enum(_)
    )
}

/// The expression that copies a field of an owned node into the arena `a`.
fn to_arena_expr(f: &Field) -> String {
    let x = format!("self.{}", f.rust);
    if copy_kind(f) {
        return x;
    }
    // `r` is a reference to the value, `m` the value as a method receiver.
    let one = |r: &str, m: &str| -> String {
        match &f.kind {
            FieldKind::Nodes => format!("a.nodes_from({r})"),
            FieldKind::NodeBox => format!("a.alloc({m}.in_arena(a))"),
            FieldKind::Str => format!("a.str({r})"),
            FieldKind::Strings => format!("a.strs({r})"),
            FieldKind::Typed(name) => typed_to_arena_expr(name, r, m),
            FieldKind::Json => json_to_arena_expr(&f.json, r),
            FieldKind::Ext(ext) => ext_to_arena(*ext, r, m),
            _ => format!("{m}.in_arena(a)"),
        }
    };
    if f.json == "pos" {
        format!("{x}.as_ref().map(|p| p.in_arena(a))")
    } else if f.required {
        one(&format!("&{x}"), &x)
    } else if f.rare {
        format!("{x}.as_deref().map(|v| {})", one("v", "v"))
    } else {
        format!("{x}.as_ref().map(|v| {})", one("v", "v"))
    }
}

fn json_to_arena_expr(name: &str, reference: &str) -> String {
    match name {
        "attrs" => format!("a.attrs({reference})"),
        "segments" => format!("a.positions({reference})"),
        _ => format!("a.value({reference})"),
    }
}

fn typed_to_arena_expr(name: &str, reference: &str, receiver: &str) -> String {
    match name {
        "Dir" => format!("{receiver}.as_str()"),
        "Stages" => format!(
            "a.strs(&{receiver}.iter().map(|stage| stage.as_str().to_owned()).collect::<Vec<_>>())"
        ),
        _ => format!("crate::ast::owned::typed_to_arena_json(a, {reference})"),
    }
}

fn ext_to_arena(ext: Ext, r: &str, m: &str) -> String {
    match ext {
        Ext::Slots => format!("{m}.in_arena(a)"),
        Ext::Source => format!("&*a.alloc({m}.in_arena(a))"),
        Ext::Payload => format!("crate::ast::extension::payloads_in_arena({r}, a)"),
        Ext::Props => format!("a.map({r})"),
    }
}

fn ext_to_owned(ext: Ext, v: &str) -> String {
    match ext {
        Ext::Props => format!("{v}.clone()"),
        Ext::Slots => format!("crate::ast::extension::slots_owned({v}, t)"),
        Ext::Source => format!("{v}.owned_with(t)"),
        Ext::Payload => format!("crate::ast::extension::payloads_owned({v}, t)"),
    }
}

/// The owned copy of the arena value `v` of field `f`.
fn owned_value_expr(f: &Field, v: &str) -> String {
    match &f.kind {
        FieldKind::Nodes => format!("crate::ast::owned_nodes(&{v}[..], t)"),
        FieldKind::NodeBox => format!("Box::new({v}.owned_with(t))"),
        FieldKind::Str => format!("t.str({v})"),
        FieldKind::Strings => format!("{v}.iter().map(|s| (*s).to_string()).collect()"),
        FieldKind::Typed(_) => format!("crate::ast::owned::typed_from(&{v})"),
        FieldKind::Json if f.json == "segments" => {
            format!("{v}.iter().map(|p| t.pos(p)).collect::<Box<[_]>>()")
        }
        FieldKind::Json if !matches!(f.json.as_str(), "attrs" | "pos") => format!("{v}.clone()"),
        FieldKind::Ext(ext) => ext_to_owned(*ext, v),
        _ if f.json == "pos" => format!("t.pos(&{v})"),
        _ => format!("{v}.owned()"),
    }
}

/// The expression that copies a field of an arena node into an owned one.
fn to_owned_expr(f: &Field) -> String {
    let x = format!("self.{}", f.rust);
    if copy_kind(f) {
        return x;
    }
    let one = |v: &str| owned_value_expr(f, v);
    let wrap = |e: String| {
        if f.rare && f.json != "segments" {
            format!("Box::new({e})")
        } else {
            e
        }
    };
    if f.required {
        wrap(one(&x))
    } else {
        let get = if by_ref(&f.kind) { ".as_ref()" } else { "" };
        let e = wrap(one("v"));
        match e.as_str() {
            "v.clone()" => format!("{x}.cloned()"),
            _ => format!("{x}{get}.map(|v| {e})"),
        }
    }
}

fn write_conv(out: &mut String, n: &NodeDef) {
    let ty = &n.ty;
    let mut body = String::new();
    for f in &n.fields {
        let _ = writeln!(body, "            {}: {},", f.rust, to_arena_expr(f));
    }
    if has_identity(n) {
        body.push_str("            identity: self.identity.get().into(),\n");
    }
    write_in_arena(
        out,
        &format!("owned::{ty}"),
        &format!("{ty}<'a>"),
        &format!("        {ty} {{\n{body}        }}\n"),
    );
    let _ = writeln!(
        out,
        concat!(
            "impl {ty}<'_> {{\n    /// The node as an owned value.\n    #[must_use]\n",
            "    pub fn owned(&self) -> owned::{ty} {{\n        self.owned_with(&crate::owned_str::Texts::NONE)\n    }}\n\n",
            "    /// The node as an owned value, with the files `a` keeps for its positions.\n",
            "    #[allow(dead_code)]\n",
            "    pub(crate) fn owned_in(&self, a: &crate::Arena) -> owned::{ty} {{\n        self.owned_with(&crate::owned_str::Texts::of_arena(a))\n    }}\n\n",
            "    #[allow(clippy::needless_pass_by_value, unused_variables)]\n",
            "    pub(crate) fn owned_with(&self, t: &crate::owned_str::Texts<'_>) -> owned::{ty} {{\n        owned::{ty} {{"
        ),
        ty = ty
    );
    for f in &n.fields {
        let _ = writeln!(out, "            {}: {},", f.rust, to_owned_expr(f));
    }
    if has_identity(n) {
        out.push_str("            identity: self.identity.get().into(),\n");
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
}

/// `in_arena` copies an owned value into the crate-private arena, so only the
/// engine's own tests (`carve_internal`) see it as public.
fn write_in_arena(out: &mut String, owner: &str, ret: &str, body: &str) {
    for (cfg, vis) in [
        ("carve_internal", "pub"),
        ("not(carve_internal)", "pub(crate)"),
    ] {
        let _ = writeln!(
            out,
            concat!(
                "#[cfg({cfg})]\nimpl {owner} {{\n    /// Copied into an arena.\n    #[must_use]\n",
                "    {vis} fn in_arena<'a>(&self, a: &'a crate::Arena) -> {ret} {{\n{body}    }}\n}}\n"
            ),
            cfg = cfg,
            owner = owner,
            vis = vis,
            ret = ret,
            body = body,
        );
    }
}

fn write_node_conv(out: &mut String, nodes: &[NodeDef]) {
    let mut body = String::from("        match self {\n");
    for n in nodes {
        let _ = writeln!(
            body,
            "            owned::Node::{0}(n) => Node::{0}(a.alloc(n.in_arena(a))),",
            n.ty
        );
    }
    body.push_str("        }\n");
    write_in_arena(out, "owned::Node", "Node<'a>", &body);
    out.push_str(concat!(
        "impl Node<'_> {\n    /// The tree as an owned value.\n    #[must_use]\n",
        "    pub fn owned(&self) -> owned::Node {\n        self.owned_with(&crate::owned_str::Texts::NONE)\n    }\n\n",
        "    /// The tree as an owned value, with the files `a` keeps for its positions.\n",
        "    #[allow(dead_code)]\n",
        "    pub(crate) fn owned_in(&self, a: &crate::Arena) -> owned::Node {\n        self.owned_with(&crate::owned_str::Texts::of_arena(a))\n    }\n\n",
        "    pub(crate) fn owned_with(&self, t: &crate::owned_str::Texts<'_>) -> owned::Node {\n        match self {\n"
    ));
    for n in nodes {
        // An arena node built by the parser has no `pos.file`; an include gives its children theirs back.
        let stamp = if n.name == "include" {
            "crate::include::stamped_include"
        } else {
            "Box::new"
        };
        let _ = writeln!(
            out,
            "            Node::{0}(n) => owned::Node::{0}({stamp}(n.owned_with(t))),",
            n.ty
        );
    }
    out.push_str("        }\n    }\n}\n");
}
