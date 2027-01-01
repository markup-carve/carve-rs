//! Rereading the imported document, and the image, cell and repeated notes it
//! holds.

use super::{
    assess, backticks, cell_note_keys, control_url, enclosing, escaped_note_brackets, is_image,
    math_pairing, reread, tildes,
};

/// comrak's tree of `input`, and the rewritten text it read when
/// [`reread::Keys`] or the pipe rewrite changed the input.
pub(super) struct Reread<'a> {
    pub(super) root: &'a comrak::nodes::AstNode<'a>,
    pub(super) text: Option<String>,
    keys: reread::Keys,
    pipe: Option<char>,
    bracket: Option<char>,
    pub(super) cell_notes: cell_note_keys::Placeholders,
}

impl Reread<'_> {
    /// `text` of the rewritten input with every key read back, for evidence
    /// scanned from the source rather than the tree.
    pub(super) fn read_back(&self, text: &str) -> Option<String> {
        let mut value = self.keys.read_back(text).unwrap_or_else(|| text.to_owned());
        if let Some(key) = self.bracket {
            value = value.replace(key, "\\]");
        }
        if let Some(key) = self.pipe {
            value = value.replace(key, "|");
        }
        (value != text).then_some(value)
    }

    /// `text` with the pipe of each label spelled escaped, as a definition source spells it.
    pub(super) fn escaped_label(&self, text: &str) -> Option<String> {
        let mut value = self
            .keys
            .escaped_label(text)
            .unwrap_or_else(|| text.to_owned());
        if let Some(key) = self.bracket {
            value = value.replace(key, "\\]");
        }
        (value != text).then_some(value)
    }

    pub(super) fn email_keys(&self) -> [(&str, u8); 4] {
        self.keys.email_keys()
    }

    /// The number of pipes that the input has where comrak read `text`.
    pub(super) fn input_pipes(&self, text: &str) -> usize {
        let named = self.cell_notes.authored(text);
        let text = named.as_deref().unwrap_or(text);
        let keyed = self.pipe.map_or(0, |key| text.matches(key).count());
        text.matches('|').count() + keyed + text.matches(self.keys.label()).count()
    }

    /// The text that spells a pipe a table cell decoded in a label.
    pub(super) fn stand_in(&self) -> &str {
        self.keys.label()
    }
}

pub(super) fn read_document<'a>(
    arena: &'a comrak::Arena<'a>,
    input: &str,
    options: &comrak::Options<'_>,
    marker: &str,
    gfm: bool,
) -> Reread<'a> {
    let brackets = gfm.then(|| escaped_note_brackets::rewrite(input)).flatten();
    let input = brackets.as_ref().map_or(input, |(text, _)| text.as_str());
    let cell_notes = gfm
        .then(|| cell_note_keys::rewrite(input, options, brackets.as_ref().map(|&(_, key)| key)))
        .flatten();
    let input = cell_notes.as_ref().map_or(input, |(text, _)| text.as_str());
    let isolate = options
        .extension
        .autolink
        .then(|| reread::isolate::rewrite(input))
        .flatten();
    let input = isolate.as_ref().map_or(input, |(text, _)| text.as_str());
    let pipes = reread::pipes::rewrite(input);
    let first = pipes.as_ref().map_or(input, |(text, _)| text.as_str());
    let mut root = comrak::parse_document(arena, first, options);
    let same_note = gfm.then(|| nested_same_label_source(root, first)).flatten();
    let first = same_note.as_deref().unwrap_or(first);
    if same_note.is_some() {
        root = comrak::parse_document(arena, first, options);
    }
    let tilde = (options.extension.strikethrough && first.contains('~'))
        .then(|| tildes::reread(arena, root, first, options))
        .flatten()
        .map(|(tree, text)| {
            root = tree;
            text
        });
    let tick = {
        let current = tilde.as_deref().unwrap_or(first);
        current
            .contains('`')
            .then(|| backticks::reread(arena, root, current, options))
            .flatten()
    };
    let tilde = match tick {
        Some((tree, text)) => {
            root = tree;
            Some(text)
        }
        None => tilde,
    };
    let first = tilde.as_deref().unwrap_or(first);
    let keys = reread::Keys::new(marker);
    let second = keys.rewrite(first, root, gfm, pipes.as_ref().map(|&(_, key)| key));
    let respelled = second
        .as_ref()
        .and_then(|text| super::dotless_labels::for_reading(text, options, gfm));
    let options = respelled.as_ref().unwrap_or(options);
    if let Some(text) = &second {
        root = comrak::parse_document(arena, text, options);
    }
    let current = second.as_deref().unwrap_or(first);
    let mask = gfm
        .then(|| control_url::mask_split_urls(current, root))
        .flatten();
    let parsed = mask.as_ref().map_or(current, control_url::Mask::text);
    if mask.is_some() {
        root = comrak::parse_document(arena, parsed, options);
    }
    if let Some(tree) = math_pairing::reread(arena, root, parsed, options) {
        root = tree;
    }
    if let Some(text) = &second {
        keys.settle(arena, text, root);
    }
    let pipe = pipes.as_ref().map(|&(_, key)| key);
    if let Some(key) = pipe {
        reread::pipes::settle(root, key);
    }
    if let Some(mask) = mask {
        mask.restore(root);
    }
    let mut text = second
        .or(tilde)
        .or(same_note)
        .or_else(|| pipes.map(|(text, _)| text))
        .or_else(|| cell_notes.as_ref().map(|(text, _)| text.clone()))
        .or_else(|| brackets.as_ref().map(|(text, _)| text.clone()));
    if let Some((_, key)) = isolate {
        reread::isolate::settle(root, key);
        text = text.map(|text| reread::isolate::restored(&text, key));
    }
    let cell_notes = cell_notes.map(|(_, held)| held).unwrap_or_default();
    let bracket = brackets.as_ref().map(|(_, key)| *key);
    // `text` is set where a bracket was rewritten.
    if let (Some(key), Some(text)) = (bracket, &mut text) {
        escaped_note_brackets::settle(root, text, key);
        *text = text.replace(key, "\\]");
    }
    Reread {
        root,
        text,
        keys,
        pipe,
        bracket,
        cell_notes,
    }
}

