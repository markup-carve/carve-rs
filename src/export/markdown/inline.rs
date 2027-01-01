//! Private Markdown export inline stage.

use super::*;

pub(super) fn single_line<'v>(m: &mut State<'_, 'v>, f: impl FnOnce(&mut State<'_, 'v>) -> R) -> R {
    m.single_line += 1;
    let out = f(m);
    m.single_line -= 1;
    out
}

pub(super) fn element<'v>(m: &mut State<'_, 'v>, tag: &str, node: &'v Value, base: &[&str]) -> R {
    Ok(format!(
        "<{tag}{}>{}</{tag}>",
        html_attributes(node.get("attrs"), base),
        inlines(m, children(node))?
    ))
}

/// An HTML mark separates its children's Markdown runs from enclosing runs.
pub(super) fn html_mark<'v>(m: &mut State<'_, 'v>, tag: &str, node: &'v Value) -> R {
    let boundary = std::mem::replace(&mut m.html_boundary, true);
    let out = element(m, tag, node, &[]);
    m.html_boundary = boundary;
    out
}

/// A delimiter run inside a run of the same delimiter would close the outer
/// one, so it takes the HTML element.
pub(super) fn delimited_node<'v>(
    m: &mut State<'_, 'v>,
    node: &'v Value,
    delimiter: &'static str,
    tag: &str,
    star_separated: bool,
) -> R {
    // Adjacent star runs can pair in a different order from the source marks (carve#7048).
    let clashes = if matches!(delimiter, "*" | "**") {
        (m.open.contains(&"*") && !(delimiter == "**" && (m.combined_strong || star_separated)))
            || (m.open.contains(&"**")
                && !(delimiter == "*" && (m.html_boundary || star_separated)))
    } else {
        m.open.contains(&delimiter)
    };
    if has_attributes(node) || clashes {
        return html_mark(m, tag, node);
    }
    m.open.push(delimiter);
    let previous_combined_strong = std::mem::replace(
        &mut m.combined_strong,
        delimiter == "*" && matches!(children(node), [only] if ty(only) == "strong"),
    );
    m.star_children = matches!(delimiter, "*" | "**");
    let inner = inlines(m, children(node));
    m.combined_strong = previous_combined_strong;
    m.open.pop();
    Ok(delimited(&inner?, delimiter, tag))
}

/// Every reader in `punctuation_readers`.
pub(super) const EVERY_READER: u8 = 7;

/// carve#7180: a bit per reader that counts `c` as punctuation. `CommonMark` 0.31 (1) counts Unicode P and S;
/// cmark-gfm 0.29 (2, GitHub) only ASCII punctuation and P; micromark (4, the GFM importer) tests one UTF-16 unit,
/// so an astral character is a letter there.
pub(super) fn punctuation_readers(c: char) -> u8 {
    static P_OR_S: Re = LazyLock::new(|| Regex::new(r"^[\p{P}\p{S}]$").ok());
    // The class table alone: compiling a second Unicode pattern costs more than a short document's export.
    static P: LazyLock<Vec<(char, char)>> = LazyLock::new(|| {
        let hir = regex_syntax::parse(r"\p{P}").ok();
        match hir.as_ref().map(regex_syntax::hir::Hir::kind) {
            Some(regex_syntax::hir::HirKind::Class(regex_syntax::hir::Class::Unicode(class))) => {
                class
                    .ranges()
                    .iter()
                    .map(|r| (r.start(), r.end()))
                    .collect()
            }
            _ => Vec::new(),
        }
    });
    // In ASCII, `\p{P}` and `\p{S}` together are exactly the ASCII punctuation.
    if c.is_ascii() {
        return if c.is_ascii_punctuation() {
            EVERY_READER
        } else {
            0
        };
    }
    let mut buffer = [0; 4];
    let text = c.encode_utf8(&mut buffer);
    if !hit(&P_OR_S, text) {
        return 0;
    }
    let at = P.partition_point(|&(start, _)| start <= c);
    let unicode_p = at
        .checked_sub(1)
        .and_then(|i| P.get(i))
        .is_some_and(|&(_, end)| c <= end);
    1 | if unicode_p { 2 } else { 0 } | if c.len_utf16() == 1 { 4 } else { 0 }
}

pub(super) fn is_edge(c: Option<char>) -> bool {
    c.is_none_or(char::is_whitespace)
}

