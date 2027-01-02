use super::LintOptions;
use crate::api;
use crate::options::{HeadingIds, RenderOptions};
use crate::view::V;
use crate::write::node::for_each_slot;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The edits of [`apply`].
pub struct Applied {
    /// How many headings they fix.
    pub count: usize,
    /// The start, the end and the length of the new text of each edit.
    pub spans: Vec<(usize, usize, usize)>,
}

struct Edit {
    start: usize,
    end: usize,
    text: String,
}

fn walk<'a>(node: &'a Value, found: &mut Vec<&'a Value>) {
    found.push(node);
    for_each_slot(V::Json(node), false, &mut |slot, _, _| {
        for child in slot {
            if let V::Json(child) = child {
                walk(child, found);
            }
        }
    });
}

fn offset(node: &Value, edge: &str) -> Option<usize> {
    usize::try_from(node.get("pos")?.get(edge)?.as_u64()?).ok()
}

fn id_block(id: &str) -> Option<String> {
    if id.is_empty() || id.contains(['"', '\\', '\n', '\r']) {
        return None;
    }
    if id
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b':' | b'.'))
    {
        Some(format!("{{#{id}}}"))
    } else {
        Some(format!("{{id=\"{id}\"}}"))
    }
}

fn insertion(source: &str, heading: &Value, id: &str) -> Option<Edit> {
    let first = heading
        .get("children")?
        .as_array()?
        .iter()
        .find_map(|n| offset(n, "startOffset"))?;
    let mut line = first;
    while line > 0 && source.as_bytes().get(line - 1) != Some(&b'\n') {
        line -= 1;
    }
    let before = source.get(line..first)?;
    let trimmed = before.trim_end_matches([' ', '\t']);
    let sign = trimmed.chars().last().filter(|c| matches!(c, '=' | '#'))?;
    let run = trimmed.trim_end_matches(sign).len();
    let marker = &trimmed[run..];
    if marker.len() > 6 || trimmed.len() == before.len() {
        return None;
    }
    let lead = &before[..run];
    let at = line + lead.len();
    let eol = if line >= 2 && source.as_bytes().get(line - 2) == Some(&b'\r') {
        "\r\n"
    } else {
        "\n"
    };
    let continuation: String = lead
        .chars()
        .map(|c| {
            if c == '>' || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();
    Some(Edit {
        start: at,
        end: at,
        text: format!("{}{eol}{continuation}", id_block(id)?),
    })
}

fn reference_id(node: &Value) -> Option<&str> {
    match node.get("type")?.as_str()? {
        "xref" if node.get("namespace")?.as_str()? == "heading" => node.get("key")?.as_str(),
        // The id of a text fragment link such as `#id:~:text=x` ends at `:~:`, so `reference_edit` refuses it.
        "link" | "link_reference_definition" => {
            let fragment = node.get("href")?.as_str()?.strip_prefix('#')?;
            fragment.split(":~:").next()
        }
        _ => None,
    }
}

/// The id that a fragment names.
#[must_use]
pub fn decoded(fragment: &str) -> Option<String> {
    let bytes = fragment.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        if byte == b'%' {
            let hex = |b: u8| match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            };
            if let (Some(a), Some(b)) = (
                bytes.get(at + 1).and_then(|&b| hex(b)),
                bytes.get(at + 2).and_then(|&b| hex(b)),
            ) {
                out.push((a << 4) | b);
                at += 3;
                continue;
            }
        }
        out.push(byte);
        at += 1;
    }
    String::from_utf8(out).ok()
}