/// A footnote reference in image text is the text the author wrote: the alt
/// keeps it, as the 0.1 importer kept the image scalar (carve#7052). `around` is
/// the nearest image or table cell around the reference.
pub(super) fn image_note<'a>(
    arena: &'a comrak::Arena<'a>,
    (node, around): (
        &'a comrak::nodes::AstNode<'a>,
        Option<&'a comrak::nodes::AstNode<'a>>,
    ),
    name: &str,
    (read, lines): (&str, &[&str]),
    counts: &mut std::collections::HashMap<String, u32>,
    cell_note_labels: &mut Option<std::collections::HashSet<String>>,
) {
    use comrak::nodes::NodeValue;
    if !around.is_some_and(is_image) {
        if around.is_some() {
            cell_note(arena, node, name, read, counts, cell_note_labels);
        }
        return;
    }
    let pos = node.data.borrow().sourcepos;
    let line = lines.get(pos.start.line.saturating_sub(1));
    let text = line
        .filter(|_| pos.start.line == pos.end.line)
        .and_then(|l| l.get(pos.start.column.saturating_sub(1)..pos.end.column))
        .map_or_else(|| format!("[^{name}]"), str::to_string);
    node.insert_before(arena.alloc(NodeValue::Text(text.into()).into()));
    node.detach();
    *counts.entry(name.to_string()).or_default() += 1;
}

/// Only an escaped pipe puts `|` in a cell's label; the reference stays text
/// unless a definition has the label (carve-rs#5181, carve#7386).
pub(super) fn cell_note<'a>(
    arena: &'a comrak::Arena<'a>,
    node: &'a comrak::nodes::AstNode<'a>,
    name: &str,
    read: &str,
    counts: &mut std::collections::HashMap<String, u32>,
    cell_note_labels: &mut Option<std::collections::HashSet<String>>,
) {
    use comrak::nodes::NodeValue;
    if !name.contains('|') || name.contains("\\|") {
        return;
    }
    let labels = cell_note_labels
        .get_or_insert_with(|| cell_note_labels_of(read, node.ancestors().last().unwrap_or(node)));
    if !labels.contains(&label_fold(name))
        && !labels.contains(&label_fold(&name.replace('|', "\\|")))
    {
        node.insert_before(arena.alloc(NodeValue::Text(format!("[^{name}]").into()).into()));
        node.detach();
        *counts.entry(name.to_string()).or_default() += 1;
    }
}

