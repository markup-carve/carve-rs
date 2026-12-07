//! `BBCode` reader feeding the shared HTML import and 0.2 writer pipeline.

use super::{Built, ImportOptions, Imported, LossOptions, RunExtras, run};
use crate::api::{Entry, Error};
use crate::import::Edges;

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
}

#[derive(Default)]
struct Reader {
    root: Vec<Item>,
    stack: Vec<Open>,
    diagnostics: Vec<Entry>,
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
        self.record_container_content_loss(&tag);
        if is_block(&tag.name)
            && self.stack.last().is_some_and(|open| {
                !is_block(&open.tag.name) && !matches!(open.tag.name.as_str(), "*" | "td" | "th")
            })
        {
            self.report_tag_loss(
                &tag,
                "import-element-dropped",
                "Block structure inside inline BBCode is not represented",
            );
        }
        self.push(Item::Tag(tag));
    }

    fn record_tag_metadata_losses(&mut self, tag: &Tag) {
        if !is_known(&tag.name) {
            self.report_tag_loss(
                tag,
                "import-element-mapped",
                "Unknown BBCode tag; visible content is kept",
            );
        }
        if tag.value.is_some() && ignores_value(&tag.name) {
            self.report_tag_loss(
                tag,
                "import-attribute-dropped",
                "BBCode tag value is not represented",
            );
        }
        if matches!(tag.name.as_str(), "color" | "size" | "font") {
            let mut entry = loss(
                "import-attribute-dropped",
                &tag.name,
                "BBCode styling is not represented",
            );
            entry.range = Some(crate::api::Range::new(tag.start, tag.start + tag.open_len));
            self.diagnostics.push(entry);
        }
        if tag.name == "quote"
            && tag
                .value
                .as_deref()
                .is_some_and(|value| value.contains(" post="))
        {
            let mut entry = loss(
                "import-attribute-dropped",
                "quote",
                "Unsupported BBCode quote field",
            );
            entry.range = Some(crate::api::Range::new(tag.start, tag.start + tag.open_len));
            self.diagnostics.push(entry);
        }
        if tag.value.is_some() && matches!(tag.name.as_str(), "spoiler" | "youtube") {
            self.report_tag_loss(
                tag,
                "import-attribute-dropped",
                "BBCode metadata is not represented",
            );
        }
        if tag.name == "list"
            && tag
                .value
                .as_deref()
                .is_some_and(|value| value.parse::<u32>().is_err())
        {
            self.report_tag_loss(
                tag,
                "import-attribute-dropped",
                "Invalid ordered-list start is not represented",
            );
        }
    }

    fn record_container_content_loss(&mut self, tag: &Tag) {
        let expected_child = match tag.name.as_str() {
            "list" => Some("*"),
            "table" => Some("tr"),
            "tr" => Some("td|th"),
            _ => None,
        };
        if let Some(expected_child) = expected_child
            && tag.children.iter().any(|item| match item {
                Item::Text(text) => !text.trim().is_empty(),
                Item::Tag(child) => !expected_child.split('|').any(|name| name == child.name),
            })
        {
            self.report_tag_loss(
                tag,
                "import-element-dropped",
                "Content outside BBCode container children is dropped",
            );
        }
    }

    fn report_tag_loss(&mut self, tag: &Tag, code: &str, message: &str) {
        let mut entry = loss(code, &tag.name, message);
        entry.range = Some(crate::api::Range::new(tag.start, tag.start + tag.open_len));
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
        if marker.closing {
            self.close(&marker.name, marker.spelling);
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
                return Err(Error::ImportInput {
                    message: format!("BBCode nesting exceeds {MAX_NESTING}"),
                });
            }
            self.stack.push(Open {
                tag,
                spelling: marker.spelling.into(),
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
        while !self.stack.is_empty() {
            self.unwind();
        }
        let leading = input.len() - input.trim_start_matches(char::is_whitespace).len();
        let trailing = input.trim_end_matches(char::is_whitespace).len();
        let has_content = !input.trim().is_empty();
        if leading > 0 && has_content {
            let mut entry = Entry::new(
                "import-whitespace-normalized",
                "hint",
                "render-loss",
                "Whitespace at the edge of a block removed",
            );
            entry.range = Some(crate::api::Range::new(0, leading));
            self.diagnostics.push(entry);
        }
        if trailing < input.len() && trailing >= leading && has_content {
            let mut entry = Entry::new(
                "import-whitespace-normalized",
                "hint",
                "render-loss",
                "Whitespace at the edge of a block removed",
            );
            entry.range = Some(crate::api::Range::new(trailing, input.len()));
            self.diagnostics.push(entry);
        }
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
    let (name, value) = body.split_once('=').map_or((body, None), |(name, value)| {
        (name, Some(value.trim_matches('"').trim_matches('\'')))
    });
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
    Some(Marker {
        spelling,
        name: name.to_ascii_lowercase(),
        value,
        closing,
    })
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

fn ignores_value(name: &str) -> bool {
    is_known(name)
        && !matches!(
            name,
            "code"
                | "list"
                | "quote"
                | "url"
                | "email"
                | "color"
                | "size"
                | "font"
                | "spoiler"
                | "youtube"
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
            out.push_str("\">");
        }
        _ => inline(&tag.children, out),
    }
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
    if tag.name == "youtube" {
        escape(&href, out);
    } else {
        inline(&tag.children, out);
    }
    out.push_str("</a>");
}

fn encode_query(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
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

fn block(items: &[Item], out: &mut String) {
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
    if items.is_empty() {
        return;
    }
    let mut body = String::new();
    for item in items {
        match item {
            Item::Text(text) => escape(text, &mut body),
            Item::Tag(tag) => inline_tag(tag, &mut body),
        }
    }
    let body = body.trim();
    if !body.is_empty() {
        out.push_str("<p>");
        out.push_str(body);
        out.push_str("</p>\n");
    }
}

fn is_block(name: &str) -> bool {
    matches!(
        name,
        "code" | "quote" | "list" | "table" | "hr" | "spoiler" | "center" | "left" | "right"
    )
}

fn block_tag(tag: &Tag, out: &mut String) {
    match tag.name.as_str() {
        "hr" => out.push_str("<hr>"),
        "code" => {
            out.push_str("<pre><code");
            if let Some(value) = &tag.value {
                out.push_str(" class=\"language-");
                escape(value, out);
                out.push('"');
            }
            out.push('>');
            escape(&visible(&tag.children), out);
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
    let caption = tag
        .value
        .as_deref()
        .unwrap_or("")
        .split(" post=")
        .next()
        .unwrap_or("")
        .trim();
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

fn list(tag: &Tag, out: &mut String) {
    let start = tag
        .value
        .as_deref()
        .and_then(|value| value.parse::<u32>().ok());
    let ordered = start.is_some();
    if let Some(start) = start {
        out.push_str("<ol start=\"");
        out.push_str(&start.to_string());
        out.push_str("\">");
    } else {
        out.push_str(if ordered { "<ol>" } else { "<ul>" });
    }
    for item in &tag.children {
        if let Item::Tag(child) = item
            && child.name == "*"
        {
            out.push_str("<li>");
            if child
                .children
                .iter()
                .any(|item| matches!(item, Item::Tag(tag) if is_block(&tag.name)))
            {
                block(&child.children, out);
            } else {
                inline(&child.children, out);
            }
            out.push_str("</li>");
        }
    }
    out.push_str(if ordered { "</ol>" } else { "</ul>" });
}

fn table(tag: &Tag, out: &mut String) {
    out.push_str("<table>");
    for row in &tag.children {
        if let Item::Tag(row) = row
            && row.name == "tr"
        {
            out.push_str("<tr>");
            for cell in &row.children {
                if let Item::Tag(cell) = cell
                    && matches!(cell.name.as_str(), "th" | "td")
                {
                    out.push('<');
                    out.push_str(&cell.name);
                    out.push('>');
                    if cell
                        .children
                        .iter()
                        .any(|item| matches!(item, Item::Tag(tag) if is_block(&tag.name)))
                    {
                        block(&cell.children, out);
                    } else {
                        inline(&cell.children, out);
                    }
                    out.push_str("</");
                    out.push_str(&cell.name);
                    out.push('>');
                }
            }
            out.push_str("</tr>");
        }
    }
    out.push_str("</table>");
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
        return Err(Error::ImportInput {
            message: format!("BBCode exceeds {MAX_BYTES} bytes"),
        });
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
    for mut entry in imported.diagnostics {
        entry.range = None;
        all.push(entry);
    }
    host.finish_import(
        Built {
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
