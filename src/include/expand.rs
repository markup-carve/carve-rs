//! The expansion walk (C2-N-015 to C2-N-026, C2-N-061 to C2-N-066): each
//! included file is parsed as a document of its own and its selected blocks
//! become the `children` of the include node, a node before the nodes inside it.

use super::lines::{FileLines, LineRange, file_lines, line_range, region_range};
use super::{Cause, Includes, Request, code, section, shift};
use crate::Arena;
use crate::ast::{self, Document, Node};
use crate::diagnostic::{Diagnostic, IncludeSite};
use crate::options::RenderOptions;
use crate::tables::{INCLUDE_CAUSES, INCLUDE_CONFLICTS, INCLUDE_OPTIONS};
use crate::tree::Scope;
use serde_json::Value;
use std::collections::HashMap;

pub(super) struct Exp<'c, 'a> {
    pub cfg: &'c Includes,
    pub opts: &'c RenderOptions,
    pub arena: &'a Arena,
    /// C2-N-065: the bytes of the texts the cap accepted.
    spent: usize,
    /// C2-N-067: the includes tested so far, refused ones too.
    tested: usize,
    pub diags: &'c mut Vec<Diagnostic>,
    owners: Option<crate::parse_paths::Owners>,
    shifts: bool,
    sources: HashMap<&'a str, &'a str>,
}

impl Exp<'_, '_> {
    /// Each reach supplies the chain and owners of its own findings (C2-N-087).
    fn locate_findings(
        &mut self,
        children: &[Node<'_>],
        reached: usize,
        id: &str,
        chain: &[IncludeSite],
    ) {
        let Some(owners) = &mut self.owners else {
            return;
        };
        for d in self.diags.iter_mut().skip(reached) {
            if d.file.as_deref() == Some(id) && d.included_by.is_empty() {
                chain.clone_into(&mut d.included_by);
            }
        }
        if self.opts.parse_paths == crate::parse_paths::Mode::Keep {
            owners.collect(children, self.diags, reached);
        }
    }

    /// C2-N-060: the definitions of a file that an earlier child of its include shadows.
    fn repeated_definitions(
        &mut self,
        children: &[Node<'_>],
        text: &str,
        id: &str,
        chain: &[IncludeSite],
    ) {
        let Some(owners) = &mut self.owners else {
            return;
        };
        let mut definitions = children.iter().filter(|n| section::is_definition(n));
        if definitions.nth(1).is_none() {
            return;
        }
        let (diags, keep) = (
            &mut *self.diags,
            self.opts.parse_paths == crate::parse_paths::Mode::Keep,
        );
        let src = crate::source::Source::new(text);
        crate::duplicate_definitions(children, &src, Some(id), &mut |at, mut found| {
            if keep && let Some(node) = children.get(at) {
                owners.node(node, diags.len());
            }
            chain.clone_into(&mut found.included_by);
            diags.push(found);
        });
    }
}

/// The cause of an include past the count cap (C2-N-067).
const COUNT_SPENT: &str = "count-spent";

/// The file whose includes are expanded.
struct Frame<'f> {
    file: Option<&'f str>,
    depth: usize,
    around: Vec<&'f str>,
    scope: &'f Scope,
    /// C2-T-020: the include sites that lead to this file.
    chain: Vec<IncludeSite>,
}

/// A failure: its cause in `data/includes.json` and the values its message names.
pub(super) struct Failure {
    pub cause: &'static str,
    pub values: Vec<(&'static str, String)>,
}

impl Failure {
    pub fn new(cause: &'static str) -> Self {
        Self {
            cause,
            values: Vec::new(),
        }
    }

    pub fn with(cause: &'static str, key: &'static str, value: impl Into<String>) -> Self {
        Self {
            cause,
            values: vec![(key, value.into())],
        }
    }
}

/// The children a selection gives, and the scope of their file for the
/// includes among them; `None` for a code include, whose child holds none.
pub(super) struct Selected<'a> {
    pub children: &'a mut [Node<'a>],
    /// How many of the children the findings of the selection are about; the
    /// definitions outside it follow them and can span the same lines.
    pub own: usize,
    pub scope: Option<Scope>,
}

