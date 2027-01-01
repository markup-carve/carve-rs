//! Private Markdown export blocks stage.

use super::*;

/// Keeps a paragraph line from reading as a block of its own: a list marker,
/// a quote, a heading, a thematic break, a setext underline, or code by its
/// indentation. Spaces and tabs at the edges of a line are layout and go.
/// A line a backslash keeps from opening a list item, a quote, a heading, a
/// thematic break or a setext underline.
pub(super) fn opens_block(text: &str, first: bool) -> bool {
    static PLUS_FIRST: Re = LazyLock::new(|| Regex::new(r"^[-+]([ \t]|$)").ok());
    static PLUS_LATER: Re = LazyLock::new(|| Regex::new(r"^[-+][ \t]+\S").ok());
    static ATX: Re = LazyLock::new(|| Regex::new(r"^#{1,6}([ \t]|$)").ok());
    static BREAK: Re = LazyLock::new(|| {
        Regex::new(r"^(?:-(?:[ \t]*-){2,}|_(?:[ \t]*_){2,}|\*(?:[ \t]*\*){2,})[ \t]*$").ok()
    });
    static SETEXT: Re = LazyLock::new(|| Regex::new(r"^(?:=+|-+)[ \t]*$").ok());
    hit(if first { &PLUS_FIRST } else { &PLUS_LATER }, text)
        || text.starts_with('>')
        || hit(&ATX, text)
        || hit(&BREAK, text)
        || (!first && hit(&SETEXT, text))
}

pub(super) fn protect_line(line: &str, first: bool) -> String {
    static ORDERED: Re = LazyLock::new(|| Regex::new(r"^\d{1,9}[.)]([ \t]|$)").ok());
    static FOOTNOTE: Re = LazyLock::new(|| Regex::new(r"^\[\^(?:[^\]\\]|\\.)+\]:").ok());
    let mut text = hard_break_end(line.trim_matches([' ', '\t']));
    if text.is_empty() {
        return text;
    }
    if text.starts_with('|') || opens_block(&text, first) {
        text.insert(0, '\\');
    }
    if let Some(found) = ORDERED.as_ref().and_then(|r| r.find(&text)) {
        let digits = text[..found.end()].find(['.', ')']).unwrap_or(0);
        text.insert(digits, '\\');
    }
    if let Some(found) = FOOTNOTE.as_ref().and_then(|r| r.find(&text)) {
        text.insert(found.end() - 1, '\\');
    }
    text
}

/// A hard break keeps its backslash as the last character of the line, with no space before it.
pub(super) fn hard_break_end(text: &str) -> String {
    let backslashes = text.len() - text.trim_end_matches('\\').len();
    match text.strip_suffix('\\') {
        Some(body) if backslashes % 2 == 1 => format!("{}\\", body.trim_end_matches([' ', '\t'])),
        _ => text.to_string(),
    }
}

pub(super) fn is_delimiter_row(line: &str, above: &str) -> bool {
    if !line
        .chars()
        .all(|c| matches!(c, ' ' | '\t' | '|' | ':' | '-'))
    {
        return false;
    }
    let cells = line.trim().strip_prefix('|').unwrap_or(line.trim());
    let cells = cells.strip_suffix('|').unwrap_or(cells);
    let parts: Vec<_> = cells.split('|').collect();
    (parts.len() == 1 || above.contains('|'))
        && parts.iter().all(|cell| {
            let cell = cell.trim();
            let cell = cell.strip_prefix(':').unwrap_or(cell);
            let cell = cell.strip_suffix(':').unwrap_or(cell);
            !cell.is_empty() && cell.chars().all(|c| c == '-')
        })
}

pub(super) fn protect_lines(text: &str, reset_on_blank: bool) -> Vec<String> {
    let lines: Vec<_> = text.split('\n').collect();
    let mut previous = "";
    let mut first = true;
    lines
        .iter()
        .map(|line| {
            let mut written = protect_line(line, first);
            if !first && !written.starts_with('\\') && is_delimiter_row(line, previous) {
                if let Some(at) = written.find('|') {
                    written.insert(at, '\\');
                } else {
                    written.insert(0, '\\');
                }
            }
            first = (first && written.is_empty())
                || (reset_on_blank && line.trim_matches([' ', '\t']).is_empty());
            previous = line;
            written
        })
        .collect()
}

