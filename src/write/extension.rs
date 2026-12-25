//! Extension nodes in the writer: the source form of a claimed node
//! (C2-X-023, C2-X-026) and the claims the readback parse makes for the
//! standard extensions a write enables (C2-X-005).

use super::attrs::quoted;
use super::node::{
    attrs, caption, children, classes, has, holds_standard_data, list, s, same_type, trees_equal,
    without_standard_data,
};
use super::state::Writer;
use super::{ClaimLines, Definition, SourceScope};
use crate::api::extensions::{InlineClaims, holds_core_extension};
use crate::api::standard::plain_text;
use crate::ast::NodeKind;
use crate::block::line::Cursor;
use crate::block::shapes::div_opener;
use crate::syntax::is_claimable_name;
use crate::view::V;
use crate::write::grammar;
use crate::write::node::kind;
use serde_json::Value;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// The children of a parsed JSON node.
fn json_kids(v: &Value) -> &[Value] {
    v.get("children")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn source_lines(body: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = body.split('\n').collect();
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

/// The offsets of the title between the quotes of a div opener.
fn title_span(opener: &str) -> Option<(usize, usize)> {
    div_opener(&Cursor::new(opener, 0))?.1.title
}

/// Whether an opener reads the whole of `title` between its quotes.
fn stands_in_quotes(title: &str) -> bool {
    let opener = format!("::: \"{title}\"");
    !title.contains('\n') && title_span(&opener).is_some_and(|(_, end)| end + 1 == opener.len())
}

/// The title of a block source form on its opener, or `None` where the opener cannot hold it.
/// C2-B-120: the title of a div is inline content, recorded as it stands between the quotes; a fence title is text.
fn spelled_title(source: V<'_>, div: bool) -> Option<String> {
    match s(source, "title") {
        None => Some(String::new()),
        Some(title) if !div => Some(format!(" {}", quoted(title, false))),
        Some(title) => stands_in_quotes(title).then(|| format!(" \"{title}\"")),
    }
}

/// C2-X-027: the block source form of `source` without attributes, or `None` where it has none.
pub fn source_spelling(source: V<'_>) -> Option<String> {
    source_with_title(source, None)
}

pub(super) fn source_with_title(source: V<'_>, quoted: Option<String>) -> Option<String> {
    let form = s(source, "form")?;
    let name = s(source, "name").unwrap_or("");
    let titled = has(source, "title") || has(source, "groupLabel");
    // C2-X-023: a name no matcher claims reads back as another core node, so only the fallback is written.
    if form == "inline" || !is_claimable_name(form, name, titled) {
        return None;
    }
    let body = s(source, "body").unwrap_or("");
    if form == "leaf" {
        return Some(format!("::{name}[{body}]\n"));
    }
    let div = form == "div";
    let title = match quoted {
        Some(t) => format!(" {t}"),
        None => spelled_title(source, div)?,
    };
    let mut lines = source_lines(body);
    // The writer gives an empty div a blank line.
    if div && lines.is_empty() {
        lines.push("");
    }
    let (fence, gap) = if div {
        (grammar::DIV_FENCE, " ")
    } else {
        (grammar::CODE_FENCE, "")
    };
    let run = fence.around(lines.iter().copied());
    let label = s(source, "groupLabel").map_or(String::new(), |l| format!(" [{l}]"));
    let mut out = format!("{run}{gap}{name}{title}{label}\n");
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&run);
    out.push('\n');
    Some(out)
}

fn is_canonical_text(text: &str, scope: &SourceScope) -> bool {
    super::format_in_scope(text, &scope.of_text(text)).is_some_and(|f| f == text)
}

/// Whether `title` is words that no inline construct reads, so their spelling is canonical.
fn is_plain_title(title: &str) -> bool {
    let mut words = title
        .split(' ')
        .map(|word| word.strip_suffix(grammar::TITLE_SUFFIXES).unwrap_or(word));
    words.all(|word| !word.is_empty() && word.chars().all(char::is_alphanumeric))
}

/// C2-X-026: whether the writer gives the title and the content of `source` back unchanged. The content of a fence is
/// its text.
fn is_canonical(source: V<'_>, spelling: &str, scope: &SourceScope) -> bool {
    let form = s(source, "form");
    if form == Some("fence") {
        return true;
    }
    let body = s(source, "body").unwrap_or("");
    let title = s(source, "title").filter(|title| !is_plain_title(title));
    if title.is_none() && form == Some("div") && is_canonical_text(body, scope) {
        return true;
    }
    // A line that is a definition in a document is text in a div.
    if is_canonical_text(spelling, scope) {
        return true;
    }
    // The run of a source form can be longer than the one the writer gives, so a title is checked on its own.
    title.is_some_and(|title| {
        let name = s(source, "name").unwrap_or("");
        is_canonical_text(body, scope)
            && is_canonical_text(&format!("::: {name} \"{title}\"\n\n:::\n"), scope)
    })
}

/// Whether the content of the source form of `node` is canonical Carve in a document that defines `scope`.
pub fn canonical_body(node: V<'_>, scope: &SourceScope) -> bool {
    node.get("source").is_some_and(|source| {
        source_spelling(source)
            .is_some_and(|spelling| is_canonical_source(node, source, &spelling, scope))
    })
}

fn is_canonical_source(node: V<'_>, source: V<'_>, spelling: &str, scope: &SourceScope) -> bool {
    let Some(text) = hard_break_form(node, source, spelling) else {
        return is_canonical(source, spelling, scope);
    };
    super::format_in_scope(&text, &scope.of_text(spelling))
        .is_some_and(|written| below_the_run(&written) == below_the_run(&text))
}

/// C2-A-068: the class `hardbreaks` of a div decides how the line ends of its body read, so its source form is read
/// below that class.
fn hard_break_form(node: V<'_>, source: V<'_>, spelling: &str) -> Option<String> {
    let class = super::hard_break_div::HARD_BREAKS_CLASS;
    (s(source, "form") == Some("div") && classes(node).contains(&class))
        .then(|| format!("{{.{class}}}\n{spelling}"))
}

/// The div `text` below its attribute line without its colon runs: a source form can have longer ones than the writer
/// gives.
fn below_the_run(text: &str) -> Option<&str> {
    let (_, div) = text.split_once('\n')?;
    let (content, _) = div.trim_end().rsplit_once('\n')?;
    Some(content.trim_start_matches(char::from(grammar::DIV_FENCE.mark)))
}

/// The last core nodes read from source texts in the scope of one write: a readback asks for one text many times.
#[derive(Clone, Default)]
pub struct CoreSources {
    recent: Rc<RefCell<Vec<CoreSource>>>,
    claims: Rc<OnceCell<InlineClaims>>,
}

/// A source text and what it reads back as.
type CoreSource = (String, Option<Rc<Value>>);

impl CoreSources {
    fn read(&self, text: &str, make: impl FnOnce() -> Option<Value>) -> Option<Rc<Value>> {
        let known = self
            .recent
            .borrow()
            .iter()
            .find(|(known, _)| known == text)
            .map(|(_, core)| core.clone());
        known.unwrap_or_else(|| {
            let core = make().map(Rc::new);
            let mut recent = self.recent.borrow_mut();
            if recent.len() == 64 {
                recent.remove(0);
            }
            recent.push((text.to_string(), core.clone()));
            core
        })
    }
}

/// C2-X-023: a core readback of the source form is allowed only for its canonical content.
/// C2-X-005: enabled tabs read back claimed.
pub fn source_core_equivalent(w: &Writer<'_>, expected: V<'_>, actual: Option<V<'_>>) -> bool {
    let Some(actual) = actual else { return false };
    match kind(expected) {
        // C2-X-023: the inline form reads back as the core inline extension of that name.
        NodeKind::InlineExtension => core_inline(w, expected, actual).is_some_and(|core| {
            trees_equal(&core, actual) && is_claimed_again(w, expected, actual)
        }),
        NodeKind::BlockExtension if reads_back_claimed(w, expected) => {
            trees_equal(expected, actual)
                || with_core_sources(w, expected, actual).is_some_and(|e| trees_equal(&e, actual))
        }
        NodeKind::BlockExtension => attributed_core_block(w, expected).is_some_and(|core| {
            let name = expected.get("source").and_then(|x| s(x, "name"));
            same_core_node(&core, actual, name.unwrap_or(""))
        }),
        _ => false,
    }
}

/// [`source_core_equivalent`] of an inline source read alone as `actual`, for some text beside it: alone, its content can
/// hold an abbreviation that it does not hold in its place.
pub(super) fn may_read_back(w: &Writer<'_>, node: V<'_>, actual: V<'_>) -> bool {
    if source_core_equivalent(w, node, Some(actual)) {
        return true;
    }
    let Some(mut core) = core_inline(w, node, actual).filter(|core| trees_equal(core, actual))
    else {
        return false;
    };
    InlineProbe::of(w, node).is_some_and(|probe| {
        let mut contents = probe.contexts().skip(1).filter_map(|at| probe.read(w, at));
        contents.any(|content| {
            if let Some(children) = core.get_mut("children") {
                children.clone_from(&content);
            }
            is_claimed_again(w, node, V::Json(&core))
        })
    })
}

/// Whether the core node `actual` holds the content of the inline source form of `node`.
pub(super) fn holds_source_content(w: &Writer<'_>, node: V<'_>, actual: V<'_>) -> bool {
    InlineProbe::of(w, node).is_some_and(|probe| {
        s(actual, "name") == Some(probe.name) && probe.matches(w, children(actual))
    })
}

/// C2-X-049: with its matcher enabled, the source form of an inline node reads back as the claim of `core`.
fn is_claimed_again(w: &Writer<'_>, node: V<'_>, core: V<'_>) -> bool {
    let (source, name) = match s(node, "name") {
        Some("carve.wiki") => ("wiki", "carve.wiki"),
        Some("carve.cite") => ("cite", "carve.cite"),
        Some(name) => return is_bundle_claim(w, node, core, name),
        None => return true,
    };
    if !w.extensions.iter().any(|enabled| enabled == name) {
        return true;
    }
    // The claim gives one text in any case, which an equal tree may leave out where it is empty.
    if list(node, "fallback").is_none_or(crate::view::Arr::is_empty) {
        return false;
    }
    let core = core.to_value();
    let claim = core
        .as_object()
        .filter(|core| crate::api::standard::inline_matcher(core, &[(source, name)]).is_some())
        .and_then(|core| crate::api::standard::inline_node(core, source, name, &w.scope()));
    claim.is_some_and(|claim| is_claim(w, node, V::Json(&claim.into())))
}

/// [`is_claimed_again`] for the matcher of a bundle that gives nodes of `name`.
fn is_bundle_claim(w: &Writer<'_>, node: V<'_>, core: V<'_>, name: &str) -> bool {
    // Only the host can tell the claim of an extension in it that no bundle claims.
    with_bundle_claim(w, core, name, |claim| {
        is_claim(w, node, claim)
            || (s(claim, "name") == Some(name)
                && matches!(claim, V::Json(claim) if holds_core_extension(claim))
                && is_claim_by(w, node, claim, super::host_claims::agree))
    })
    .unwrap_or(true)
}

/// `visit` with the claim of `core` where an enabled bundle gives nodes of `name`.
pub(super) fn with_bundle_claim<T>(
    w: &Writer<'_>,
    core: V<'_>,
    name: &str,
    visit: impl FnOnce(V<'_>) -> T,
) -> Option<T> {
    if w.extensions.is_empty() {
        return None;
    }
    let claims = &w.core_sources.claims;
    let claims = claims.get_or_init(|| InlineClaims::of(&w.extensions));
    let gives = claims.gives(name);
    gives.then(|| visit(V::Json(&claims.claim(core.to_value(), &w.scope()))))
}

fn is_claim(w: &Writer<'_>, node: V<'_>, claim: V<'_>) -> bool {
    is_claim_by(w, node, claim, same_nodes)
}

pub(super) fn same_nodes(node: V<'_>, claim: V<'_>) -> bool {
    trees_equal(node, claim)
}

/// [`is_claim`] where `same` tells whether two nodes agree.
fn is_claim_by(
    w: &Writer<'_>,
    node: V<'_>,
    claim: V<'_>,
    same: impl Fn(V<'_>, V<'_>) -> bool,
) -> bool {
    same(node, claim)
        || (holds_standard_data(node, w.identity_v1)
            && same(V::Json(&without_standard_data(node, w.identity_v1)), claim))
}

fn same_core_node(core: &Value, actual: V<'_>, name: &str) -> bool {
    if !same_type(core, actual) {
        return false;
    }
    let named = match kind(actual) {
        NodeKind::CodeBlock => {
            let expected_caption = core.get("caption");
            let read = caption(actual);
            return s(actual, "syntax") == Some(name)
                && s(actual, "value") == s(core, "value")
                && match (expected_caption, read) {
                    (None, None) => true,
                    (Some(expected), Some(found)) => trees_equal(expected, found),
                    _ => false,
                };
        }
        NodeKind::LeafExtension => s(actual, "name") == Some(name),
        NodeKind::Div => classes(actual).contains(&name),
        _ => false,
    };
    let mine = json_kids(core);
    let theirs = children(actual);
    named && mine.len() == theirs.len() && mine.iter().zip(theirs).all(|(x, y)| trees_equal(x, y))
}

/// The core node the block source form of `node` reads back as, without its attributes, if its content is canonical.
fn core_block(w: &Writer<'_>, node: V<'_>) -> Option<Rc<Value>> {
    let source = node.get("source")?;
    let spelling = source_spelling(source)?;
    let text = hard_break_form(node, source, &spelling).unwrap_or_else(|| spelling.clone());
    w.core_sources.read(&text, || {
        let scope = w.scope().of_text(&spelling);
        if !is_canonical_source(node, source, &spelling, &scope) {
            return None;
        }
        let mut parsed = super::parse_in_scope(&text, &scope)?;
        apply_claims(&mut parsed, &w.extensions, &text, &scope);
        match json_kids(&parsed) {
            [core] => Some(core.clone()),
            _ => None,
        }
    })
}

/// [`core_block`] with the attributes of `node`.
fn attributed_core_block(w: &Writer<'_>, node: V<'_>) -> Option<Value> {
    let mut core = (*core_block(w, node)?).clone();
    let mut attrs = attrs(node).map(V::to_value);
    if kind(&core) == NodeKind::Div {
        let mut names = vec![s(node.get("source")?, "name")?];
        names.extend(classes(node));
        let names = serde_json::json!(names);
        attrs
            .get_or_insert_with(|| serde_json::json!({}))
            .as_object_mut()?
            .insert("classes".into(), names);
    }
    if let Some(attrs) = attrs {
        core.as_object_mut()?.insert("attrs".into(), attrs);
    }
    if let Some(lang) = s(node, "lang") {
        core.as_object_mut()?.insert("lang".into(), lang.into());
    }
    if let Some(caption) = list(node, "fallback")
        .and_then(|fallback| fallback.get(0))
        .and_then(caption)
    {
        core.as_object_mut()?
            .insert("caption".into(), caption.to_value());
    }
    Some(core)
}

/// The core node the inline source form of `node` reads back as, with the attributes and the body.
fn core_inline(w: &Writer<'_>, node: V<'_>, actual: V<'_>) -> Option<Value> {
    let probe = InlineProbe::of(w, node)?;
    let read = actual.get("children").filter(|content| {
        content
            .as_array()
            .is_some_and(|content| probe.matches(w, content))
    });
    // Behind a lost sibling another node stands at the place.
    let content = match read {
        Some(content) => content.to_value(),
        None => (*probe.read(w, ("", ""))?).clone(),
    };
    let mut core = serde_json::Map::new();
    core.insert("type".into(), "inline_extension".into());
    core.insert("name".into(), probe.name.into());
    if let Some(attrs) = attrs(node) {
        core.insert("attrs".into(), attrs.to_value());
    }
    if let Some(lang) = s(node, "lang") {
        core.insert("lang".into(), lang.into());
    }
    core.insert("children".into(), content);
    Some(Value::Object(core))
}

/// C2-I-099: neighboring words can prevent an abbreviation at either
/// edge. Compare core children, since claims can transform the fallback.
struct InlineProbe<'a> {
    name: &'a str,
    body: &'a str,
    scope: SourceScope,
}

impl<'a> InlineProbe<'a> {
    fn of(w: &Writer<'_>, node: V<'a>) -> Option<Self> {
        let source = node
            .get("source")
            .filter(|x| s(*x, "form") == Some("inline"))?;
        let body = s(source, "body").unwrap_or("");
        // C2-X-023: read the bracketed inline, not a document made from its body.
        Some(Self {
            name: s(source, "name")?,
            body,
            scope: w.scope().of_text(body),
        })
    }

    /// The texts beside the form that can change what it holds.
    fn contexts(&self) -> impl Iterator<Item = (&'static str, &'static str)> {
        let contexts = [("", ""), ("*x*", ""), ("", "x"), ("*x*", "x")];
        let count = if self.scope.abbreviations.is_empty() {
            1
        } else {
            contexts.len()
        };
        contexts.into_iter().take(count)
    }

    fn matches(&self, w: &Writer<'_>, expected: crate::view::Arr<'_>) -> bool {
        self.contexts().any(|context| {
            self.read(w, context)
                .as_deref()
                .and_then(|value| V::Json(value).as_array())
                .is_some_and(|read| super::node::lists_equal(read, expected))
        })
    }

    /// The content of the form between two texts, or `None` where it is not canonical.
    fn read(&self, w: &Writer<'_>, (left, right): (&str, &str)) -> Option<Rc<Value>> {
        let spelling = format!("{left}:{}[{}]{right}", self.name, self.body);
        let index = usize::from(!left.is_empty());
        w.core_sources.read(&spelling, || {
            let parsed = super::parse_in_scope(&spelling, &self.scope)?;
            let [paragraph] = json_kids(&parsed) else {
                return None;
            };
            let kids = json_kids(paragraph);
            let inline = kids.get(index)?;
            if kind(paragraph) != NodeKind::Paragraph
                || kind(inline) != NodeKind::InlineExtension
                || s(inline, "name") != Some(self.name)
                || kids.len() != index + 1 + usize::from(!right.is_empty())
            {
                return None;
            }
            let canonical =
                crate::api::standard::inline_body(inline.as_object()?, self.name, &self.scope)?;
            if canonical != self.body {
                return None;
            }
            inline.get("children").cloned()
        })
    }
}

/// Whether the readback of `w` claims `node` (C2-X-005): it claims the enabled tabs, and no other extension.
fn reads_back_claimed(w: &Writer<'_>, node: V<'_>) -> bool {
    w.extensions.iter().any(|name| name == "carve.tabs")
        && matches!(s(node, "name"), Some("carve.tabs" | "carve.tab"))
}

/// `tree` with each extension that has a source form replaced by the core
/// node it reads back as, or `None` when it has none.
pub fn with_core_sources(w: &Writer<'_>, tree: V<'_>, actual: V<'_>) -> Option<Value> {
    if !holds_extension(tree) {
        return None;
    }
    let mut result = None;
    visit_sources(tree, &mut String::new(), &mut |node, path| {
        let core = match kind(node) {
            // C2-A-175: written as its content alone, as small caps are.
            NodeKind::InlineExtension if super::check::has_no_spelling(w, node) => {
                let content = node.get("fallback").or_else(|| node.get("children"));
                let content = content.unwrap_or(V::Null).to_value();
                Some(serde_json::json!({"type": "small_caps", "children": content}))
            }
            NodeKind::InlineExtension => {
                let read = super::node::pointer(actual, path).unwrap_or(V::Null);
                core_inline(w, node, read).filter(|core| is_claimed_again(w, node, V::Json(core)))
            }
            NodeKind::BlockExtension if !reads_back_claimed(w, node) => {
                attributed_core_block(w, node)
            }
            _ => None,
        };
        let Some(core) = core else { return false };
        let out = result.get_or_insert_with(|| tree.to_value());
        let Some(target) = out.pointer_mut(path) else {
            return false;
        };
        *target = core;
        true
    });
    result
}

/// Whether [`visit_sources`] meets an extension below `node`.
fn holds_extension(node: V<'_>) -> bool {
    let mut pending: Vec<V<'_>> = node
        .as_array()
        .map_or_else(|| vec![node], |nodes| nodes.iter().collect());
    while let Some(node) = pending.pop() {
        match kind(node) {
            NodeKind::BlockExtension | NodeKind::InlineExtension => return true,
            NodeKind::Text => {}
            _ => super::node::for_each_slot(node, false, &mut |nodes, _, _| {
                pending.extend(nodes.iter().filter(|child| kind(*child) != NodeKind::Text));
            }),
        }
    }
    false
}

/// C2-A-024: source replacement follows declared child slots. An opaque
/// property can look exactly like a node without being part of the tree.
fn visit_sources(node: V<'_>, path: &mut String, replace: &mut impl FnMut(V<'_>, &str) -> bool) {
    use std::fmt::Write as _;
    let len = path.len();
    if let Some(nodes) = node.as_array() {
        for (index, child) in nodes.iter().enumerate() {
            let _ = write!(path, "/{index}");
            visit_sources(child, path, replace);
            path.truncate(len);
        }
    } else if !replace(node, path) {
        super::node::for_each_slot(node, false, &mut |nodes, step, single| {
            for (index, child) in nodes.iter().enumerate() {
                let _ = write!(path, "/{step}");
                if !single {
                    let _ = write!(path, "/{index}");
                }
                visit_sources(child, path, replace);
                path.truncate(len);
            }
        });
    }
}

