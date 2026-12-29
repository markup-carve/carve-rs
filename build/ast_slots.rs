// ---------------------------------------------------------------- slots

/// The slot walk line of a field whose subpaths hold nodes: each typed
/// extension slot as a list, or the JSON field with its key.
fn sub_slot_walk(
    root: &str,
    props: &Map<String, Value>,
    arena: bool,
    slot: &str,
) -> Option<String> {
    let field = rust_ident(root);
    if !arena && root == "metadata" && props.contains_key(root) {
        return Some(format!(
            "if let Some(v) = &mut n.metadata {{ f({slot}::Metadata(v)); }}"
        ));
    }
    if !arena && root == "locator" && props.contains_key(root) {
        return Some(format!(
            "if let Some(v) = &mut n.locator {{ f({slot}::Locator(v)); }}"
        ));
    }
    Some(match field_kind(root, props.get(root)?) {
        FieldKind::Ext(Ext::Slots) => format!(
            "if let Some(ss) = &mut n.{field} {{ for s in ss.iter_mut() {{ f({slot}::List(&mut s.nodes)); }} }}"
        ),
        FieldKind::Json if arena => {
            format!("if n.{field}.is_some() {{ f({slot}::Json(&mut n.{field}, \"{root}\")); }}")
        }
        FieldKind::Json => {
            format!("if let Some(v) = &mut n.{field} {{ f({slot}::Json(v, \"{root}\")); }}")
        }
        _ => return None,
    })
}

/// The walk over the node-bearing slots of one node type, shared and mutable.
fn walk_bodies(
    order: &[String],
    props: &Map<String, Value>,
    required: &BTreeSet<String>,
    fam: Fam,
) -> (String, String, String) {
    let arena = fam == Fam::Arena;
    let (r, m) = if arena {
        ("&*", "&mut *")
    } else {
        ("&", "&mut ")
    };
    let (cs, cs_mut) = if arena {
        ("&**cs", "&mut **cs")
    } else {
        ("cs", "cs")
    };
    let mut body = String::new();
    let mut body_mut = String::new();
    let mut lists = String::new();
    let slot = if arena {
        "crate::ast::SlotMut"
    } else {
        "crate::ast::owned::SlotMut"
    };
    let mut opaque = BTreeSet::new();
    for path in order {
        if let Some((root, _)) = path.split_once('.') {
            if opaque.insert(root)
                && let Some(line) = sub_slot_walk(root, props, arena, slot)
            {
                let _ = writeln!(lists, "                {line}");
            }
            continue;
        }
        let Some(p) = props.get(path) else { continue };
        let field = rust_ident(path);
        let req = required.contains(path);
        match field_kind(path, p) {
            FieldKind::Nodes if req => {
                let _ = writeln!(lists, "                f({slot}::List(&mut n.{field}));");
                let _ = writeln!(body, "                for c in {r}n.{field} {{ f(c); }}");
                let _ = writeln!(
                    body_mut,
                    "                for c in {m}n.{field} {{ f(c); }}"
                );
            }
            FieldKind::Nodes => {
                let _ = writeln!(
                    lists,
                    "                if let Some(cs) = &mut n.{field} {{ f({slot}::List(cs)); }}"
                );
                let _ = writeln!(
                    body,
                    "                if let Some(cs) = &n.{field} {{ for c in {cs} {{ f(c); }} }}"
                );
                let _ = writeln!(
                    body_mut,
                    "                if let Some(cs) = &mut n.{field} {{ for c in {cs_mut} {{ f(c); }} }}"
                );
            }
            FieldKind::NodeBox => {
                let _ = writeln!(
                    lists,
                    "                if let Some(c) = &mut n.{field} {{ f({slot}::One(c)); }}"
                );
                let _ = writeln!(
                    body,
                    "                if let Some(c) = &n.{field} {{ f(c); }}"
                );
                let _ = writeln!(
                    body_mut,
                    "                if let Some(c) = &mut n.{field} {{ f(c); }}"
                );
            }
            _ => {}
        }
    }
    (body, body_mut, lists)
}