pub(super) fn paragraph_text(text: &str) -> String {
    // Dropped lines at the end leave their line feeds.
    let content = text.trim_end_matches('\n');
    let terminal = (content.len() < text.len())
        .then(|| {
            let count = content.len() - content.trim_end_matches('\\').len();
            (count % 2 == 1)
                .then(|| format!("{}<br>", content.strip_suffix('\\').unwrap_or(content)))
        })
        .flatten();
    let text = terminal.as_deref().unwrap_or(content);
    let lines = protect_lines(text, false);
    let last = lines.len().saturating_sub(1);
    lines
        .iter()
        .enumerate()
        .filter(|(at, line)| !line.is_empty() || *at == last)
        .map(|(_, line)| line.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The Markdown written so far for a run of blocks, and the marker of the
/// list it ends with.
#[derive(Default)]
pub(super) struct BlockRun {
    pub(super) out: String,
    previous: Option<&'static str>,
}

/// The blocks of a container.
pub(super) fn blocks<'v>(m: &mut State<'_, 'v>, nodes: &'v [Value]) -> R {
    let mut run = BlockRun::default();
    write_blocks(m, &mut run, nodes)?;
    Ok(run.out)
}

/// Two lists in a row keep apart only where their markers differ, so the
/// second of two lists with the same bullet or delimiter takes the other one.
/// A flattened container writes its blocks into the same run, so a list
/// after it compares with the last block it wrote (carve#7147).
pub(super) fn write_blocks<'v>(
    m: &mut State<'_, 'v>,
    run: &mut BlockRun,
    nodes: &'v [Value],
) -> Result<(), Error> {
    m.x.enter()?;
    for node in nodes {
        write_block(m, run, node)?;
    }
    m.x.leave();
    Ok(())
}

pub(super) fn write_block<'v>(
    m: &mut State<'_, 'v>,
    run: &mut BlockRun,
    node: &'v Value,
) -> Result<(), Error> {
    if is_flattened(node) {
        return write_flat(m, run, node);
    }
    if ty(node) == "list" {
        let mark = list_mark(node);
        let used = if run.previous == Some(mark) {
            alternate_mark(mark)
        } else {
            mark
        };
        run.out.push_str(&block(m, node, Some(used))?);
        run.previous = Some(used);
        return Ok(());
    }
    write_text(run, &block(m, node, None)?);
    Ok(())
}

/// A flattened container keeps its sibling run, with optional source comments around that run.
pub(super) fn write_flat<'v>(
    m: &mut State<'_, 'v>,
    run: &mut BlockRun,
    node: &'v Value,
) -> Result<(), Error> {
    let markers = carrier_markers(m, node);
    let admonition = ty(node) == "admonition";
    let Some(markers) = markers else {
        attributes_loss(m, node);
        return flatten(m, run, node);
    };
    if !admonition {
        attributes_loss(m, node);
    }
    run.out.push_str(&markers.head);
    m.carrier_depth += 1;
    m.admonition_depth += usize::from(admonition);
    let written = flatten(m, run, node);
    m.carrier_depth -= 1;
    m.admonition_depth -= usize::from(admonition);
    written?;
    run.out.push_str(&markers.tail);
    run.previous = None;
    Ok(())
}

pub(super) fn write_text(run: &mut BlockRun, written: &str) {
    if written.is_empty() {
        return;
    }
    run.out.push_str(written);
    run.previous = None;
}

/// The containers Markdown has no form for: their title lines and blocks
/// join the blocks around them.
pub(super) fn is_flattened(node: &Value) -> bool {
    matches!(
        ty(node),
        "section"
            | "admonition"
            | "directive"
            | "div"
            | "definition_list"
            | "include"
            | "block_extension"
    )
}

