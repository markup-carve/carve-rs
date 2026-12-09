//! `BBCode` reader feeding the shared HTML import and 0.2 writer pipeline.

use super::{Built, ImportOptions, Imported, LossOptions, RunExtras, run};
use crate::api::{Entry, Error, ImportFormat, ImportInputReason};
use crate::import::Edges;
use containers::{is_digits, list, list_start, table};
use std::collections::HashMap;

mod containers;
mod quote;

const MAX_BYTES: usize = 262_144;
const MAX_NESTING: usize = 128;

#[derive(Debug)]
enum Item {
    Text(String),
    Tag(Tag),
}

#[derive(Debug)]
struct Tag {
    name: String,
    value: Option<String>,
    children: Vec<Item>,
    start: usize,
    open_len: usize,
}

struct Open {
    tag: Tag,
    spelling: String,
    /// The losses recorded before this tag opened; left unclosed, it discards the rest.
    diagnostics_before: usize,
}

#[derive(Default)]
struct Reader {
    root: Vec<Item>,
    stack: Vec<Open>,
    diagnostics: Vec<Entry>,
    /// Open unknown tags per name; they never enter the stack (carve-js `unknownTag`).
    unknown: HashMap<String, usize>,
}

impl Reader {
    fn push(&mut self, item: Item) {
        if let Some(top) = self.stack.last_mut() {
            top.tag.children.push(item);
        } else {
            self.root.push(item);
        }
    }

    fn text(&mut self, value: &str) {
        if value.is_empty() {
            return;
        }
        let children = if let Some(top) = self.stack.last_mut() {
            &mut top.tag.children
        } else {
            &mut self.root
        };
        let normalized = value
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\0', "\u{fffd}");
        if let Some(Item::Text(last)) = children.last_mut() {
            last.push_str(&normalized);
        } else {
            children.push(Item::Text(normalized));
        }
    }

    fn close(&mut self, name: &str, spelling: &str) {
        let Some(index) = self.stack.iter().rposition(|open| open.tag.name == name) else {
            self.text(spelling);
            return;
        };
        while self.stack.len() > index + 1 {
            if name == "list" && self.stack.last().is_some_and(|open| open.tag.name == "*") {
                if let Some(item) = self.stack.pop() {
                    self.complete(item.tag);
                }
            } else {
                self.unwind();
            }
        }
        if let Some(open) = self.stack.pop() {
            self.complete(open.tag);
        }
    }

    fn complete(&mut self, tag: Tag) {
        self.record_tag_metadata_losses(&tag);
        if is_block(&tag.name)
            && self.stack.last().is_some_and(|open| {
                !is_block(&open.tag.name) && !matches!(open.tag.name.as_str(), "*" | "td" | "th")
            })
        {
            self.report_tag_loss(
                &tag,
                "import-element-mapped",
                "BBCode block tag inside an inline tag is flattened; its text is kept",
            );
        }
        self.push(Item::Tag(tag));
    }

    fn record_tag_metadata_losses(&mut self, tag: &Tag) {
        if tag.name == "img" && tag.value.is_some() && image_alt(tag).is_none() {
            self.report_tag_loss(
                tag,
                "import-attribute-dropped",
                "Dropped BBCode image dimensions",
            );
        }
        if matches!(tag.name.as_str(), "color" | "size" | "font") {
            let mut entry = loss(
                "import-attribute-dropped",
                &tag.name,
                "BBCode styling is not represented",
            );
            entry.range = Some(crate::api::SourceRange::new(
                tag.start,
                tag.start + tag.open_len,
            ));
            self.diagnostics.push(entry);
        }
        if tag.name == "quote"
            && let Some(value) = tag.value.as_deref()
        {
            for field in quote::read_attribution(value).dropped {
                let mut entry = loss(
                    "import-attribute-dropped",
                    "quote",
                    &format!("Dropped unsupported quote field {field}"),
                );
                entry.range = Some(crate::api::SourceRange::new(
                    tag.start,
                    tag.start + tag.open_len,
                ));
                self.diagnostics.push(entry);
            }
        }
        if tag.value.is_some() && tag.name == "spoiler" {
            self.report_tag_loss(
                tag,
                "import-attribute-dropped",
                "BBCode metadata is not represented",
            );
        }
        if tag.name == "list"
            && let Some(value) = tag.value.as_deref()
            && is_digits(value)
            && list_start(value).is_none()
        {
            self.report_tag_loss(
                tag,
                "import-attribute-dropped",
                "Ordered-list start outside the supported range is not represented",
            );
        }
    }