/// C2-N-006: expands the includes of `doc` in place, in tree order.
pub(crate) fn expand<'a>(
    doc: &mut Document<'a>,
    scope: &Scope,
    cfg: &Includes,
    opts: &RenderOptions,
    arena: &'a Arena,
    diags: Option<&mut Vec<Diagnostic>>,
) -> HashMap<&'a str, &'a str> {
    let mut discarded = Vec::new();
    let mut exp = Exp {
        cfg,
        opts,
        arena,
        spent: 0,
        tested: 0,
        owners: diags.is_some().then(crate::parse_paths::Owners::default),
        diags: diags.unwrap_or(&mut discarded),
        shifts: false,
        sources: HashMap::new(),
    };
    let frame = Frame {
        file: cfg.file.as_deref(),
        depth: 0,
        around: Vec::new(),
        scope,
        chain: Vec::new(),
    };
    walk(doc.children, &mut exp, &frame);
    if let Some(owners) = exp.owners {
        owners.attach(doc, exp.diags);
    }
    if exp.shifts {
        shift::apply(doc.children, exp.diags);
    }
    exp.sources
}

/// C2-N-003: without a resolver every include is reported and stays unexpanded.
pub(crate) fn no_resolver(
    doc: &Document<'_>,
    diags: &mut Vec<Diagnostic>,
    paths: crate::parse_paths::Mode,
) {
    let mut owners = crate::parse_paths::Owners::default();
    for node in doc.children.iter() {
        unresolved(node, diags, &mut owners);
    }
    if paths == crate::parse_paths::Mode::Keep {
        owners.attach(doc, diags);
    }
}

fn unresolved(n: &Node<'_>, diags: &mut Vec<Diagnostic>, owners: &mut crate::parse_paths::Owners) {
    if let Node::Include(i) = n {
        owners.node(n, diags.len());
        diags.push(Diagnostic::new(
            "include-no-resolver",
            &[("path", i.path)],
            None,
            i.pos,
        ));
    } else if holds_blocks(n) {
        n.for_each_child(&mut |c| unresolved(c, diags, owners));
    }
}

/// Block nodes whose slots can hold an include (C2-N-002: only block lines make one).
pub(crate) fn holds_blocks(n: &Node<'_>) -> bool {
    matches!(
        n,
        Node::List(_)
            | Node::ListItem(_)
            | Node::BlockQuote(_)
            | Node::Div(_)
            | Node::Admonition(_)
            | Node::Directive(_)
            | Node::FigureGroup(_)
            | Node::DefinitionList(_)
            | Node::DefinitionDescription(_)
            | Node::Footnote(_)
            | Node::Section(_)
            | Node::BlockExtension(_)
    )
}

/// Expands the includes among `nodes` and in the blocks they hold. The open blocks stand in a list: a chain of
/// includes nests past the depth of one file, and the host sizes the stack on WASM.
fn walk<'a>(nodes: &mut [Node<'a>], exp: &mut Exp<'_, 'a>, frame: &Frame<'_>) {
    let mut open = vec![nodes.iter_mut()];
    while let Some(rest) = open.last_mut() {
        let Some(n) = rest.next() else {
            open.pop();
            continue;
        };
        if let Node::Include(i) = n {
            let first = exp.diags.len();
            expand_one(i, exp, frame);
            if i.children.is_none()
                && first < exp.diags.len()
                && exp.opts.parse_paths == crate::parse_paths::Mode::Keep
                && let Some(owners) = &mut exp.owners
            {
                owners.node(n, exp.diags.len() - 1);
            }
        } else if holds_blocks(n) {
            let at = open.len();
            child_lists(n, &mut |list| open.push(list.iter_mut()));
            if let Some(lists) = open.get_mut(at..) {
                lists.reverse();
            }
        }
    }
}

/// The lists of nodes that [`Node::for_each_child_mut`] visits, in its order, for a walk that keeps them.
pub(super) fn child_lists<'r, 'a>(
    n: &'r mut Node<'a>,
    f: &mut dyn FnMut(&'r mut [Node<'a>]),
) {
    if let Node::BlockExtension(e) = n {
        f(e.children);
        f(e.fallback);
        return;
    }
    n.for_each_slot_mut(&mut |slot| match slot {
        ast::SlotMut::List(list) => f(list),
        ast::SlotMut::One(node) => f(std::slice::from_mut(node)),
        ast::SlotMut::Json(..) => {}
    });
}