pub(super) fn flatten<'v>(
    m: &mut State<'_, 'v>,
    run: &mut BlockRun,
    node: &'v Value,
) -> Result<(), Error> {
    match ty(node) {
        "admonition" | "directive" => titled(m, run, node),
        "div" => {
            if let Some(converted) = list_table_div_as_table(m.x, node) {
                let label = sv(node, "groupLabel")
                    .map_or_else(String::new, |l| strong_line(&escape_text(l, false)));
                write_text(
                    run,
                    &format!("{label}{}", converted_table(m, node, converted)?),
                );
                return Ok(());
            }
            m.x.loss(
                node,
                "markdown-container-flattened",
                "Flattened a container in Markdown",
            );
            titled(m, run, node)
        }
        "definition_list" => definition_list(m, run, node),
        "include" if node.get("children").is_none() => {
            let caption = m.caption(node);
            let line = m.x.unexpanded_include(node);
            let written = format!("{}\n\n", paragraph_text(&escape_text(&line, false)));
            write_text(run, &captioned(m, node, written, caption, "\n")?);
            Ok(())
        }
        "block_extension" => {
            if let Some(converted) = list_table_as_table(m.x, node) {
                let label = node
                    .pointer("/props/label")
                    .and_then(Value::as_str)
                    .map_or_else(String::new, |l| strong_line(&escape_text(l, false)));
                let table = converted_table(m, node, converted)?;
                write_text(run, &format!("{label}{table}"));
                return Ok(());
            }
            let fallback = list(node, "fallback");
            let nodes = if fallback.is_empty() {
                children(node)
            } else {
                fallback
            };
            write_blocks(m, run, nodes)
        }
        _ => write_blocks(m, run, children(node)),
    }
}

pub(super) fn titled<'v>(
    m: &mut State<'_, 'v>,
    run: &mut BlockRun,
    node: &'v Value,
) -> Result<(), Error> {
    write_text(run, &title_lines(m, node)?);
    write_blocks(m, run, children(node))
}

pub(super) fn list_mark(node: &Value) -> &'static str {
    let marker = node.get("marker").unwrap_or(&Value::Null);
    if sv(marker, "kind") == Some("ordered") {
        return if sv(marker, "delimiter") == Some(")") {
            ")"
        } else {
            "."
        };
    }
    match sv(marker, "char") {
        Some("*") => "*",
        Some("+") => "+",
        _ => "-",
    }
}

pub(super) fn alternate_mark(mark: &str) -> &'static str {
    match mark {
        "." => ")",
        ")" => ".",
        "-" => "*",
        _ => "-",
    }
}

pub(super) const ATTRIBUTE_BLOCKS: [&str; 12] = [
    "heading",
    "paragraph",
    "code_block",
    "block_quote",
    "list",
    "table",
    "thematic_break",
    "admonition",
    "directive",
    "line_block",
    "definition_list",
    "figure_group",
];

pub(super) fn attributes_loss<'v>(m: &mut State<'_, 'v>, node: &'v Value) {
    if ATTRIBUTE_BLOCKS.contains(&ty(node)) && has_attributes(node) {
        m.x.loss(
            node,
            "markdown-attributes-dropped",
            "Dropped block attributes in Markdown",
        );
    }
}

pub(super) fn block<'v>(m: &mut State<'_, 'v>, node: &'v Value, mark: Option<&'static str>) -> R {
    if m.roundtrip && ty(node) == "figure_group" {
        attributes_loss(m, node);
        return carried_figure(m, node);
    }
    if m.roundtrip && ty(node) == "line_block" {
        attributes_loss(m, node);
        return carried_line_block(m, node);
    }
    if is_flattened(node) {
        // A flattened container written on its own, outside a run of its siblings.
        let mut run = BlockRun::default();
        write_block(m, &mut run, node)?;
        return Ok(run.out);
    }
    attributes_loss(m, node);
    match ty(node) {
        "list" => list_block(m, node, mark.unwrap_or_else(|| list_mark(node))),
        _ => BLOCKS
            .iter()
            .find(|(name, _)| *name == ty(node))
            .map_or_else(|| Ok(String::new()), |(_, handler)| handler(m, node)),
    }
}

type BlockFn = for<'v> fn(m: &mut State<'_, 'v>, node: &'v Value) -> R;

pub(super) const BLOCKS: &[(&str, BlockFn)] = &[
    ("heading", block_heading),
    ("paragraph", block_paragraph),
    ("leaf_extension", block_leaf_extension),
    ("code_block", block_code_block),
    ("block_quote", block_block_quote),
    ("thematic_break", block_thematic_break),
    ("table", block_table),
    ("line_block", block_line_block),
    ("figure_group", block_figure_group),
    ("raw_block", block_raw_block),
    ("abbreviation_def", block_abbreviation_def),
    ("frontmatter", block_frontmatter),
    ("link_reference_definition", block_link_reference_definition),
];