    fn report_tag_loss(&mut self, tag: &Tag, code: &str, message: &str) {
        let mut entry = loss(code, &tag.name, message);
        entry.range = Some(crate::api::SourceRange::new(
            tag.start,
            tag.start + tag.open_len,
        ));
        self.diagnostics.push(entry);
    }

    fn unwind(&mut self) {
        let Some(open) = self.stack.pop() else { return };
        if open.tag.name != "*" {
            self.text(&open.spelling);
        }
        for child in open.tag.children {
            self.push(child);
        }
    }

    /// A row outside a table, or a cell outside a row, has no node to make.
    fn stray_structure(&self, name: &str) -> bool {
        let parent = self.stack.last().map(|open| open.tag.name.as_str());
        match name {
            "tr" => parent != Some("table"),
            "td" | "th" => parent != Some("tr"),
            _ => false,
        }
    }

    /// C2-T-077: an unclosed known opener stays literal with everything after it, nested
    /// tags included.
    fn unwind_unclosed(&mut self, input: &str) {
        let Some(open) = self.stack.first() else {
            return;
        };
        let (start, before) = (open.tag.start, open.diagnostics_before);
        self.stack.clear();
        self.diagnostics.truncate(before);
        self.text(input.get(start..).unwrap_or_default());
    }

    /// C2-T-077 `unknownTag`: the tag is dropped and its content stays where it is. A closer
    /// without an open tag of its name stays literal.
    fn unknown_tag(&mut self, marker: &Marker<'_>, start: usize) {
        let depth = self.unknown.entry(marker.name.clone()).or_default();
        if !marker.closing {
            *depth += 1;
            let mut entry = loss(
                "import-element-mapped",
                &marker.name,
                "Unknown BBCode tag; visible content is kept",
            );
            entry.range = Some(crate::api::SourceRange::new(
                start,
                start + marker.spelling.len(),
            ));
            self.diagnostics.push(entry);
        } else if *depth > 0 {
            *depth -= 1;
        } else {
            self.text(marker.spelling);
        }
    }

    fn marker(&mut self, marker: &Marker<'_>, start: usize) -> Result<(), Error> {
        if self
            .stack
            .last()
            .is_some_and(|open| is_protected(&open.tag.name))
            && !(marker.closing
                && self
                    .stack
                    .last()
                    .is_some_and(|open| open.tag.name == marker.name))
        {
            self.text(marker.spelling);
            return Ok(());
        }
        if !is_known(&marker.name) {
            self.unknown_tag(marker, start);
            return Ok(());
        }
        if marker.closing {
            self.close(&marker.name, marker.spelling);
            return Ok(());
        }
        if self.stray_structure(&marker.name) {
            self.text(marker.spelling);
            return Ok(());
        }
        if marker.name == "*" {
            if self.stack.last().is_some_and(|open| open.tag.name == "*")
                && let Some(open) = self.stack.pop()
            {
                self.complete(open.tag);
            }
            if self.stack.last().is_none_or(|open| open.tag.name != "list") {
                self.text(marker.spelling);
                return Ok(());
            }
        }
        let tag = Tag {
            name: marker.name.clone(),
            value: marker.value.map(str::to_owned),
            children: Vec::new(),
            start,
            open_len: marker.spelling.len(),
        };
        if marker.name == "hr" {
            self.complete(tag);
        } else {
            if self.stack.len() >= MAX_NESTING {
                return Err(Error::import_input(
                    ImportFormat::Bbcode,
                    ImportInputReason::TooDeep,
                    format!("BBCode nesting exceeds {MAX_NESTING}"),
                ));
            }
            self.stack.push(Open {
                tag,
                spelling: marker.spelling.into(),
                diagnostics_before: self.diagnostics.len(),
            });
        }
        Ok(())
    }

    fn read(mut self, input: &str) -> Result<(Vec<Item>, Vec<Entry>), Error> {
        let mut at = 0;
        while let Some(found) = input.get(at..).and_then(|tail| tail.find('[')) {
            let start = at + found;
            let Some(end) = input
                .get(start..)
                .and_then(|tail| tail.find(']'))
                .map(|n| start + n + 1)
            else {
                break;
            };
            self.text(&input[at..start]);
            let spelling = &input[start..end];
            if let Some(marker) = parse_marker(spelling) {
                self.marker(&marker, start)?;
            } else {
                self.text(spelling);
            }
            at = end;
        }
        self.text(&input[at..]);
        self.unwind_unclosed(input);
        Ok((self.root, self.diagnostics))
    }
}

struct Marker<'a> {
    spelling: &'a str,
    name: String,
    value: Option<&'a str>,
    closing: bool,
}