fn fail(exp: &mut Exp<'_, '_>, node: &ast::Include<'_>, frame: &Frame<'_>, f: &Failure) {
    let code = INCLUDE_CAUSES
        .iter()
        .find(|c| c.0 == f.cause)
        .map_or("include-unreadable", |c| c.1);
    let mut values: Vec<(&str, &str)> = vec![("path", node.path)];
    values.extend(f.values.iter().map(|(k, v)| (*k, v.as_str())));
    // C2-N-063: a finding names an included file only; the top level has no file.
    let file = frame.file.filter(|_| frame.depth > 0);
    // The second message of `include-budget` names the count cap (C2-N-067).
    let message = usize::from(f.cause == COUNT_SPENT);
    let mut diag = Diagnostic::nth(code, message, &values, file, node.pos);
    if file.is_some() {
        diag.included_by.clone_from(&frame.chain);
    }
    exp.diags.push(diag);
}

fn expand_one<'a>(node: &mut ast::Include<'a>, exp: &mut Exp<'_, 'a>, frame: &Frame<'_>) {
    exp.tested += 1;
    if let Some(f) = before_resolver(exp, node, frame) {
        return fail(exp, node, frame, &f);
    }
    let (text, id) = match ask(exp, node, frame) {
        Ok(answer) => answer,
        Err(cause) => return fail(exp, node, frame, &Failure::new(cause.name())),
    };
    let id = exp.arena.str(&id);
    node.file = Some(id);
    if exp.cfg.file.as_deref() == Some(id) || frame.around.contains(&id) {
        return fail(exp, node, frame, &Failure::new("cycle"));
    }
    let limit = exp.cfg.bytes_limit();
    if exp.spent + text.len() > limit {
        return fail(
            exp,
            node,
            frame,
            &Failure::with("size-exceeded", "limit", limit.to_string()),
        );
    }
    exp.spent += text.len();
    let text = exp.arena.str(&text);
    exp.sources.insert(id, text);
    let mut chain = frame.chain.clone();
    if let Some(pos) = node.pos {
        chain.push(IncludeSite {
            file: frame.file.filter(|_| frame.depth > 0).map(str::to_string),
            line: pos.start_line,
            column: pos.start_column,
            start_offset: pos.start(),
            end_offset: pos.end(),
        });
    }
    let reached = exp.diags.len();
    let selected = match select(exp, node, text, frame.scope, id) {
        Ok(s) => s,
        Err(f) => {
            exp.diags.truncate(reached);
            return fail(exp, node, frame, &f);
        }
    };
    exp.shifts |= option(node, "shift").is_some();
    let Selected {
        children,
        own,
        scope,
    } = selected;
    let selection = children.get(..own).unwrap_or_default();
    exp.locate_findings(selection, reached, id, &chain);
    exp.repeated_definitions(children, text, id, &chain);
    let mut around = frame.around.clone();
    around.push(id);
    if let Some(scope) = scope {
        let inner = Frame {
            file: Some(id),
            depth: frame.depth + 1,
            around,
            scope: &scope,
            chain,
        };
        walk(children, exp, &inner);
    }
    node.children = Some(children);
}

/// A valid option of the node (C2-A-181).
pub(super) fn option<'v>(node: &ast::Include<'v>, key: &str) -> Option<&'v Value> {
    node.options.and_then(|o| o.get(key))
}

fn holds(node: &ast::Include<'_>, name: &str) -> bool {
    if name == "section" {
        node.section.is_some()
    } else {
        option(node, name).is_some()
    }
}

/// C2-N-045: a `csv` or `tsv` code include whose attributes carry the `table` flag.
pub(super) fn is_table(node: &ast::Include<'_>) -> bool {
    let code = option(node, "code").and_then(Value::as_str);
    matches!(code, Some("csv" | "tsv"))
        && node.attrs.is_some_and(|a| {
            a.key_values
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case("table"))
        })
}

/// C2-N-024: why the options break a row of `conflicts`.
fn conflict(node: &ast::Include<'_>) -> Option<String> {
    for (rule, names) in INCLUDE_CONFLICTS {
        let present = names.iter().filter(|n| holds(node, n)).count();
        let first = names.first().copied().unwrap_or("");
        match *rule {
            "requires_table_code" if present > 0 && !is_table(node) => {
                return Some(format!(
                    "@{first} needs a code include of a csv or tsv table"
                ));
            }
            "exclusive" if present == names.len() => {
                return Some("a section and @code exclude each other".into());
            }
            "at_most_one" if present > 1 => {
                return Some("a directive takes at most one selection".into());
            }
            _ => {}
        }
    }
    None
}