/// The words of raw content, any of which may name an id; `None` where a character reference may hide one.
fn raw_words(all: &[&Value]) -> Option<HashSet<String>> {
    let mut found = HashSet::new();
    for node in all {
        if !matches!(
            kind(node),
            Some("raw_block" | "raw_inline")
        ) {
            continue;
        }
        if let Some(raw) = node.get("value").and_then(Value::as_str) {
            if raw.split('=').skip(1).any(|value| {
                let value = value.trim_start();
                value
                    .strip_prefix(['"', '\''])
                    .unwrap_or(value)
                    .trim_start()
                    .starts_with('&')
            }) {
                return None;
            }
            for tail in raw.split('#').skip(1) {
                let fragment = tail
                    .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
                    .next()
                    .unwrap_or("");
                if fragment.contains('&') {
                    return None;
                }
            }
            let words =
                raw.split(|c: char| c.is_whitespace() || "\"'`<>=#()[]{},;:&./?!\\".contains(c));
            found.extend(words.filter_map(decoded));
        }
    }
    Some(found)
}

/// The ids that the elements of raw content carry.
fn raw_ids(raw: &str) -> impl Iterator<Item = &str> {
    raw.match_indices('=').filter_map(|(equals, _)| {
        let name = raw[..equals].trim_end();
        let at = name.len().checked_sub(2)?;
        let before = name.get(..at)?.chars().next_back();
        if !name.get(at..)?.eq_ignore_ascii_case("id")
            || before.is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        {
            return None;
        }
        let value = raw[equals + 1..].trim_start();
        let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
        value
            .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>'))
            .next()
    })
}

/// The literal fragment at the destination of a reference definition, after its label.
fn definition_fragment(part: &str, fragment: &str) -> Option<usize> {
    let (_, tail) = part.split_once("]:")?;
    let tail = tail.trim_start_matches([' ', '\t']);
    let tail = tail.strip_prefix('<').unwrap_or(tail);
    let after = tail.strip_prefix(fragment)?.bytes().next();
    matches!(after, None | Some(b' ' | b'\t' | b'\n' | b'\r' | b'>'))
        .then(|| part.len() - tail.len())
}

/// Where the fragment `#old` of a reference starts in its source `part`, and how far before it the edit starts.
fn fragment_at(kind: &str, part: &str, old: &str) -> Option<(usize, usize)> {
    let (needle, prefix) = match kind {
        "xref" => (format!("</#{old}>"), 2),
        "link" => (format!("](#{old}"), 2),
        _ => (format!("#{old}"), 0),
    };
    let at = if kind == "link_reference_definition" {
        definition_fragment(part, &needle)?
    } else {
        part.find(&needle)?
    };
    let rest = part.get(at + needle.len()..)?;
    let closed = kind != "link" || matches!(rest.bytes().next(), Some(b')' | b' ' | b'\t'));
    (closed && !rest.contains(&needle)).then_some((at, prefix))
}

fn reference_edit(source: &str, node: &Value, old: &str, new: &str) -> Option<Edit> {
    let start = offset(node, "startOffset")?;
    let part = source.get(start..offset(node, "endOffset")?)?;
    let (at, prefix) = fragment_at(node.get("type")?.as_str()?, part, old)?;
    let from = start + at + prefix;
    Some(Edit {
        start: from,
        end: from + old.len() + 1,
        text: format!("#{new}"),
    })
}

fn stem(id: &str) -> Option<&str> {
    id.rsplit_once('-')
        .filter(|(_, suffix)| suffix.bytes().all(|b| b.is_ascii_digit()))
        .map(|(stem, _)| stem)
}

fn is_raw(node: &Value) -> bool {
    matches!(
        kind(node),
        Some("raw_block" | "raw_inline")
    )
}

struct Ids {
    /// The generated id of each heading, by the offset where it starts.
    generated: HashMap<usize, String>,
    taken: HashSet<String>,
    /// Generated ids without their last number: such an id may be the `-2` of a repeated one and shift with it.
    stems: HashSet<String>,
}

/// The ids that the render gives notes, their marks and titled blocks (C2-H-156, C2-H-202).
fn allocated_ids(source: &str, resolved: &[&Value], options: &RenderOptions) -> Vec<String> {
    let allocates = |node: &&Value| {
        matches!(
            kind(node),
            Some("footnote_ref" | "inline_footnote" | "admonition" | "directive")
        )
    };
    if !resolved.iter().any(allocates) {
        return Vec::new();
    }
    let html = api::render(source, options).unwrap_or_default();
    // Text writes its `<` escaped, so each one opens a tag.
    html.split('<')
        .filter_map(|tag| tag.split('>').next()?.split_once(" id=\""))
        .filter_map(|(_, rest)| rest.split('"').next())
        .filter(|id| id.starts_with("fn") || id.starts_with("adm-"))
        .map(str::to_string)
        .collect()
}