/// The match arms gathered for the accessors of `Node`.
#[derive(Default)]
struct Arms {
    id: String,
    pos: String,
    pos_mut: String,
    attrs: String,
    attrs_mut: String,
    dir: String,
    data: String,
    json: String,
    children: String,
    children_mut: String,
    children_slot: String,
    other_slots: String,
    required_slots: Vec<String>,
    wire: BTreeMap<String, Vec<String>>,
    walk: String,
    walk_mut: String,
    lists: String,
    addr: String,
}

/// The signatures of the accessors that differ between the families.
struct Sigs {
    head: &'static str,
    attrs: &'static str,
    attrs_slot: &'static str,
    children: &'static str,
    children_mut: &'static str,
    node: &'static str,
}

fn sigs(fam: Fam) -> Sigs {
    match fam {
        Fam::Arena => Sigs {
            head: "impl<'a> Node<'a>",
            attrs: "Option<&'a crate::ast::Attrs<'a>>",
            attrs_slot: "Option<&mut Option<&'a crate::ast::Attrs<'a>>>",
            children: "Option<&[Node<'a>]>",
            children_mut: "Option<&mut [Node<'a>]>",
            node: "Node<'a>",
        },
        Fam::Owned => Sigs {
            head: "impl Node",
            attrs: "Option<&crate::ast::owned::Attrs>",
            attrs_slot: "Option<&mut Option<Box<crate::ast::owned::Attrs>>>",
            children: "Option<&crate::ast::owned::Children>",
            children_mut: "Option<&mut crate::ast::owned::Children>",
            node: "Node",
        },
    }
}

fn emit_has_json(out: &mut String, a: &Arms) {
    let _ = write!(
        out,
        "
    /// Whether a field of the node holds a free JSON value.
    #[must_use]
    pub fn has_json(&self) -> bool {{
        match self {{
{}            _ => false,
        }}
    }}
",
        a.json
    );
}