pub(super) fn label_fold(label: &str) -> String {
    super::super::gfm::case_fold(&label.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Comrak leaves a note empty when its body starts with a definition of that
/// same label. Blank the redundant markers at their authored offsets, then
/// let the ordinary GFM parser read the body and its inline syntax.
pub(super) fn nested_same_label_source(
    root: comrak::nodes::Node<'_>,
    input: &str,
) -> Option<String> {
    use comrak::nodes::NodeValue;
    if !input.contains("[^") {
        return None;
    }
    let lines: Vec<&str> = input.split('\n').collect();
    let starts: Vec<usize> = std::iter::once(0)
        .chain(input.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let mut edits = Vec::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        let NodeValue::FootnoteDefinition(def) = &data.value else {
            continue;
        };
        let line_at = data.sourcepos.start.line.saturating_sub(1);
        let (Some(line), Some(&start)) = (lines.get(line_at), starts.get(line_at)) else {
            continue;
        };
        let at = data.sourcepos.start.column.saturating_sub(1);
        let Some((outer, after)) = note_marker(line, at) else {
            continue;
        };
        let name = label_fold(&def.name);
        if label_fold(outer) != name {
            continue;
        }
        let mut at = after_space(line, after);
        while let Some((inner, end)) = note_marker(line, at) {
            if !valid_note_label(inner) || label_fold(inner) != name {
                break;
            }
            edits.push((start + at, start + end));
            at = after_space(line, end);
        }
    }
    if edits.is_empty() {
        return None;
    }
    let mut repaired = input.as_bytes().to_vec();
    for (from, to) in edits {
        repaired.get_mut(from..to)?.fill(b' ');
    }
    String::from_utf8(repaired).ok()
}

fn valid_note_label(label: &str) -> bool {
    !label.is_empty()
        && label
            .chars()
            .all(|ch| !ch.is_whitespace() && !ch.is_control())
}

fn after_space(line: &str, at: usize) -> usize {
    at + line
        .get(at..)
        .unwrap_or("")
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count()
}

fn note_marker(line: &str, at: usize) -> Option<(&str, usize)> {
    let rest = line.get(at..)?.strip_prefix("[^")?;
    let mut escaped = false;
    for (end, ch) in rest.char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == ']' && rest.get(end + 1..)?.starts_with(':') {
            return Some((rest.get(..end)?, at + 2 + end + 2));
        }
    }
    None
}

/// The folded labels of the note definitions, which a table cell's reference
/// can match (carve-js `gfmTableLabels`).
pub(super) fn cell_note_labels_of<'a>(
    read: &str,
    root: &'a comrak::nodes::AstNode<'a>,
) -> std::collections::HashSet<String> {
    note_definition_labels(read, root)
        .into_iter()
        .map(|(start, end)| label_fold(&read[start..end]))
        .collect()
}

/// The byte ranges of the labels of those note definitions. A note definition
/// interrupts a paragraph (carve#7386), but a line comrak reads as a
/// paragraph continuation, code or raw HTML is none.
pub(super) fn note_definition_labels<'a>(
    read: &str,
    root: &'a comrak::nodes::AstNode<'a>,
) -> Vec<(usize, usize)> {
    use comrak::nodes::NodeValue;
    let mut text = std::collections::HashSet::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        let pos = data.sourcepos;
        match data.value {
            NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_) => {
                text.extend(pos.start.line..=pos.end.line);
            }
            NodeValue::Paragraph => text.extend(pos.start.line + 1..=pos.end.line),
            _ => {}
        }
    }
    definition_labels_off(read, &text, super::super::gfm::note_label)
}

/// The same for the labels that a placeholder makes readable: comrak takes a
/// label with a space for no note, so such a line can also stand in a
/// paragraph outside a list (carve-js `outsideListParagraphs`).
pub(super) fn authored_definition_labels<'a>(
    read: &str,
    root: &'a comrak::nodes::AstNode<'a>,
) -> Vec<(usize, usize)> {
    use comrak::nodes::NodeValue;
    let lines: Vec<&str> = read.lines().collect();
    let mut text = std::collections::HashSet::new();
    let mut notes = Vec::new();
    for node in root.descendants() {
        let data = node.data.borrow();
        let (start, end) = (data.sourcepos.start.line, data.sourcepos.end.line);
        match data.value {
            NodeValue::CodeBlock(_) | NodeValue::HtmlBlock(_) | NodeValue::TableRow(_) => {
                text.extend(start..=end);
            }
            NodeValue::Paragraph => {
                let in_list = node
                    .ancestors()
                    .any(|n| matches!(n.data.borrow().value, NodeValue::List(_)));
                text.extend((start..=end).filter(|at| {
                    in_list || lines.get(at - 1).is_some_and(|line| indented_text(line))
                }));
            }
            NodeValue::FootnoteDefinition(_) => notes.push(start),
            _ => {}
        }
    }
    for line in &notes {
        text.remove(line);
    }
    definition_labels_off(read, &text, super::super::gfm::spaced_note_label)
}