/// `CommonMark` 6.2: whether a run between `before` and `after` (none at a line edge) can open or close for every
/// reader; each reader that counts the inside character as punctuation needs punctuation or an edge outside.
pub(super) fn flanks(before: Option<char>, after: Option<char>, opening: bool) -> bool {
    let (inside, outside) = if opening {
        (after, before)
    } else {
        (before, after)
    };
    let Some(inside) = inside.filter(|c| !c.is_whitespace()) else {
        return false;
    };
    let inside = punctuation_readers(inside);
    inside == 0
        || is_edge(outside)
        || outside.is_some_and(|c| inside & !punctuation_readers(c) == 0)
}

/// Whether some reader lets a run between `before` and `after` open (or close); `flanks` asks that every reader does.
pub(super) fn may_flank(before: Option<char>, after: Option<char>, opening: bool) -> bool {
    let (inside, outside) = if opening {
        (after, before)
    } else {
        (before, after)
    };
    let Some(inside) = inside.filter(|c| !c.is_whitespace()) else {
        return false;
    };
    is_edge(outside)
        || outside
            .is_some_and(|c| punctuation_readers(inside) & !punctuation_readers(c) != EVERY_READER)
}

/// A delimiter run written next to a letter on one side and punctuation
/// inside does not flank (`CommonMark` 6.2), so such an emphasis is written
/// with its HTML element instead.
pub(super) fn flanking_safe(
    node: &Value,
    written: String,
    before: Option<char>,
    next: impl FnOnce() -> Option<char>,
) -> String {
    let Some((lead, core, trail)) = mark_run(node, &written) else {
        return written;
    };
    let before = if lead.is_empty() {
        before
    } else {
        lead.chars().next_back()
    };
    let after = if trail.is_empty() {
        next()
    } else {
        trail.chars().next()
    };
    let nested_strong = ty(node) == "emphasis" && core.starts_with("**") && core.ends_with("**");
    let opening_inside = if nested_strong {
        core[2..].chars().next()
    } else {
        core.chars().next()
    };
    let closing_inside = if nested_strong {
        core[..core.len() - 2].chars().next_back()
    } else {
        core.chars().next_back()
    };
    if flanks(before, opening_inside, true) && flanks(closing_inside, after, false) {
        return written;
    }
    format!("{lead}{}{trail}", flanking_fallback(node, core))
}

/// carve#7182: the delimited run of a mark and the edge spaces `delimited` moved outside it.
pub(super) fn mark_run<'w>(node: &Value, written: &'w str) -> Option<(&'w str, &'w str, &'w str)> {
    let delimiter = mark_delimiter(node)?;
    let (lead, run, trail) = if written.starts_with(delimiter) && written.ends_with(delimiter) {
        ("", written, "")
    } else {
        let run = written.trim_matches(char::is_whitespace);
        let start = written.len() - written.trim_start_matches(char::is_whitespace).len();
        (&written[..start], run, &written[start + run.len()..])
    };
    if !run.starts_with(delimiter) || !run.ends_with(delimiter) || run.len() <= delimiter.len() * 2
    {
        return None;
    }
    Some((
        lead,
        &run[delimiter.len()..run.len() - delimiter.len()],
        trail,
    ))
}

pub(super) fn flanking_fallback(node: &Value, core: &str) -> String {
    match ty(node) {
        "delete" => format!("<del class=\"critic-delete\">{core}</del>"),
        "emphasis" => format!("<em>{core}</em>"),
        "strong" => format!("<strong>{core}</strong>"),
        _ => format!("<del>{core}</del>"),
    }
}