pub(super) fn block_heading<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    heading(m, node)
}

pub(super) fn block_paragraph<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let text = paragraph_text(&inlines(m, children(node))?);
    let caption = m.caption(node);
    if text.is_empty() && caption.is_none() {
        return Ok(String::new());
    }
    let written = format!("{text}\n\n");
    captioned(m, node, written, caption, "\n")
}

/// C2-A-222: a leaf extension with no handler is its label, as an inline extension is its content.
pub(super) fn block_leaf_extension<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let text = paragraph_text(&inlines(m, children(node))?);
    Ok(if text.is_empty() {
        String::new()
    } else {
        format!("{text}\n\n")
    })
}

pub(super) fn block_code_block<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let written = code_block(m, node);
    let caption = m.caption(node);
    captioned(m, node, written, caption, "\n")
}

pub(super) fn block_block_quote<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    m.quote_depth += 1;
    let inner = blocks(m, children(node));
    m.quote_depth -= 1;
    let written = quote(&inner?);
    let caption = m.caption(node);
    captioned(m, node, written, caption, "\n\n")
}

pub(super) fn block_thematic_break<'v>(_m: &mut State<'_, 'v>, _node: &'v Value) -> R {
    Ok("---\n\n".into())
}

pub(super) fn block_table<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    table(m, node)
}

pub(super) fn block_line_block<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    line_block(m, node)
}

pub(super) fn block_figure_group<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    figure_group(m, node)
}

pub(super) fn block_raw_block<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    if sv(node, "format") != Some("html") {
        m.x.raw_dropped(node, true);
        return Ok(String::new());
    }
    m.x.loss(node, "raw-html-escaped", "Escaped raw HTML in Markdown");
    let text = protect_lines(&escape_raw_html(sv(node, "value").unwrap_or("")), true).join("\n");
    let text = if m.quote_depth > 0 {
        text.strip_suffix('\n').unwrap_or(&text)
    } else {
        trim_end_line(&text)
    };
    if text.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{text}\n\n"))
}

/// The uses can follow the definition, so `Exporter::drop_used_definitions` takes this loss back once they are written.
pub(super) fn block_abbreviation_def<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let message = "Dropped an abbreviation definition that nothing uses in Markdown";
    m.x.loss(node, "markdown-abbreviation-dropped", message);
    Ok(String::new())
}

pub(super) fn block_link_reference_definition<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(link_definition(m, node))
}

pub(super) fn line_block<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let mut lines = Vec::new();
    for line in children(node) {
        if ty(line) != "line" {
            continue;
        }
        let kids = children(line);
        let kids = match kids.split_last() {
            Some((end, rest)) if ty(end) == "hard_break" => rest,
            _ => kids,
        };
        let prior_verse = std::mem::replace(&mut m.verse, VerseMode::Line);
        let written = inlines(m, kids);
        m.verse = prior_verse;
        lines.push(paragraph_text(&written?));
    }
    Ok(if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", lines.join("\\\n"))
    })
}

pub(super) fn definition_list<'v>(
    m: &mut State<'_, 'v>,
    run: &mut BlockRun,
    node: &'v Value,
) -> Result<(), Error> {
    for child in children(node) {
        match ty(child) {
            "definition_term" => write_text(run, &strong_line(&inlines(m, children(child))?)),
            "definition_description" => write_blocks(m, run, children(child))?,
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn figure_group<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let mut out = String::new();
    for child in children(node) {
        out.push_str(&panel(m, child)?);
    }
    if let Some(caption) = slot(node, "caption") {
        caption_loss(m, node);
        out.push_str(&strong_line(&caption_text(m, caption)?));
    }
    Ok(out)
}

/// A figure group is written as panels, but its source fence still brackets those panels.
pub(super) fn carried_figure<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let Some(markers) = carrier_markers(m, node) else {
        if m.admonition_depth > 0 {
            m.x.loss(
                node,
                "markdown-container-flattened",
                "Flattened a container in Markdown",
            );
        }
        return figure_group(m, node);
    };
    m.carrier_depth += 1;
    let body: R = children(node).iter().map(|child| panel(m, child)).collect();
    m.carrier_depth -= 1;
    let body = body?;
    let caption = match slot(node, "caption") {
        Some(caption) => {
            caption_loss(m, node);
            strong_line(&caption_text(m, caption)?)
        }
        None => String::new(),
    };
    Ok(format!("{}{body}{}{caption}", markers.head, markers.tail))
}

/// A line block is not flattened by the writer, but its Markdown lines still lose the container.
pub(super) fn carried_line_block<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let body = line_block(m, node)?;
    let markers = carrier_markers(m, node);
    if markers.is_none() && m.admonition_depth > 0 {
        let first = m.x.loss_count();
        m.x.loss(
            node,
            "markdown-container-flattened",
            "Flattened a container in Markdown",
        );
        m.x.reported_behind(first);
    }
    Ok(match markers {
        Some(markers) => format!("{}{body}{}", markers.head, markers.tail),
        None => body,
    })
}