fn parse_marker(spelling: &str) -> Option<Marker<'_>> {
    let body = spelling.strip_prefix('[')?.strip_suffix(']')?;
    let (closing, body) = if let Some(rest) = body.strip_prefix('/') {
        (true, rest)
    } else {
        (false, body)
    };
    let (name, value) = body
        .split_once('=')
        .map_or((body, None), |(name, value)| (name, Some(value)));
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphabetic() || byte == b'*')
    {
        return None;
    }
    if closing && value.is_some() {
        return None;
    }
    let name = name.to_ascii_lowercase();
    // A quote reads its quotes itself (`quote::read_attribution`).
    let value = if name == "quote" {
        value
    } else {
        value.map(unquote)
    };
    Some(Marker {
        spelling,
        name,
        value,
        closing,
    })
}

/// `value` without one pair of matching quotes around it.
fn unquote(value: &str) -> &str {
    ['"', '\'']
        .into_iter()
        .find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(value)
}

fn is_protected(name: &str) -> bool {
    matches!(name, "code" | "c" | "icode" | "noparse")
}

fn is_known(name: &str) -> bool {
    matches!(
        name,
        "b" | "i"
            | "u"
            | "s"
            | "strike"
            | "sup"
            | "sub"
            | "url"
            | "email"
            | "img"
            | "code"
            | "c"
            | "icode"
            | "noparse"
            | "quote"
            | "list"
            | "*"
            | "table"
            | "tr"
            | "td"
            | "th"
            | "hr"
            | "spoiler"
            | "youtube"
            | "center"
            | "left"
            | "right"
            | "color"
            | "size"
            | "font"
    )
}

fn loss(code: &str, tag: &str, message: &str) -> Entry {
    let mut entry = Entry::new(code, "warning", "render-loss", message);
    entry.foreign_type = Some(format!("bbcode:{tag}"));
    entry
}

fn escape(text: &str, out: &mut String) {
    for character in text.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(character),
        }
    }
}

fn visible(items: &[Item]) -> String {
    let mut out = String::new();
    for item in items {
        match item {
            Item::Text(text) => out.push_str(text),
            Item::Tag(tag) => out.push_str(&visible(&tag.children)),
        }
    }
    out
}

fn inline(items: &[Item], out: &mut String) {
    for item in items {
        match item {
            Item::Text(text) => escape(text, out),
            Item::Tag(tag) => inline_tag(tag, out),
        }
    }
}

fn inline_tag(tag: &Tag, out: &mut String) {
    let element = match tag.name.as_str() {
        "b" => "strong",
        "i" => "em",
        "u" => "u",
        "s" => "s",
        "strike" => "del",
        "sup" => "sup",
        "sub" => "sub",
        _ => "",
    };
    if !element.is_empty() {
        out.push('<');
        out.push_str(element);
        out.push('>');
        inline(&tag.children, out);
        out.push_str("</");
        out.push_str(element);
        out.push('>');
        return;
    }
    match tag.name.as_str() {
        "c" | "icode" => {
            out.push_str("<code>");
            escape(&visible(&tag.children), out);
            out.push_str("</code>");
        }
        "noparse" => escape(&visible(&tag.children), out),
        "url" | "email" | "youtube" => link(tag, out),
        "img" => {
            out.push_str("<img src=\"");
            escape(visible(&tag.children).trim(), out);
            if let Some(alt) = image_alt(tag) {
                out.push_str("\" alt=\"");
                escape(alt, out);
            }
            out.push_str("\">");
        }
        _ => inline(&tag.children, out),
    }
}

/// `[img=X]` names the alt text, unless `X` is a size such as `100x50`.
fn image_alt(tag: &Tag) -> Option<&str> {
    if tag.name != "img" {
        return None;
    }
    let value = tag.value.as_deref()?;
    let size = value.split_once(['x', 'X']).is_some_and(|(width, height)| {
        !width.is_empty() && !height.is_empty() && is_digits(width) && is_digits(height)
    });
    (!size).then_some(value)
}

fn link(tag: &Tag, out: &mut String) {
    let body = visible(&tag.children);
    let destination = if tag.name == "youtube" {
        body.as_str()
    } else {
        tag.value.as_deref().unwrap_or(&body)
    }
    .trim();
    let href = match tag.name.as_str() {
        "email" => format!("mailto:{destination}"),
        "youtube" => format!(
            "https://www.youtube.com/watch?v={}",
            encode_query(destination)
        ),
        _ => destination.into(),
    };
    out.push_str("<a href=\"");
    escape(&href, out);
    out.push_str("\">");
    // A tag without a value links its own text, written plain (carve-js `inlineHtml`).
    match (tag.name.as_str(), &tag.value) {
        ("youtube", _) => escape(&href, out),
        (_, None) => escape(destination, out),
        _ => inline(&tag.children, out),
    }
    out.push_str("</a>");
}