/// A code span whose fence is longer than any backtick run inside; a tab or
/// a line break needs the HTML element.
pub(super) fn code_span(value: &str) -> String {
    let content = clean(value);
    if content.is_empty() {
        return "<code></code>".into();
    }
    // Markdown reads the text between two HTML tags, so every ASCII
    // punctuation character is a reference there; an empty comment around a
    // line break keeps the line from opening a block, and after `@` from
    // forming an autolink.
    if content.contains(['\n', '\t']) {
        let mut out = String::from("<code>");
        for ch in content.chars() {
            match ch {
                '\n' => out.push_str("<!---->&#10;<!---->"),
                '\t' | ' '..='/' | ':'..='@' | '['..='`' | '{'..='~' => {
                    let _ = write!(out, "&#{};", u32::from(ch));
                    if ch == '@' {
                        out.push_str("<!---->");
                    }
                }
                _ => out.push(ch),
            }
        }
        out.push_str("</code>");
        return out;
    }
    let mut longest = 0;
    let mut run = 0;
    for ch in content.chars() {
        if ch == '`' {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    let fence = "`".repeat(longest + 1);
    let spaced =
        content.starts_with(' ') && content.ends_with(' ') && content.contains(|c| c != ' ');
    let pad = content.starts_with('`') || content.ends_with('`') || spaced;
    if pad {
        format!("{fence} {content} {fence}")
    } else {
        format!("{fence}{content}{fence}")
    }
}

/// `decodeURIComponent`, or the text as it is where it does not decode.
pub(super) fn safe_decode(fragment: &str) -> String {
    let mut out = Vec::with_capacity(fragment.len());
    let mut rest = fragment.as_bytes();
    while let Some((&b, tail)) = rest.split_first() {
        if b != b'%' {
            out.push(b);
            rest = tail;
            continue;
        }
        let byte = match tail {
            [h, l, ..] if h.is_ascii_hexdigit() && l.is_ascii_hexdigit() => {
                std::str::from_utf8(&[*h, *l])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
            }
            _ => None,
        };
        let Some(byte) = byte else {
            return fragment.to_string();
        };
        out.push(byte);
        rest = tail.get(2..).unwrap_or_default();
    }
    String::from_utf8(out).unwrap_or_else(|_| fragment.to_string())
}

pub(super) fn link_destination<'v>(m: &mut State<'_, 'v>, href: &str, node: &'v Value) -> String {
    let allowed = m.x.allowed_destination(&strip_bidi(&clean(href)), node);
    if let Some(fragment) = allowed.strip_prefix('#')
        && let Some(slug) = m.slugs.get(&safe_decode(fragment))
    {
        return format!("#{slug}");
    }
    destination_text(&allowed)
}

/// The Markdown title of a link or image: its own, its definition's, or its
/// `title` attribute, as 0.1 wrote it (carve#7144).
pub(super) fn tooltip<'a>(m: &'a State<'_, '_>, node: &'a Value) -> Option<&'a str> {
    let definition = m.x.definition_of(node);
    sv(node, "tooltip")
        .or_else(|| definition.and_then(|d| sv(d, "tooltip")))
        .or_else(|| title_attribute(node))
        .or_else(|| definition.and_then(title_attribute))
}

pub(super) fn title_attribute(node: &Value) -> Option<&str> {
    node.get("attrs")?
        .get("keyValues")?
        .as_array()?
        .iter()
        .find(|pair| pair.get(0).and_then(Value::as_str) == Some("title"))?
        .get(1)?
        .as_str()
}

/// The written text of a link. GFM reads `[^a]` as a note before it looks for a destination, so the caret is escaped.
/// The bidirectional controls in front of it are dropped from the output later.
fn link_text(written: String) -> String {
    let bidi = |c| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    match written.trim_start_matches(bidi).strip_prefix('^') {
        Some(label) if !label.is_empty() && !label.contains([' ', '\t', '\n']) => {
            format!("\\{written}")
        }
        _ => written,
    }
}

pub(super) fn link<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    if let Some(key) = sv(node, "key").filter(|_| is_unresolved(node)) {
        return Ok(format!(
            "[{}\\]{}",
            inlines(m, children(node))?,
            escape_text(&reference_label(node, key), false)
        ));
    }
    if let Some(text) = m.x.comment_link_text(node) {
        return Ok(escape_text(&text, m.x.link_depth > 0));
    }
    if m.x.link_depth > 0 {
        return inlines(m, children(node));
    }
    let destination = link_destination(m, sv(node, "href").unwrap_or(""), node);
    m.x.link_depth += 1;
    let text = inlines(m, children(node));
    m.x.link_depth -= 1;
    let text = link_text(text?);
    let target = target_text(&destination, tooltip(m, node));
    Ok(format!("[{text}]{target}"))
}

/// The parentheses of a link or image. A title behind an empty destination would read as the destination.
fn target_text(destination: &str, title: Option<&str>) -> String {
    match title {
        None => format!("({destination})"),
        Some(title) => {
            let destination = if destination.is_empty() {
                "<>"
            } else {
                destination
            };
            format!("({destination} \"{}\")", escape_title(title))
        }
    }
}

pub(super) fn image<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> String {
    let alt = escape_text(sv(node, "alt").unwrap_or(""), true);
    if let Some(key) = sv(node, "key").filter(|_| is_unresolved(node)) {
        return format!(
            "![{alt}\\]{}",
            escape_text(&reference_label(node, key), false)
        );
    }
    let src = strip_bidi(&clean(sv(node, "src").unwrap_or("")));
    let src = destination_text(&m.x.allowed_destination(&src, node));
    format!("![{alt}]{}", target_text(&src, tooltip(m, node)))
}