fn emit_slots(out: &mut String, a: &Arms, fam: Fam) {
    let s = sigs(fam);
    let (head, node) = (s.head, s.node);
    // Only the internal arena walker lends children to an explicit work stack.
    let (lifetime, borrow) = match fam {
        Fam::Owned => ("", "&"),
        Fam::Arena => ("<'s>", "&'s "),
    };
    let pos = match fam {
        Fam::Arena => "crate::ast::Pos",
        Fam::Owned => "crate::ast::owned::Pos",
    };
    let _ = write!(
        out,
        "#[allow(unreachable_patterns, clippy::match_wildcard_for_single_variants)]
{head} {{
    /// The host supplied core identity, if present.
    #[must_use]
    pub fn id(&self) -> Option<&str> {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The source position, when the node carries one.
    #[must_use]
    pub fn pos(&self) -> Option<&{pos}> {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The position slot of the node type, when it has one.
    pub fn pos_slot(&mut self) -> Option<&mut Option<{pos}>> {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The authored attributes, when the node carries them.
    #[must_use]
    pub fn attrs(&self) -> {} {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The direction field of the node, when present.
    #[must_use]
    pub fn dir(&self) -> Option<&str> {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The extension data of the node, when present.
    #[must_use]
    pub fn data(&self) -> Option<&serde_json::Value> {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The attribute slot of the node type, when it has one.
    pub fn attrs_slot(&mut self) -> {} {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The primary `children` slot (C2-A-022).
    #[must_use]
    pub fn children(&self) -> {} {{
        match self {{
{}            _ => None,
        }}
    }}

    /// The primary `children` slot, mutable.
    pub fn children_mut(&mut self) -> {} {{
        match self {{
{}            _ => None,
        }}
    }}

    /// Visits every node held in a node-bearing slot, in node-slots.json order.
    // generated from the schema
    pub fn for_each_child{lifetime}({borrow}self, f: &mut dyn FnMut({borrow}{node})) {{
        match self {{
{}            _ => {{}}
        }}
    }}

    /// Visits every node held in a node-bearing slot, mutable.
    // generated from the schema
    pub fn for_each_child_mut(&mut self, f: &mut dyn FnMut(&mut {node})) {{
        match self {{
{}            _ => {{}}
        }}
    }}
",
        a.id,
        a.pos,
        a.pos_mut,
        s.attrs,
        a.attrs,
        a.dir,
        a.data,
        s.attrs_slot,
        a.attrs_mut,
        s.children,
        a.children,
        s.children_mut,
        a.children_mut,
        a.walk,
        a.walk_mut,
    );
    emit_has_json(out, a);
    if fam == Fam::Arena {
        slot_codegen::emit_arena_slots(out, &a.children_slot, &a.addr, &a.lists, &a.other_slots);
    } else {
        slot_codegen::emit_owned_slots(out, &a.lists, &a.walk);
    }
    out.push_str("}\n");
}

/// The arm of `has_json`: the free JSON fields of the type, a required one always present.
fn json_arm(a: &mut Arms, ty: &str, def: &Value, props: &Map<String, Value>) {
    let required_set = string_set(def.get("required"));
    let json: Vec<String> = props
        .iter()
        .filter(|(name, p)| {
            let common = COMMON.contains(&name.as_str());
            let kind = if common {
                common_kind(name)
            } else {
                field_kind(name, p)
            };
            matches!(kind, FieldKind::Json | FieldKind::Ext(_))
                && !(common && matches!(name.as_str(), "type" | "attrs" | "pos" | "segments"))
        })
        .map(|(name, _)| {
            if required_set.contains(name) {
                "true".to_string()
            } else {
                format!("n.{}.is_some()", rust_ident(name))
            }
        })
        .collect();
    if !json.is_empty() {
        let _ = writeln!(
            a.json,
            "            Self::{ty}(n) => {},",
            json.join(" || ")
        );
    }
}

fn slot_arms(a: &mut Arms, ty: &str, def: &Value, fam: Fam) {
    let arena = fam == Fam::Arena;
    let props = def
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let required = def
        .get("required")
        .and_then(Value::as_array)
        .is_some_and(|r| r.iter().any(|x| x == "children"));
    if props.contains_key("id") {
        let get = if arena { "n.id" } else { "n.id.as_deref()" };
        let _ = writeln!(a.id, "            Self::{ty}(n) => {get},");
    }
    if props.contains_key("pos") {
        let _ = writeln!(a.pos, "            Self::{ty}(n) => n.pos.as_ref(),");
        let _ = writeln!(a.pos_mut, "            Self::{ty}(n) => Some(&mut n.pos),");
    }
    if props.contains_key("attrs") {
        let get = if arena {
            "n.attrs"
        } else {
            "n.attrs.as_deref()"
        };
        let _ = writeln!(a.attrs, "            Self::{ty}(n) => {get},");
        let _ = writeln!(
            a.attrs_mut,
            "            Self::{ty}(n) => Some(&mut n.attrs),"
        );
    }
    if props.contains_key("dir") {
        let get = if arena {
            "n.dir"
        } else {
            "n.dir.as_deref().map(|dir| dir.as_str())"
        };
        let _ = writeln!(a.dir, "            Self::{ty}(n) => {get},");
    }
    if props.contains_key("data") {
        let get = if arena { "n.data" } else { "n.data.as_deref()" };
        let _ = writeln!(a.data, "            Self::{ty}(n) => {get},");
    }
    json_arm(a, ty, def, &props);
    if props.get("children").is_some_and(is_node_list) {
        // C2-N-017: an include has `children` only once it is expanded.
        let (get, get_mut, set) = match (arena, required) {
            (true, true) => ("Some(&*n.children)", "Some(&mut *n.children)", "kids"),
            (false, true) => ("Some(&n.children)", "Some(&mut n.children)", "kids"),
            (true, false) => (
                "n.children.as_deref()",
                "n.children.as_deref_mut()",
                "Some(kids)",
            ),
            (false, false) => ("n.children.as_ref()", "n.children.as_mut()", "Some(kids)"),
        };
        let _ = writeln!(a.children, "            Self::{ty}(n) => {get},");
        let _ = writeln!(a.children_mut, "            Self::{ty}(n) => {get_mut},");
        let _ = writeln!(
            a.children_slot,
            "            Self::{ty}(n) => n.children = {set},"
        );
    }
}

/// A walk can follow children directly when no additional node slot is
/// present. Dotted paths such as extension slots need the full visitor.
fn other_slots_arm(a: &mut Arms, ty: &str, order: &[String], required: &BTreeSet<String>) {
    let mut checks = Vec::new();
    for path in order {
        if path == "children" || path.starts_with("metadata.") {
            continue;
        }
        if path.contains('.') || required.contains(path) {
            a.required_slots.push(format!("Self::{ty}(_)"));
            return;
        }
        checks.push(format!("n.{}.is_some()", rust_ident(path)));
    }
    if !checks.is_empty() {
        let _ = writeln!(
            a.other_slots,
            "        Self::{ty}(n) => {},",
            checks.join(" || ")
        );
    }
}

/// The same typed fields as the owned visitor, before deserializing a node.
/// Opaque metadata and locator subpaths have their own visitors.
fn wire_slots(a: &mut Arms, ty: &str, order: &[String], props: &Map<String, Value>) {
    let mut fields = Vec::new();
    for path in order {
        let root = path.strip_suffix(".*").unwrap_or(path);
        let Some(p) = props.get(root) else { continue };
        let slot = match field_kind(root, p) {
            FieldKind::Nodes => "List",
            FieldKind::NodeBox => "One",
            FieldKind::Ext(Ext::Slots) => "Named",
            _ => continue,
        };
        fields.push(format!("WireSlot::{slot}({root:?})"));
    }
    if !fields.is_empty() {
        a.wire
            .entry(fields.join(", "))
            .or_default()
            .push(format!("crate::api::NodeType::{ty}"));
    }
}

/// Accessors for the common fields and the walk over node-bearing slots, in the
/// order of node-slots.json (C2-A-025).
fn write_slots(out: &mut String, defs: &Map<String, Value>, slots: &Value, fam: Fam) {
    let slot_map = slots
        .get("nodes")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut a = Arms::default();
    for (name, def) in defs {
        let ty = camel(name);
        let props = def
            .get("properties")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        slot_arms(&mut a, &ty, def, fam);
        let order: Vec<String> = slot_map
            .get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        let required = string_set(def.get("required"));
        if fam == Fam::Owned {
            wire_slots(&mut a, &ty, &order, &props);
        } else {
            other_slots_arm(&mut a, &ty, &order, &required);
        }
        let (body, body_mut, lists) = walk_bodies(&order, &props, &required, fam);
        let _ = writeln!(
            a.addr,
            "            Self::{ty}(n) => std::ptr::from_ref(&**n).addr(),"
        );
        if !lists.is_empty() {
            let (head, slot) = if fam == Fam::Arena {
                (format!("impl<'a> {ty}<'a>"), "crate::ast::SlotMut<'s, 'a>")
            } else {
                (format!("impl {ty}"), "crate::ast::owned::SlotMut<'s>")
            };
            let _ = writeln!(
                out,
                "{head} {{\n    fn visit_slots_mut_generated<'s>(&'s mut self, f: &mut dyn FnMut({slot})) {{\n        let n = self;\n{lists}    }}\n}}"
            );
            let _ = writeln!(
                a.lists,
                "            Self::{ty}(n) => n.visit_slots_mut_generated(f),"
            );
        }
        if !body.is_empty() {
            let head = if fam == Fam::Arena {
                format!("impl<'a> {ty}<'a>")
            } else {
                format!("impl {ty}")
            };
            let node = sigs(fam).node;
            let _ = writeln!(
                out,
                "{head} {{\n    fn visit_children_generated<'s>(&'s self, f: &mut dyn FnMut(&'s {node})) {{\n        let n = self;\n{body}    }}\n\n    fn visit_children_mut_generated(&mut self, f: &mut dyn FnMut(&mut {node})) {{\n        let n = self;\n{body_mut}    }}\n}}"
            );
            let _ = writeln!(
                a.walk,
                "            Self::{ty}(n) => n.visit_children_generated(f),"
            );
            let _ = writeln!(
                a.walk_mut,
                "            Self::{ty}(n) => n.visit_children_mut_generated(f),"
            );
        }
    }
    if !a.required_slots.is_empty() {
        let _ = writeln!(
            a.other_slots,
            "        {} => true,",
            a.required_slots.join(" | ")
        );
    }
    if fam == Fam::Owned {
        slot_codegen::emit_wire_slots(out, &a.wire);
    }
    emit_slots(out, &a, fam);
}