/// C2-X-005: the claims of the enabled standard extensions on a parsed chunk,
/// read in a document that defines `outer`.
pub fn apply_claims(doc: &mut Value, extensions: &[String], source: &str, outer: &SourceScope) {
    if !extensions.iter().any(|e| e == "carve.tabs") {
        return;
    }
    let scope = outer.with(json_kids(doc).iter().filter_map(Definition::of_json));
    let scope = scope.for_claim(V::Json(doc), &|_, start| {
        crate::api::standard::opener_name(source, start)
    });
    let used = doc
        .get_mut("children")
        .is_some_and(|kids| claim_tree(kids, source, &scope, &mut ClaimLines::default()));
    if used && let Some(m) = doc.as_object_mut() {
        m.insert(
                "extensions".into(),
                serde_json::json!([
                    {"name": "carve.tab", "version": "1", "required": false, "slots": ["title", "body"]},
                    {"name": "carve.tabs", "version": "1", "required": false, "slots": ["tabs"]},
                ]),
            );
    }
}

/// The name on the opener of the div `node`: the word behind its colon run.
fn opener_name(node: &Value, source: &str) -> Option<String> {
    let (start, end) = super::node::span(node)?;
    crate::api::standard::opener_name(source.get(start..end)?, 0)
}

/// Claims in every block list below `v`, the slots of a claimed group included (C2-X-045).
fn claim_tree(v: &mut Value, source: &str, scope: &SourceScope, lines: &mut ClaimLines) -> bool {
    let mut used = false;
    match v {
        Value::Array(items) => {
            for item in items.iter_mut() {
                if kind(&*item) == NodeKind::Div
                    && opener_name(item, source).as_deref() == Some("tabs")
                    && let Some(claimed) = tabs(item, source, scope, lines)
                {
                    *item = claimed;
                    used = true;
                }
                used |= claim_tree(item, source, scope, lines);
            }
        }
        Value::Object(map) => {
            let extension = matches!(
                map.get("type").and_then(Value::as_str),
                Some("block_extension" | "inline_extension")
            );
            for (key, child) in map.iter_mut() {
                if (extension && key == "fallback") || key == "source" || key == "pos" {
                    continue;
                }
                used |= claim_tree(child, source, scope, lines);
            }
        }
        _ => {}
    }
    used
}