pub(super) fn autolink<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> String {
    static URI: Re =
        LazyLock::new(|| Regex::new(r"^[A-Za-z][A-Za-z0-9+.-]{1,31}:[^<>\s\\]+$").ok());
    static EMAIL: Re = LazyLock::new(|| {
        Regex::new(r"^[A-Za-z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+$").ok()
    });
    let href_raw = sv(node, "href").unwrap_or("");
    let label = clean(sv(node, "text").unwrap_or(href_raw));
    if m.x.link_depth > 0 {
        return escape_text(&label, false);
    }
    let href = m.x.allowed_destination(&strip_bidi(&clean(href_raw)), node);
    if let Some(title) = title_attribute(node) {
        return format!(
            "[{}]{}",
            link_text(escape_text(&label, false)),
            target_text(&destination_text(&href), Some(title))
        );
    }
    if href == label && hit(&URI, &label) {
        return format!("<{label}>");
    }
    if href == format!("mailto:{label}") && hit(&EMAIL, &label) {
        return format!("<{label}>");
    }
    format!(
        "[{}]({})",
        link_text(escape_text(&label, false)),
        destination_text(&href)
    )
}

pub(super) fn inline<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    INLINES
        .iter()
        .find(|(name, _)| *name == ty(node))
        .map_or_else(|| Ok(String::new()), |(_, handler)| handler(m, node))
}

type InlineFn = for<'v> fn(m: &mut State<'_, 'v>, node: &'v Value) -> R;

pub(super) const INLINES: &[(&str, InlineFn)] = &[
    ("text", inline_text),
    ("emphasis", inline_emphasis),
    ("strong", inline_strong),
    ("strike", inline_strike),
    ("underline", inline_underline),
    ("subscript", inline_subscript),
    ("superscript", inline_superscript),
    ("highlight", inline_highlight),
    ("insert", inline_insert),
    ("delete", inline_delete),
    ("small_caps", inline_small_caps),
    ("span", inline_span),
    ("code", inline_code),
    ("literal_inline", inline_literal_inline),
    ("math", inline_math),
    ("link", inline_link),
    ("image", inline_image),
    ("autolink", inline_autolink),
    ("xref", inline_xref),
    ("footnote_ref", inline_footnote_ref),
    ("inline_footnote", inline_inline_footnote),
    ("abbreviation", inline_abbreviation),
    ("ruby", inline_ruby),
    ("raw_inline", inline_raw_inline),
    ("symbol", inline_symbol),
    ("mention", inline_mention),
    ("tag", inline_tag),
    ("inline_extension", inline_inline_extension),
    ("critic_comment", inline_critic_comment),
    ("caption_number", inline_caption_number),
    ("citation_group", inline_citation_group),
    ("smart_punctuation", inline_smart_punctuation),
    ("non_breaking_space", inline_non_breaking_space),
    ("soft_break", inline_soft_break),
    ("hard_break", inline_hard_break),
];

pub(super) fn inline_text<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let value = sv(node, "value").unwrap_or("");
    Ok(escape_text_autolinks(
        value,
        m.x.link_depth > 0,
        &pairs_of(m, node, value),
        autolinks_of(m, node),
    ))
}

pub(super) fn inline_emphasis<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    delimited_node(m, node, "*", "em", false)
}

pub(super) fn inline_strong<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    delimited_node(m, node, "**", "strong", false)
}

pub(super) fn inline_strike<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    delimited_node(m, node, "~~", "del", false)
}

pub(super) fn inline_underline<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    element(m, "u", node, &[])
}

pub(super) fn inline_subscript<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    element(m, "sub", node, &[])
}

pub(super) fn inline_superscript<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    element(m, "sup", node, &[])
}

pub(super) fn inline_highlight<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    element(m, "mark", node, &[])
}

pub(super) fn inline_insert<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    element(m, "ins", node, &[])
}

pub(super) fn inline_delete<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    if has_attributes(node) || m.open.contains(&"~~") {
        return element(m, "del", node, &["critic-delete"]);
    }
    m.open.push("~~");
    let body = inlines(m, children(node));
    m.open.pop();
    let body = body?;
    if body.is_empty()
        || body.starts_with(char::is_whitespace)
        || body.ends_with(char::is_whitespace)
    {
        return Ok(format!("<del class=\"critic-delete\">{body}</del>"));
    }
    Ok(delimited(&body, "~~", "del"))
}