pub(super) fn carrier_markers(m: &State<'_, '_>, node: &Value) -> Option<Markers> {
    if !m.roundtrip {
        return None;
    }
    let carries = match ty(node) {
        "div" => list_table_rows(node).is_none(),
        "admonition" | "directive" | "line_block" | "figure_group" => true,
        _ => false,
    };
    // The GFM importer pairs admonitions only; an inner unsupported pair would invalidate its outer pair.
    if !carries || (m.admonition_depth > 0 && ty(node) != "admonition") {
        return None;
    }
    markers(node, m.carrier_depth)
}

pub(super) fn link_definition<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> String {
    let key = sv(node, "key").unwrap_or("");
    if m.referenced.contains(key) || !super::super::profile::admits_block(m.x.profile, ty(node)) {
        return String::new();
    }
    let allowed =
        m.x.allowed_destination(&strip_bidi(&clean(sv(node, "href").unwrap_or(""))), node);
    let href = if allowed.is_empty() {
        "<>".to_string()
    } else {
        destination_text(&allowed)
    };
    let title =
        sv(node, "tooltip").map_or_else(String::new, |t| format!(" \"{}\"", escape_title(t)));
    let mut escaped = String::new();
    for c in key.chars() {
        if matches!(c, '[' | ']' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    format!("[{escaped}]: {href}{title}\n\n")
}

/// `text` on a line of its own in bold, or nothing where it is empty.
pub(super) fn strong_line(text: &str) -> String {
    let run = delimited(&text.replace('\n', " "), "**", "strong");
    let run = trim_line(&run);
    if run.is_empty() {
        String::new()
    } else {
        format!("{run}\n\n")
    }
}

pub(super) fn title_lines<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let mut out = String::new();
    if node.get("title").is_some() {
        m.unwrap_strong += 1;
        let text = single_line(m, |m| inlines(m, list(node, "title")));
        m.unwrap_strong -= 1;
        out.push_str(&strong_line(&text?));
    }
    if let Some(label) = sv(node, "groupLabel").filter(|l| !l.is_empty()) {
        out.push_str(&strong_line(&escape_text(label, false)));
    }
    Ok(out)
}

pub(super) fn caption_text<'v>(m: &mut State<'_, 'v>, caption: &'v Value) -> R {
    single_line(m, |m| {
        let mut parts = Vec::new();
        for child in children(caption) {
            if ty(child) == "paragraph" {
                parts.push(inlines(m, children(child))?);
            } else {
                parts.push(trim_line(&blocks(m, std::slice::from_ref(child))?).to_string());
            }
        }
        Ok(trim_line(&parts.join(" ")).to_string())
    })
}

/// Reports a caption that Markdown writes as ordinary text.
pub(super) fn caption_loss<'v>(m: &mut State<'_, 'v>, host: &'v Value) {
    m.x.loss(
        host,
        "markdown-caption-flattened",
        "Flattened a caption in Markdown",
    );
}

/// A host with its caption after it, as a paragraph of its own; Markdown has
/// no caption, so this is reported.
pub(super) fn captioned<'v>(
    m: &mut State<'_, 'v>,
    host: &'v Value,
    written: String,
    caption: Option<&'v Value>,
    separator: &str,
) -> R {
    let Some(caption) = caption else {
        return Ok(written);
    };
    caption_loss(m, host);
    // CARVE-P11-025: the flattened caption starts a line, so it is protected like a paragraph line.
    let text = protect_line(&caption_text(m, caption)?, true);
    let separator = if text.is_empty() { "" } else { separator };
    Ok(format!("{}{separator}{text}\n\n", trim_end_line(&written)))
}