fn remaining_attrs(node: &Value) -> Option<Value> {
    let attrs = node.get("attrs")?.as_object()?;
    let rest: Vec<Value> = attrs
        .get("classes")
        .and_then(Value::as_array)
        .map(|c| c.iter().skip(1).cloned().collect())
        .unwrap_or_default();
    if !attrs.contains_key("id") && !attrs.contains_key("keyValues") && rest.is_empty() {
        return None;
    }
    let mut out = serde_json::Map::new();
    if let Some(id) = attrs.get("id") {
        out.insert("id".into(), id.clone());
    }
    if let Some(kv) = attrs.get("keyValues") {
        out.insert("keyValues".into(), kv.clone());
    }
    if !rest.is_empty() {
        out.insert("classes".into(), Value::Array(rest));
    }
    Some(Value::Object(out))
}

/// C2-X-024, C2-X-026: the source record of the div `node`, its title and its body as the written `text` spells them.
pub(crate) fn div_record(text: &str, node: V<'_>, name: &str) -> Option<Value> {
    let lines: Vec<&str> = text.split('\n').collect();
    let open = lines
        .iter()
        .position(|l| l.starts_with(grammar::DIV_FENCE.prefix))?;
    let opener = lines.get(open)?;
    let run = opener.get(
        ..opener
            .bytes()
            .take_while(|&b| b == grammar::DIV_FENCE.mark)
            .count(),
    )?;
    let close = lines.iter().rposition(|l| *l == run)?;
    let mut body = lines.get(open + 1..close)?.join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    let mut source = serde_json::Map::new();
    source.insert("form".into(), "div".into());
    source.insert("name".into(), name.into());
    if has(node, "title") {
        let title = title_span(opener).and_then(|(start, end)| opener.get(start..end));
        source.insert("title".into(), title.unwrap_or("").into());
    }
    if let Some(label) = s(node, "groupLabel") {
        source.insert("groupLabel".into(), label.into());
    }
    source.insert("body".into(), body.into());
    Some(Value::Object(source))
}