pub(super) fn inline_small_caps<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    element(m, "span", node, &["smallcaps"])
}

pub(super) fn inline_span<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let Some(abbr) = key_value(node, "abbr") else {
            return inlines(m, children(node));
        };
        m.abbr_depth += 1;
        let inner = inlines(m, children(node));
        m.abbr_depth -= 1;
        let inner = inner?;
        if abbr.is_empty() || !m.x.draw_derived(node, abbr) {
            return Ok(inner);
        }
        if let Some(key) = sole_abbreviation(children(node)) {
            m.used_expansions.insert((key, abbr.to_string()));
        }
        format!("<abbr title=\"{}\">{inner}</abbr>", escape_attribute(abbr))
    })
}

/// The key of the abbreviation that is all of `nodes`, also inside inlines that write their children in place.
fn sole_abbreviation(mut nodes: &[Value]) -> Option<&str> {
    while let [node] = nodes {
        match ty(node) {
            "abbreviation" => return sv(node, "key"),
            "emphasis" | "strong" | "strike" | "underline" | "subscript" | "superscript"
            | "highlight" | "insert" | "delete" | "small_caps" | "span" | "link" => {
                nodes = children(node);
            }
            _ => return None,
        }
    }
    None
}

pub(super) fn inline_code<'v>(_m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(code_span(sv(node, "value").unwrap_or("")))
}

pub(super) fn inline_literal_inline<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(escape_literal(m, node, sv(node, "value").unwrap_or("")))
}

/// Literal text outside link markup, with the autolink escapes of its node.
pub(super) fn escape_literal(m: &State<'_, '_>, node: &Value, text: &str) -> String {
    escape_text_autolinks(text, false, &pairs_of(m, node, text), autolinks_of(m, node))
}

pub(super) fn inline_math<'v>(_m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let value = escape_html(sv(node, "value").unwrap_or(""));
        let display = flag(node, "display");
        let number = match int(node, "number") {
            Some(n) if display => {
                format!(
                    " {} {n}",
                    escape_text(sv(node, "numberPrefix").unwrap_or(""), false)
                )
            }
            _ => String::new(),
        };
        if display {
            format!("$${value}$${number}")
        } else {
            format!("${value}${number}")
        }
    })
}

pub(super) fn inline_link<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    link(m, node)
}

pub(super) fn inline_image<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(image(m, node))
}

pub(super) fn inline_autolink<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(autolink(m, node))
}

pub(super) fn inline_xref<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let (text, resolved) = m.x.xref_text(node);
        if !resolved {
            let key = sv(node, "key").unwrap_or("");
            let key = if m.x.link_depth > 0 {
                key.replace(']', "\\]")
            } else {
                key.to_string()
            };
            return Ok(format!("</#{}>", escape_html(&key)));
        }
        let href = sv(node, "href").unwrap_or("");
        let slug = m.slugs.get(&safe_decode(href.get(1..).unwrap_or("")));
        match slug {
            Some(slug) if m.x.link_depth == 0 => {
                format!("[{}](#{slug})", link_text(escape_text(&text, false)))
            }
            _ => escape_text(&text, false),
        }
    })
}

pub(super) fn inline_footnote_ref<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let raw = sv(node, "key").unwrap_or("");
        let key = escape_html(raw);
        if !finds_note(m.x, node, &m.footnotes) {
            return Ok(format!("\\[^{}\\]", key.replace('\\', "\\\\")));
        }
        format!("[^{key}]")
    })
}

pub(super) fn inline_inline_footnote<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let id = NodeId::of(node);
    if let Some((key, _)) = m.inline_notes.get(&id) {
        return Ok(format!("[^{key}]"));
    }
    while m
        .reserved_footnote_keys
        .contains(&m.next_inline_note.to_string())
    {
        m.next_inline_note += 1;
    }
    let key = m.next_inline_note.to_string();
    m.next_inline_note += 1;
    m.reserved_footnote_keys.insert(key.clone());
    let depth = std::mem::take(&mut m.x.link_depth);
    let unwrap = std::mem::take(&mut m.unwrap_strong);
    let inner = inlines(m, children(node));
    m.unwrap_strong = unwrap;
    m.x.link_depth = depth;
    let definition = with_marker(&format!("[^{key}]: "), &paragraph_text(&inner?), 4);
    m.inline_note_order.push((key.clone(), definition.clone()));
    m.inline_notes.insert(id, (key.clone(), definition));
    Ok(format!("[^{key}]"))
}