fn encode_query(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        // The bytes `encodeURIComponent` keeps.
        if byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'~' | b'!' | b'*' | b'\'' | b'(' | b')'
            )
        {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.push(
                char::from_digit(u32::from(byte >> 4), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
            encoded.push(
                char::from_digit(u32::from(byte & 15), 16)
                    .unwrap_or('0')
                    .to_ascii_uppercase(),
            );
        }
    }
    encoded
}

fn block<'a>(items: impl IntoIterator<Item = &'a Item>, out: &mut String) {
    let mut run = Vec::new();
    for item in items {
        if let Item::Tag(tag) = item
            && is_block(&tag.name)
        {
            paragraph(&run, out);
            run.clear();
            block_tag(tag, out);
        } else {
            run.push(item);
        }
    }
    paragraph(&run, out);
}

fn paragraph(items: &[&Item], out: &mut String) {
    let mut body = String::new();
    for item in items {
        match item {
            Item::Text(text) => paragraphs_of(text, &mut body, out),
            Item::Tag(tag) if tag.name == "noparse" && !single_line(tag) => {
                paragraphs_of(&visible(&tag.children), &mut body, out);
            }
            Item::Tag(tag) => inline_tag(tag, &mut body),
        }
    }
    flush_paragraph(&mut body, out);
}

fn single_line(tag: &Tag) -> bool {
    matches!(tag.children.as_slice(), [Item::Text(text)] if !text.contains('\n'))
}

/// `text` added to `body`, where each blank line ends a paragraph.
fn paragraphs_of(text: &str, body: &mut String, out: &mut String) {
    let mut rest = text;
    while let Some((before, after)) = paragraph_break(rest) {
        escape(before, body);
        flush_paragraph(body, out);
        rest = after;
    }
    escape(rest, body);
}

/// The text before the first blank line and the text after it and the
/// whitespace that follows (carve-js `PARAGRAPH_BREAK`).
fn paragraph_break(text: &str) -> Option<(&str, &str)> {
    let at = blank_line(text)?;
    let before = text.get(..at)?;
    let after = text
        .get(at + 1..)?
        .trim_start_matches(|c: char| c != '\n' && c.is_whitespace());
    let after = after.strip_prefix('\n')?;
    Some((before, after.trim_start()))
}

/// Where a line feed starts a blank line: a line feed, spaces or tabs, a line feed.
pub(super) fn blank_line(text: &str) -> Option<usize> {
    text.match_indices('\n').map(|(at, _)| at).find(|&at| {
        text.get(at + 1..)
            .map(|tail| tail.trim_start_matches([' ', '\t']))
            .is_some_and(|tail| tail.starts_with('\n'))
    })
}

fn flush_paragraph(body: &mut String, out: &mut String) {
    let text = body.trim();
    if !text.is_empty() {
        out.push_str("<p>");
        out.push_str(text);
        out.push_str("</p>\n");
    }
    body.clear();
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "code" | "quote" | "list" | "table" | "hr" | "spoiler" | "center" | "left" | "right"
    )
}

/// A leading `=` would make the fence a raw block (`[code= =html]`), so it is cut, as in 0.1.
fn code_language(tag: &Tag) -> Option<String> {
    let value = tag.value.as_deref()?.trim().to_lowercase();
    let language = value.trim_start_matches('=').trim_start();
    (!language.is_empty()).then(|| language.to_owned())
}

fn block_tag(tag: &Tag, out: &mut String) {
    match tag.name.as_str() {
        "hr" => out.push_str("<hr>"),
        "code" => {
            out.push_str("<pre><code");
            if let Some(language) = code_language(tag) {
                out.push_str(" class=\"language-");
                escape(&language, out);
                out.push('"');
            }
            out.push('>');
            let code = visible(&tag.children);
            escape(code.strip_prefix('\n').unwrap_or(&code), out);
            out.push_str("</code></pre>");
        }
        "quote" => quote(tag, out),
        "list" => list(tag, out),
        "table" => table(tag, out),
        "spoiler" => {
            out.push_str("<div class=\"spoiler\">");
            block(&tag.children, out);
            out.push_str("</div>");
        }
        "center" | "left" | "right" => {
            out.push_str("<div align=\"");
            out.push_str(&tag.name);
            out.push_str("\">");
            block(&tag.children, out);
            out.push_str("</div>");
        }
        _ => block(&tag.children, out),
    }
}