/// C2-B-206: why an invalid entry is invalid, as `include-option-invalid` says it.
fn invalid_reason(node: &ast::Include<'_>, entry: &str) -> &'static str {
    let body = entry.strip_prefix('@').unwrap_or(entry);
    let (key, value) = body
        .split_once(':')
        .map_or((body, None), |(k, v)| (k, Some(v)));
    let Some(row) = INCLUDE_OPTIONS.iter().find(|o| o.1 == key) else {
        return "has a key that is not an include option";
    };
    if option(node, key).is_some()
        || node
            .invalid
            .unwrap_or_default()
            .iter()
            .filter(|e| e.starts_with(&format!("@{key}")))
            .count()
            > 1
    {
        return "repeats a key that stands earlier in the directive";
    }
    match value {
        None | Some("" | "\"\"" | "''") if row.3 => "needs a value",
        _ => "has a value outside the shape of its key",
    }
}

/// C2-N-062: the causes tested before the resolver is called.
fn before_resolver(
    exp: &Exp<'_, '_>,
    node: &ast::Include<'_>,
    frame: &Frame<'_>,
) -> Option<Failure> {
    if let Some(entry) = node.invalid.and_then(|v| v.first()) {
        return Some(Failure {
            cause: "option-invalid",
            values: vec![
                ("option", (*entry).to_string()),
                ("reason", invalid_reason(node, entry).into()),
            ],
        });
    }
    if let Some(reason) = conflict(node) {
        return Some(Failure::with("conflict", "reason", reason));
    }
    let depth = exp.cfg.depth_limit();
    if frame.depth + 1 > depth {
        return Some(Failure::with("depth", "limit", depth.to_string()));
    }
    let bytes = exp.cfg.bytes_limit();
    if exp.spent >= bytes {
        return Some(Failure::with("size-spent", "limit", bytes.to_string()));
    }
    let count = exp.cfg.count_limit();
    if exp.tested > count {
        return Some(Failure::with(COUNT_SPENT, "limit", count.to_string()));
    }
    None
}

/// C2-N-007, C2-N-011: the text and id the resolver returns, or its cause.
fn ask(
    exp: &Exp<'_, '_>,
    node: &ast::Include<'_>,
    frame: &Frame<'_>,
) -> Result<(String, String), Cause> {
    let options = node
        .options
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default();
    let request = Request::with_options(node.path, node.section, options, frame.file);
    let super::IncludeAnswer { text, id } = super::resolve(&exp.cfg.resolver, &request)?;
    let text = String::from_utf8(text).map_err(|_| Cause::NonText)?;
    if text.contains('\0') {
        return Err(Cause::NonText);
    }
    Ok((text, id))
}

/// C2-N-026, C2-N-034, C2-N-037: the lines a directive reads, or its failure.
fn selected_lines(
    node: &ast::Include<'_>,
    text: &str,
    lines: &FileLines,
) -> Result<LineRange, Failure> {
    if let Some(v) = option(node, "lines").and_then(Value::as_str) {
        return line_range(v, lines.len()).ok_or_else(|| Failure::new("lines-past-end"));
    }
    let Some(name) = option(node, "region").and_then(Value::as_str) else {
        return Ok(LineRange {
            from: 0,
            to: lines.len(),
        });
    };
    let code = option(node, "code").is_some();
    let quoted = if is_table(node) {
        code::quoted_lines(text, lines, node)
    } else {
        Vec::new()
    };
    let skip = |i: usize| quoted.get(i).copied().unwrap_or(false);
    region_range(text, lines, name, code, &skip).map_err(|reason| Failure {
        cause: "region-invalid",
        values: vec![("name", name.to_string()), ("reason", reason.to_string())],
    })
}

/// C2-N-027 to C2-N-047: the children of the include, read from the returned text.
fn select<'a>(
    exp: &mut Exp<'_, 'a>,
    node: &ast::Include<'a>,
    text: &'a str,
    scope: &Scope,
    id: &str,
) -> Result<Selected<'a>, Failure> {
    if let Some(name) = node.section {
        let (mut doc, inner) =
            parse_file(text, scope, exp.arena, Some((&mut *exp.diags, id)), 0);
        let children = section::select(&mut doc, name, exp.opts.heading_ids, exp.arena)
            .ok_or_else(|| Failure::with("section-missing", "name", name))?;
        return Ok(Selected {
            own: children.len(),
            children,
            scope: Some(inner),
        });
    }
    let lines = file_lines(text);
    let range = selected_lines(node, text, &lines)?;
    if option(node, "code").is_some() {
        return select_code(exp, node, text, id, &lines, range);
    }
    // C2-N-020, C2-N-036: the selected lines are a document of their own,
    // positioned in the file.
    let (start, end) = slice(text, &lines, range);
    let mut found = Vec::new();
    let (whole, whole_scope) = parse_file(text, scope, exp.arena, None, 0);
    let (doc, _) = parse_file(
        text.get(start..end).unwrap_or(""),
        &whole_scope,
        exp.arena,
        Some((&mut found, id)),
        range.from,
    );
    if start > 0 {
        let lines_before = u32::try_from(range.from).unwrap_or(u32::MAX);
        let bytes = u32::try_from(start).unwrap_or(u32::MAX);
        for n in doc.children.iter_mut() {
            shift_node(n, lines_before, bytes);
        }
        for p in found.iter_mut().filter_map(|d| d.pos.as_mut()) {
            shift_pos(p, lines_before, bytes);
        }
    }
    let mut all = doc
        .children
        .iter_mut()
        .map(|n| std::mem::replace(n, empty_node(exp.arena)))
        .collect::<Vec<_>>();
    let own = all.len();
    for n in whole.children.iter_mut() {
        if !section::is_definition(n) {
            continue;
        }
        let offset = n.pos().map_or(0, |p| p.start_offset as usize);
        if offset < start || offset >= end {
            all.push(std::mem::replace(n, empty_node(exp.arena)));
        }
    }
    exp.diags.extend(found);
    Ok(Selected {
        children: exp.arena.fill(all.into_iter()),
        own,
        scope: Some(whole_scope),
    })
}