pub(super) fn inline_abbreviation<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let key = sv(node, "key").unwrap_or("");
        let term = escape_html(key);
        match m.x.expansion(node) {
            Some(expansion) if m.abbr_depth == 0 && m.x.draw_derived(node, &expansion) => {
                let title = escape_attribute(&expansion);
                m.used_expansions.insert((key, expansion));
                format!("<abbr title=\"{title}\">{term}</abbr>")
            }
            _ => term,
        }
    })
}

pub(super) fn inline_ruby<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let mut out = format!("<ruby{}>", html_attributes(node.get("attrs"), &[]));
        for pair in list(node, "pairs") {
            out.push_str(&slot_inlines(m, list(pair, "base"))?);
            out.push_str("<rp>(</rp><rt>");
            out.push_str(&slot_inlines(m, list(pair, "annotation"))?);
            out.push_str("</rt><rp>)</rp>");
        }
        out.push_str("</ruby>");
        out
    })
}

pub(super) fn inline_raw_inline<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        if sv(node, "format") != Some("html") {
            m.x.raw_dropped(node, false);
            return Ok(String::new());
        }
        m.x.loss(node, "raw-html-escaped", "Escaped raw HTML in Markdown");
        escape_raw_html(sv(node, "value").unwrap_or(""))
    })
}

pub(super) fn inline_symbol<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(escape_literal(
        m,
        node,
        &format!(":{}:", sv(node, "name").unwrap_or("")),
    ))
}

pub(super) fn inline_mention<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let target = sv(node, "target").unwrap_or("");
    let label = sv(node, "label").map_or_else(|| format!("@{target}"), str::to_string);
    Ok(social(
        m,
        node,
        crate::options::SocialKind::Mention,
        target,
        &label,
    ))
}

pub(super) fn inline_tag<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    let name = sv(node, "name").unwrap_or("");
    Ok(social(
        m,
        node,
        crate::options::SocialKind::Tag,
        name,
        &format!("#{name}"),
    ))
}

/// C2-H-126: a mention or a tag is a link where `social` gives a URL for
/// it, as in the HTML render; inside a link or without links it stays text.
pub(super) fn social<'v>(
    m: &mut State<'_, 'v>,
    node: &'v Value,
    kind: crate::options::SocialKind,
    name: &str,
    label: &str,
) -> String {
    // C2-H-167: a profile without links keeps the text.
    let social = m.x.social.is_some() || m.x.social_resolvers.is_some();
    let url = if !social
        || m.x.link_depth > 0
        || !super::super::profile::admits_inline(m.x.profile, "link")
    {
        None
    } else {
        crate::social::social_url(
            m.x.social.as_ref(),
            m.x.social_resolvers.as_ref(),
            kind,
            name,
        )
    };
    match url {
        None => escape_literal(m, node, label),
        Some(url) => format!(
            "[{}]({})",
            link_text(escape_text(label, true)),
            link_destination(m, &url, node)
        ),
    }
}

pub(super) fn inline_inline_extension<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok({
        let dotted = sv(node, "name").is_some_and(|n| n.contains('.'));
        match node.get("fallback").and_then(Value::as_array) {
            Some(fallback) if dotted => slot_inlines(m, fallback)?,
            _ => inlines(m, children(node))?,
        }
    })
}

pub(super) fn inline_critic_comment<'v>(_m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(format!(
        "<span class=\"critic-comment\">{}</span>",
        escape_text(sv(node, "value").unwrap_or(""), false)
    ))
}

pub(super) fn inline_caption_number<'v>(_m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(int(node, "n").map_or_else(|| "#".into(), |n| n.to_string()))
}

pub(super) fn inline_citation_group<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(escape_literal(m, node, sv(node, "raw").unwrap_or("")))
}

pub(super) fn inline_smart_punctuation<'v>(m: &mut State<'_, 'v>, node: &'v Value) -> R {
    Ok(escape_text(m.x.smart_text(node), false))
}

pub(super) fn inline_non_breaking_space<'v>(_m: &mut State<'_, 'v>, _node: &'v Value) -> R {
    Ok("\u{a0}".into())
}

pub(super) fn inline_soft_break<'v>(m: &mut State<'_, 'v>, _node: &'v Value) -> R {
    Ok(if m.single_line > 0 { " " } else { "\n" }.into())
}

pub(super) fn inline_hard_break<'v>(m: &mut State<'_, 'v>, _node: &'v Value) -> R {
    Ok(if m.single_line > 0 { "<br>" } else { "\\\n" }.into())
}