fn kind(node: &Value) -> Option<&str> {
    node.get("type").and_then(Value::as_str)
}

fn resolved_ids(resolved: &[&Value], authored: &[&Value], allocated: Vec<String>) -> Ids {
    let mut ids = Ids {
        generated: HashMap::new(),
        taken: HashSet::new(),
        stems: HashSet::new(),
    };
    // C2-A-039: an id in the value of a snippet definition is no anchor.
    let mut values = Vec::new();
    for definition in resolved.iter().filter(|n| kind(n) == Some("snippet_definition")) {
        walk(definition, &mut values);
    }
    let dropped: HashSet<_> = values.into_iter().map(std::ptr::from_ref).collect();
    for node in resolved {
        if let Some(id) = node
            .get("attrs")
            .and_then(|a| a.get("id"))
            .and_then(Value::as_str)
            .filter(|_| !dropped.contains(&std::ptr::from_ref(*node)))
        {
            ids.taken.insert(id.to_string());
        }
        if kind(node) != Some("heading") {
            continue;
        }
        if let (Some(at), Some(id)) = (
            offset(node, "startOffset"),
            node.get("generatedId").and_then(Value::as_str),
        ) {
            ids.generated.insert(at, id.to_string());
            ids.taken.insert(id.to_string());
            ids.stems.extend(stem(id).map(str::to_string));
        }
    }
    for id in allocated {
        // `adm-1` has no counter behind its number, as `adm-1-2` has.
        let counted = stem(&id).filter(|stem| stem.ends_with(|c: char| c.is_ascii_digit()));
        ids.stems.extend(counted.map(str::to_string));
        ids.taken.insert(id);
    }
    for node in authored.iter().filter(|n| is_raw(n)) {
        if let Some(raw) = node.get("value").and_then(Value::as_str) {
            ids.taken.extend(raw_ids(raw).map(str::to_string));
        }
    }
    ids
}

fn references_by_id<'a>(all: &[&'a Value]) -> HashMap<String, Vec<&'a Value>> {
    let mut found: HashMap<String, Vec<&Value>> = HashMap::new();
    for node in all {
        if let Some(id) = reference_id(node) {
            found
                .entry(decoded(id).unwrap_or_else(|| id.to_string()))
                .or_default()
                .push(node);
        }
    }
    found
}

struct Context<'a> {
    source: &'a str,
    mode: HeadingIds,
    ids: Ids,
    references: HashMap<String, Vec<&'a Value>>,
    raw: HashSet<String>,
}

/// The id for the heading, or `None` where it has none, is taken, or would shift the id of another heading.
fn new_id(heading: &Value, old: &str, context: &Context) -> Option<String> {
    let text = api::standard::plain_text(heading.get("children")?.as_array()?);
    if !text.chars().any(char::is_alphanumeric) {
        return None;
    }
    let ids = &context.ids;
    if ids.stems.contains(old) || stem(old).is_some_and(|base| ids.taken.contains(base)) {
        return None;
    }
    let id = api::heading_id(text.trim(), context.mode)?;
    if ids.taken.contains(&id) && id != old {
        return None;
    }
    id_block(&id).map(|_| id)
}

fn reference_edits(context: &Context, old: &str, id: &str) -> Option<Vec<Edit>> {
    context
        .references
        .get(old)
        .into_iter()
        .flatten()
        .filter(|node| {
            kind(node) != Some("link")
                || node.get("refForm").is_none()
        })
        .map(|node| reference_edit(context.source, node, old, id))
        .collect()
}