/// The source record of a div, written in its context.
fn div_source(
    node: &Value,
    name: &str,
    scope: &SourceScope,
    lines: &mut ClaimLines,
) -> Option<Value> {
    let text = lines.of(V::Json(node), scope, || {
        let doc = serde_json::json!({"type": "document", "astVersion": "3.0", "children": [node]});
        Some(super::spell_value(
            &doc,
            &scope.of_tree(V::Json(node)).claim_settings(),
        ))
    })?;
    div_record(&text, V::Json(node), name)
}

fn tab_node(node: &Value, scope: &SourceScope, lines: &mut ClaimLines) -> Option<Value> {
    let title = node
        .get("title")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut fallback = Vec::new();
    if !title.is_empty() {
        fallback.push(serde_json::json!({"type": "paragraph", "children": [{"type": "strong", "children": title}]}));
    }
    fallback.extend(json_kids(node).iter().cloned());
    let mut out = serde_json::json!({
        "type": "block_extension", "name": "carve.tab", "version": "1", "children": [],
        "slots": {"title": title, "body": json_kids(node)}, "fallback": fallback,
        "source": div_source(node, "tab", scope, lines)?,
    });
    if let Some(m) = out.as_object_mut() {
        for key in ["pos", "lang"] {
            if let Some(value) = node.get(key) {
                m.insert(key.into(), value.clone());
            }
        }
        if let Some(a) = remaining_attrs(node) {
            m.insert("attrs".into(), a);
        }
    }
    Some(out)
}