/// Whether the content of a quoted or plain line stands four columns in, where
/// no block starts.
fn indented_text(line: &str) -> bool {
    let mut rest = line;
    loop {
        let content = rest.trim_start_matches(' ');
        if rest.len() - content.len() > 3 || content.starts_with('\t') {
            return true;
        }
        let Some(quoted) = content.strip_prefix('>') else {
            return false;
        };
        rest = quoted.strip_prefix(' ').unwrap_or(quoted);
    }
}

/// The labels of the definitions on the lines of `read` outside `text`.
fn definition_labels_off(
    read: &str,
    text: &std::collections::HashSet<usize>,
    label_of: impl Fn(&str) -> Option<&str>,
) -> Vec<(usize, usize)> {
    let base = read.as_ptr() as usize;
    let mut labels = Vec::new();
    for (at, line) in read.lines().enumerate() {
        if text.contains(&(at + 1)) {
            continue;
        }
        let mut content = line.trim_start();
        // A definition may stand on a quote, list or note marker line.
        loop {
            if let Some(after) = content
                .strip_prefix('>')
                .or_else(|| super::super::gfm::list_marker(content))
            {
                content = after.trim_start();
            } else if let Some(label) = label_of(content) {
                let start = label.as_ptr() as usize - base;
                labels.push((start, start + label.len()));
                content = content[label.len() + "[^]:".len()..].trim_start();
            } else {
                break;
            }
        }
    }
    labels
}

/// cmark-gfm writes no note that nothing references.
pub(super) fn drop_image_notes<'a>(
    root: &'a comrak::nodes::AstNode<'a>,
    counts: &std::collections::HashMap<String, u32>,
) {
    use comrak::nodes::NodeValue;
    if counts.is_empty() {
        return;
    }
    let notes: Vec<_> = root.children().collect();
    for note in notes {
        let unreferenced = match &note.data.borrow().value {
            NodeValue::FootnoteDefinition(def) => counts
                .get(&def.name)
                .is_some_and(|&n| n >= def.total_references),
            _ => false,
        };
        if unreferenced {
            note.detach();
        }
    }
}

/// cmark-gfm keeps the first definition of a note label; comrak keeps the
/// last and leaves the others in place with no reference, where the notes
/// section would swallow every block after them.
pub(super) fn drop_repeated_notes<'a>(root: &'a comrak::nodes::AstNode<'a>) {
    use comrak::nodes::NodeValue;
    let mut first = std::collections::HashMap::new();
    let mut kept = Vec::new();
    for node in root.children() {
        let NodeValue::FootnoteDefinition(def) = &node.data.borrow().value else {
            continue;
        };
        let name = super::super::gfm::case_fold(&def.name);
        if def.total_references == 0 {
            first.entry(name).or_insert(node);
        } else {
            kept.push((name, node));
        }
    }
    if first.is_empty() {
        return;
    }
    for (name, node) in kept {
        if let Some(&authored) = first.get(&name) {
            let label = match &authored.data.borrow().value {
                NodeValue::FootnoteDefinition(def) => def.name.clone(),
                _ => continue,
            };
            if let NodeValue::FootnoteDefinition(def) = &mut node.data.borrow_mut().value {
                def.name.clone_from(&label);
            }
            rename_references(root, &name, &label);
            for child in node.children().collect::<Vec<_>>() {
                child.detach();
            }
            for child in authored.children().collect::<Vec<_>>() {
                node.append(child);
            }
        }
    }
    for node in root.children().collect::<Vec<_>>() {
        let stray = matches!(
            &node.data.borrow().value,
            NodeValue::FootnoteDefinition(def) if def.total_references == 0
        );
        if stray {
            node.detach();
        }
    }
}

pub(super) fn rename_references<'a>(
    root: &'a comrak::nodes::AstNode<'a>,
    folded: &str,
    label: &str,
) {
    use comrak::nodes::NodeValue;
    for node in root.descendants() {
        if let NodeValue::FootnoteReference(note) = &mut node.data.borrow_mut().value
            && super::super::gfm::case_fold(&note.name) == folded
        {
            note.name = label.to_string();
        }
    }
}