/// The offset of the snippet use that the heading's finding reports, and the edits of its fix.
fn heading_plan(heading: &Value, context: &mut Context) -> Option<(usize, Vec<Edit>)> {
    if heading
        .get("attrs")
        .and_then(|a| a.get("id"))
        .and_then(Value::as_str)
        .is_some()
    {
        return None;
    }
    let old = context
        .ids
        .generated
        .get(&offset(heading, "startOffset")?)?
        .clone();
    let (use_start, _, _) = super::snippets::first_use(V::Json(heading))?;
    let id = new_id(heading, &old, context)?;
    if context.raw.contains(&old) {
        return None;
    }
    let mut edits = vec![insertion(context.source, heading, &id)?];
    edits.extend(reference_edits(context, &old, &id)?);
    context.ids.taken.insert(id);
    Some((use_start, edits))
}

/// The source with the edits applied, or `None` where two of them overlap.
fn splice(source: &str, mut edits: Vec<Edit>) -> Option<String> {
    edits.sort_by_key(|e| (e.start, e.end));
    if edits.windows(2).any(|pair| {
        pair.first()
            .zip(pair.get(1))
            .is_some_and(|(left, right)| left.end > right.start)
    }) {
        return None;
    }
    let mut output =
        String::with_capacity(source.len() + edits.iter().map(|e| e.text.len()).sum::<usize>());
    let mut cursor = 0;
    for edit in edits {
        output.push_str(source.get(cursor..edit.start)?);
        output.push_str(&edit.text);
        cursor = edit.end;
    }
    output.push_str(source.get(cursor..)?);
    Some(output)
}

/// The source with the fix of each heading whose finding starts at an offset in `reported`, and the edits. Without
/// `lint_settings` the mode of the ids is unknown, so a reference to an id that the default mode does not give stops them.
#[must_use]
pub fn apply(
    source: &str,
    lint_settings: Option<&LintOptions>,
    reported: &BTreeSet<usize>,
) -> Option<(String, Applied)> {
    let defaults = LintOptions::default();
    let options = lint_settings.unwrap_or(&defaults);
    if options.heading_ids == HeadingIds::Off || reported.is_empty() {
        return None;
    }
    let parse_options = crate::options::ParseOptions {
        heading_ids: options.heading_ids,
        ..crate::options::ParseOptions::default()
    };
    let tree = api::parse(source.as_bytes(), &parse_options).ok()?;
    let document: Value = serde_json::from_str(&api::encode_tree(&tree)).ok()?;
    let mut all = Vec::new();
    walk(&document, &mut all);
    let raw = raw_words(&all)?;
    // The headings of an included file take ids too, and this pass does not read them.
    if all
        .iter()
        .any(|n| kind(n) == Some("include"))
    {
        return None;
    }
    let render_options = parse_options.render_options();
    let (resolved, _, _) =
        crate::resolved_owned_expanded(tree.document(), &render_options, &mut Vec::new());
    let resolved = api::deep_json(&crate::owned_json(&resolved)).ok()?;
    let mut resolved_nodes = Vec::new();
    walk(&resolved, &mut resolved_nodes);
    let mut context = Context {
        source,
        mode: options.heading_ids,
        ids: resolved_ids(
            &resolved_nodes,
            &all,
            allocated_ids(source, &resolved_nodes, &render_options),
        ),
        references: references_by_id(&all),
        raw,
    };
    if lint_settings.is_none()
        && context
            .references
            .keys()
            .any(|id| !context.ids.taken.contains(id))
    {
        return None;
    }
    let mut edits = Vec::new();
    let mut count = 0;
    for heading in all
        .iter()
        .filter(|n| kind(n) == Some("heading"))
    {
        if let Some((use_start, plan)) = heading_plan(heading, &mut context)
            && reported.contains(&use_start)
        {
            count += 1;
            edits.extend(plan);
        }
    }
    if edits.is_empty() {
        return None;
    }
    let spans = edits
        .iter()
        .map(|edit| (edit.start, edit.end, edit.text.len()))
        .collect();
    splice(source, edits).map(|output| (output, Applied { count, spans }))
}