/// C2-W-039: promoting an anonymous child can complete a claim only
/// inside a named tabs group consisting entirely of titled tab divs.
pub(super) fn reserve_tab_members(w: &mut Writer<'_>, group: V<'_>) {
    use crate::view::Arr;
    let members = children(group);
    if !w.div_matchers.iter().any(|name| name == "tabs") {
        return;
    }
    let could_claim = members.iter().all(|node| {
        kind(node) == NodeKind::Div
            && classes(node).first() == Some(&"tab")
            && match list(node, "title") {
                Some(Arr::Nodes(title)) => !crate::resolve::plain::text_of(title).trim().is_empty(),
                Some(Arr::Json(title)) => !plain_text(title).trim().is_empty(),
                _ => false,
            }
    });
    if could_claim {
        w.tab_members.extend(members.iter().map(super::node::id));
    }
}

fn tabs(node: &Value, source: &str, scope: &SourceScope, lines: &mut ClaimLines) -> Option<Value> {
    let body = json_kids(node);
    let is_tab = |n: &Value| {
        kind(n) == NodeKind::Div
            && opener_name(n, source).as_deref() == Some("tab")
            && n.get("title")
                .and_then(Value::as_array)
                .is_some_and(|t| !plain_text(t).trim().is_empty())
    };
    if body.is_empty() || !body.iter().all(is_tab) {
        return None;
    }
    // The write of the group holds the lines of its tabs.
    let group = div_source(node, "tabs", scope, lines)?;
    let tabs: Vec<Value> = body
        .iter()
        .map(|t| tab_node(t, scope, lines))
        .collect::<Option<_>>()?;
    let fallback: Vec<Value> = tabs
        .iter()
        .flat_map(|t| {
            t.get("fallback")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        })
        .collect();
    let mut out = serde_json::json!({
        "type": "block_extension", "name": "carve.tabs", "version": "1", "children": [],
        "slots": {"tabs": tabs}, "fallback": fallback,
        "source": group,
    });
    if let Some(m) = out.as_object_mut() {
        for key in ["pos", "lang"] {
            if let Some(value) = node.get(key) {
                m.insert(key.into(), value.clone());
            }
        }
        if let Some(a) = remaining_attrs(node) {
            m.insert("attrs".into(), a);
        }
        crate::api::extensions::core_fallbacks(m);
    }
    Some(out)
}

#[test]
fn source_walk_keeps_opaque_properties_out_of_child_slots() {
    let node = serde_json::json!({"type": "inline_extension", "children": []});
    let tree = serde_json::json!({
        "type": "block_extension", "children": [], "fallback": [],
        "props": {"sample": node}, "slots": {"a/b": [node]}
    });
    let mut visited = Vec::new();
    visit_sources(V::Json(&tree), &mut String::new(), &mut |_, path| {
        visited.push(path.to_owned());
        false
    });
    assert_eq!(visited, ["", "/slots/a~1b/0"]);
}