/// A panel of a figure group: the host, then its caption emphasized,
/// subordinate to the group's bold one.
pub(super) fn panel<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let caption = match ty(node) {
        "paragraph" | "code_block" | "block_quote" => slot(node, "caption"),
        _ => None,
    };
    let Some(caption) = caption else {
        return block(m, node, None);
    };
    caption_loss(m, node);
    let text = delimited(&caption_text(m, caption)?, "*", "em");
    let text = trim_line(&text);
    let held = m.uncaptioned.replace(NodeId::of(node));
    let first = m.x.loss_count();
    let host = block(m, node, None);
    m.x.reported_past_caption(first, NodeId::of(node));
    m.uncaptioned = held;
    Ok(format!(
        "{}{}",
        host?,
        if text.is_empty() {
            String::new()
        } else {
            format!("{text}\n\n")
        }
    ))
}

// Tree text can carry line breaks, but a Markdown heading is one line; authored spaces and tabs stay.
pub(super) fn heading_text(raw: &str) -> String {
    let mut text = String::with_capacity(raw.len());
    let mut in_break = false;
    for c in raw.chars() {
        if matches!(c, '\r' | '\n') {
            if !in_break {
                text.push(' ');
            }
            in_break = true;
        } else {
            text.push(c);
            in_break = false;
        }
    }
    trim_line(&text).to_string()
}

pub(super) fn heading<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    static CLOSING: Re = LazyLock::new(|| Regex::new(r"(^|[ \t])(#+)$").ok());
    let raw = single_line(m, |m| inlines(m, children(node)))?;
    let text = heading_text(&raw);
    // A closing run of `#` would be read as the optional closing sequence.
    let text = match CLOSING.as_ref() {
        Some(r) => r.replace(&text, "$1\\$2").into_owned(),
        None => text,
    };
    let raw_level = int(node, "level").unwrap_or(1);
    // C2-H-209: Markdown spells levels 1 to 6; the first level a shift raised past 6 is reported.
    if raw_level > 6 && m.x.heading_shift != 0 && !m.x.shift_reported {
        m.x.shift_reported = true;
        let shift = m.x.heading_shift.to_string();
        let message = crate::diagnostic::Diagnostic::new(
            crate::heading_shift::ABOVE_6,
            &[("shift", shift.as_str())],
            None,
            None,
        )
        .message;
        let first = m.x.loss_count();
        m.x.loss(node, crate::heading_shift::ABOVE_6, message);
        m.x.reported_behind(first);
    }
    let level = usize::try_from(raw_level.clamp(1, 6)).unwrap_or(1);
    Ok(format!(
        "{}{}\n\n",
        "#".repeat(level),
        if text.is_empty() {
            String::new()
        } else {
            format!(" {text}")
        }
    ))
}

pub(super) fn fence(content: &str, marker: char) -> String {
    let mut longest = 0;
    for line in content.split('\n') {
        let indent = line.len() - line.trim_start_matches(' ').len();
        if indent > 3 {
            continue;
        }
        let run = line[indent..].chars().take_while(|&c| c == marker).count();
        longest = longest.max(run);
    }
    marker.to_string().repeat(3.max(longest + 1))
}

/// The info string of a fence: the language, the title in quotes where there
/// is a language, and the group label.
pub(super) fn fence_info<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> String {
    let syntax = clean(sv(node, "syntax").unwrap_or(""));
    let token = syntax
        .split([' ', '\t', '\n'])
        .next()
        .unwrap_or("")
        .to_string();
    // An attribute line's title wins over the one in the fence header, as in HTML.
    let title = key_value(node, "title").map(str::to_string).or_else(|| {
        node.get("title")
            .map(|_| plain_inline_text(m.x, list(node, "title")))
    });
    let mut info = token.clone();
    match title {
        Some(title) if !token.is_empty() => {
            let _ = write!(info, " \"{}\"", escape_title(&title));
        }
        Some(_) => m.x.loss(
            node,
            "fence-title-dropped",
            "Dropped a code fence title without a language in Markdown",
        ),
        None => {}
    }
    let label = sv(node, "groupLabel").unwrap_or("");
    if label.is_empty() {
        info
    } else {
        let label: String = clean(label)
            .chars()
            .filter(|c| !matches!(c, '[' | ']'))
            .collect();
        format!("{info} [{label}]")
    }
}