fn quote(tag: &Tag, out: &mut String) {
    let attribution = tag.value.as_deref().map(quote::read_attribution);
    let caption = attribution
        .as_ref()
        .map_or("", |read| read.caption.as_str());
    if !caption.is_empty() {
        out.push_str("<figure>");
    }
    out.push_str("<blockquote>");
    block(&tag.children, out);
    out.push_str("</blockquote>");
    if !caption.is_empty() {
        out.push_str("<figcaption>");
        escape(caption, out);
        out.push_str("</figcaption></figure>");
    }
}

/// The options a `BBCode` import refuses before it reads the input (C2-H-204, C2-T-076).
fn check_options(opts: &ImportOptions, limits: &LossOptions) -> Result<(), Error> {
    super::super::options::check_loss_codes(&limits.allow_losses)?;
    if opts.raw_html {
        return Err(Error::option("rawHtml", "HTML only"));
    }
    if opts.adapter != super::ImportAdapter::Generic {
        return Err(Error::option("adapter", "HTML only"));
    }
    if opts.list_table {
        return Err(Error::option("listTable", "HTML only"));
    }
    if opts.math {
        return Err(Error::option("math", "Markdown or GFM only"));
    }
    if !opts.labels.is_empty() {
        return Err(Error::option("labels", "HTML only"));
    }
    Ok(())
}

pub(super) fn import(
    host: &super::super::Carve,
    input: &str,
    opts: &ImportOptions,
    limits: &LossOptions,
) -> Result<Imported, Error> {
    if input.len() > MAX_BYTES {
        return Err(Error::import_input(
            ImportFormat::Bbcode,
            ImportInputReason::InputTooLong,
            format!("BBCode exceeds {MAX_BYTES} bytes"),
        ));
    }
    check_options(opts, limits)?;
    let normalized = input
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\0', "\u{fffd}");
    opts.check_budget_format(super::super::ImportFormat::Bbcode)?;
    let (items, diagnostics) = Reader::default().read(input)?;
    let mut html = String::new();
    block(&items, &mut html);
    let mut imported = run(
        &html,
        false,
        super::ImportAdapter::Generic,
        false,
        super::ImportBudget::default(),
        Edges::Html,
        RunExtras {
            from: ImportFormat::Bbcode,
            source: &normalized,
            labels: None,
            carrier: None,
        },
    )?;
    let has_style = strip_html_provenance(&mut imported.tree);
    if let Some(extensions) = imported
        .tree
        .get_mut("extensions")
        .and_then(crate::import::value::Value::as_array_mut)
    {
        extensions.retain(|declaration| {
            has_style
                && declaration
                    .get("name")
                    .and_then(crate::import::value::Value::as_str)
                    == Some("carve.style")
        });
        if extensions.is_empty()
            && let Some(document) = imported.tree.as_object_mut()
        {
            document.remove("extensions");
        }
    }
    let mut all = diagnostics;
    // The HTML is written here: its whitespace is not the caller's (carve-js `withoutHtmlRanges`).
    for mut entry in imported.diagnostics {
        if entry.code == "import-whitespace-normalized"
            && !entry
                .message
                .starts_with(crate::import::attrs::VALUE_LINE_BREAK)
        {
            continue;
        }
        entry.range = None;
        all.push(entry);
    }
    host.finish_import(
        Built {
            from: ImportFormat::Bbcode,
            diagnostics: all,
            facts: None,
            tree: imported.tree,
        },
        opts,
        limits,
        Vec::new(),
        false,
    )
}

fn strip_html_provenance(value: &mut crate::import::value::Value) -> bool {
    use crate::import::value::Value;
    match value {
        Value::Array(items) => {
            let mut styled = false;
            for item in items {
                styled |= strip_html_provenance(item);
            }
            styled
        }
        Value::Object(object) => {
            let mut styled = false;
            // BBCode has no loose list: 0.1 wrote every list tight (carve-js `finishBbcode`).
            if object.get("type").and_then(Value::as_str) == Some("list") {
                object.insert("spacing".into(), "tight".into());
            }
            if let Some(data) = object.get_mut("data").and_then(Value::as_object_mut) {
                data.remove("carve.source");
                styled = data.contains_key("carve.style");
                if data.len() == 0 {
                    object.remove("data");
                }
            }
            for child in object.values_mut() {
                styled |= strip_html_provenance(child);
            }
            styled
        }
        _ => false,
    }
}