fn select_code<'a>(
    exp: &mut Exp<'_, 'a>,
    node: &ast::Include<'a>,
    text: &str,
    id: &str,
    lines: &FileLines,
    range: LineRange,
) -> Result<Selected<'a>, Failure> {
    let children = match code::child(node, text, lines, range, exp.arena)? {
        Some((child, unclosed)) => {
            let children = exp.arena.one(child);
            if unclosed.is_some() {
                // The quote can stand in a record that the selection leaves out, so its place finds no owner.
                if let (Some(owners), [child]) = (&mut exp.owners, &*children) {
                    owners.node(child, exp.diags.len());
                }
                exp.diags.push(Diagnostic::new(
                    "delimited-table-malformed",
                    &[],
                    Some(id),
                    unclosed,
                ));
            }
            children
        }
        None => &mut [],
    };
    Ok(Selected {
        own: children.len(),
        children,
        scope: None,
    })
}

fn empty_node(arena: &Arena) -> Node<'_> {
    Node::SoftBreak(arena.alloc(ast::SoftBreak::default()))
}

/// The byte range of the selected lines; a slice from line 1 keeps a U+FEFF.
fn slice(text: &str, lines: &FileLines, range: LineRange) -> (usize, usize) {
    if range.from >= range.to {
        return (0, 0);
    }
    let start = if range.from == 0 {
        0
    } else {
        lines.starts.get(range.from).copied().unwrap_or(0)
    };
    let end = lines.nexts.get(range.to - 1).copied().unwrap_or(text.len());
    (start, end)
}

fn shift_pos(p: &mut crate::ast::Pos, lines: u32, bytes: u32) {
    p.start_line = p.start_line.saturating_add(lines);
    p.end_line = p.end_line.saturating_add(lines);
    p.start_offset = p.start_offset.saturating_add(bytes);
    p.end_offset = p.end_offset.saturating_add(bytes);
}

fn shift_node(n: &mut Node<'_>, lines: u32, bytes: u32) {
    if let Some(Some(p)) = n.pos_slot() {
        shift_pos(p, lines, bytes);
    }
    n.for_each_child_mut(&mut |c| shift_node(c, lines, bytes));
}

/// C2-N-015: a file parsed as a document of its own, with the scope of the
/// files around it for its references and abbreviations. `lines_before` counts
/// the lines of the file above `text`; only the start of a file holds frontmatter.
pub(super) fn parse_file<'a>(
    text: &str,
    scope: &Scope,
    arena: &'a Arena,
    report: Option<(&mut Vec<Diagnostic>, &str)>,
    lines_before: usize,
) -> (Document<'a>, Scope) {
    let text = arena.str(text);
    let src = crate::source::Source::new(text).below(lines_before);
    let out = crate::block::scan_with_frontmatter(&src, lines_before == 0);
    let (doc, inner) = crate::tree::build_scoped(&src, arena, out.events, Some(scope));
    if let Some((diags, file)) = report {
        let found = out.findings.iter().chain(&inner.findings);
        diags.extend(found.map(|f| Diagnostic::from_finding(f, &src, Some(file))));
    }
    (doc, inner)
}