/// GFM lets an autolink bind inside link text; the outer link keeps its
/// destination and the inner one becomes its content (C2-I-071, carve#7039).
/// A later bracket pair can make comrak nest ordinary links; there the inner
/// link wins and the outer source stays literal (carve-rs#5396).
pub(super) fn flatten_nested_links<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a comrak::nodes::AstNode<'a>,
    read: &str,
) -> Vec<assess::LostImageLink> {
    use comrak::nodes::NodeValue;
    let is_media = |n: &'a comrak::nodes::AstNode<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Link(_) | NodeValue::Image(_)
        )
    };
    let nested: Vec<_> = enclosing(root, is_media)
        .filter(|(n, media)| media.is_some() && matches!(n.data.borrow().value, NodeValue::Link(_)))
        .map(|(n, _)| n)
        .collect();
    if nested.is_empty() {
        return Vec::new();
    }
    let mut lost_image_links = Vec::new();
    let starts: Vec<usize> = std::iter::once(0)
        .chain(read.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    for link in nested {
        if let Some(outer) = link.parent()
            && matches!(outer.data.borrow().value, NodeValue::Link(_))
            && restore_inner_link(arena, outer, link, read, &starts)
        {
            continue;
        }
        lost_image_links.extend(assess::lost_image_link(link));
        for child in link.children().collect::<Vec<_>>() {
            link.insert_before(child);
        }
        link.detach();
    }
    lost_image_links
}

/// A later bracket pair reopens link matching in GFM. Comrak can instead
/// attach the outer destination, so keep its source delimiters as text.
pub(super) fn restore_inner_link<'a>(
    arena: &'a comrak::Arena<'a>,
    outer: &'a comrak::nodes::AstNode<'a>,
    inner: &'a comrak::nodes::AstNode<'a>,
    read: &str,
    starts: &[usize],
) -> bool {
    use comrak::nodes::NodeValue;
    let children: Vec<_> = outer.children().collect();
    if !children.iter().any(|&child| std::ptr::eq(child, inner)) {
        return false;
    }
    let pos = outer.data.borrow().sourcepos;
    let Some(last) = children.last().map(|child| child.data.borrow().sourcepos) else {
        return false;
    };
    let offset = |line: usize, column: usize| {
        starts
            .get(line.checked_sub(1)?)
            .and_then(|start| start.checked_add(column.checked_sub(1)?))
    };
    let inner_end = inner.data.borrow().sourcepos.end;
    let inner_start = inner.data.borrow().sourcepos.start;
    let ordinary_link = offset(inner_start.line, inner_start.column)
        .and_then(|at| read.as_bytes().get(at))
        == Some(&b'[');
    if !ordinary_link {
        return false;
    }
    let Some(later_start) =
        offset(inner_end.line, inner_end.column).and_then(|at| at.checked_add(1))
    else {
        return false;
    };
    let Some((start, end, content_end)) = offset(pos.start.line, pos.start.column)
        .zip(offset(pos.end.line, pos.end.column).and_then(|at| at.checked_add(1)))
        .zip(offset(last.end.line, last.end.column).and_then(|at| at.checked_add(1)))
        .map(|((start, end), content_end)| (start, end, content_end))
    else {
        return false;
    };
    let Some(prefix) = read.get(start..start.saturating_add(1)) else {
        return false;
    };
    let Some(suffix) = read.get(content_end..end) else {
        return false;
    };
    let later = read.get(later_start..content_end).unwrap_or("");
    if prefix != "[" || !suffix.starts_with(']') || !later.contains('[') || !later.contains(']') {
        return false;
    }
    outer.insert_before(arena.alloc(NodeValue::Text(prefix.to_owned().into()).into()));
    for child in children {
        outer.insert_before(child);
    }
    outer.insert_before(arena.alloc(NodeValue::Text(suffix.to_owned().into()).into()));
    outer.detach();
    true
}

/// Keeps every footnote reference in image text as the text the author wrote,
/// and one a table cell cannot hold as its text.
pub(super) fn keep_image_notes<'a>(
    arena: &'a comrak::Arena<'a>,
    root: &'a comrak::nodes::AstNode<'a>,
    read: &str,
) {
    use comrak::nodes::NodeValue;
    if !read.contains("[^") {
        return;
    }
    let holds_text = |n: &'a comrak::nodes::AstNode<'a>| {
        matches!(
            n.data.borrow().value,
            NodeValue::Image(_) | NodeValue::TableCell
        )
    };
    let refs: Vec<_> = enclosing(root, holds_text)
        .filter_map(|(node, around)| match &node.data.borrow().value {
            NodeValue::FootnoteReference(note) => Some(((node, around), note.name.clone())),
            _ => None,
        })
        .collect();
    let mut notes = std::collections::HashMap::new();
    let mut cell_labels = None;
    let lines: Vec<&str> = read.split('\n').collect();
    for (place, name) in refs {
        image_note(
            arena,
            place,
            &name,
            (read, &lines),
            &mut notes,
            &mut cell_labels,
        );
    }
    drop_image_notes(root, &notes);
}
