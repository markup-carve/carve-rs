//! Private Markdown export escape stage.

use super::*;

/// Drops what the target cannot carry: CR, DEL and the C1 range. The other C0 controls are content.
pub(super) fn clean(text: &str) -> String {
    text.chars()
        .filter(|&c| c != '\r' && !('\u{7f}'..='\u{9f}').contains(&c))
        .collect()
}

pub(super) fn escape_html(text: &str) -> String {
    clean(text)
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn escape_raw_html(text: &str) -> String {
    escape_text(&escape_html(text), false).replace("\\&", "&")
}

pub(super) fn escape_attribute(text: &str) -> String {
    escape_html(text).replace('"', "&quot;")
}

/// Literal underscores need an escape only where a later underscore can close a GFM emphasis run.
pub(super) fn underscore_roles(value: &[char], at: usize) -> u8 {
    let before = at.checked_sub(1).and_then(|b| value.get(b)).copied();
    let after = value.get(at + 1).copied();
    let (before_edge, after_edge) = (is_edge(before), is_edge(after));
    let before_punctuation = before.map_or(0, punctuation_readers);
    let after_punctuation = after.map_or(0, punctuation_readers);
    let mut roles = 0;
    // An underscore one reader pairs needs its escape (carve#7180); the roles of every reader are joined.
    for reader in [1, 2, 4] {
        let punctuation_before = before_punctuation & reader != 0;
        let punctuation_after = after_punctuation & reader != 0;
        let left = !after_edge && (!punctuation_after || before_edge || punctuation_before);
        let right = !before_edge && (!punctuation_before || after_edge || punctuation_after);
        roles |= u8::from(left && (!right || punctuation_before))
            | u8::from(right && (!left || punctuation_after)) << 1;
    }
    roles
}

pub(super) fn paired_underscores(value: &[char]) -> HashSet<usize> {
    let mut open = Vec::new();
    let mut close = Vec::new();
    for (at, _) in value.iter().enumerate().filter(|(_, c)| **c == '_') {
        let roles = underscore_roles(value, at);
        if roles & 1 != 0 {
            open.push(at);
        }
        if roles & 2 != 0 {
            close.push(at);
        }
    }
    let first_open = open.first().copied();
    let last_close = close.last().copied();
    open.into_iter()
        .filter(|&at| last_close.is_some_and(|c| at < c))
        .chain(
            close
                .into_iter()
                .filter(|&at| first_open.is_some_and(|o| at > o)),
        )
        .collect()
}

/// The pairing of one value on its own, for text outside a list view.
pub(super) fn own_pairs(text: &str) -> HashSet<usize> {
    if !text.contains('_') {
        return HashSet::new();
    }
    paired_underscores(&clean(text).chars().collect::<Vec<_>>())
}

pub(super) fn cleaned_len(text: &str) -> usize {
    text.chars()
        .filter(|&c| c != '\r' && !('\u{7f}'..='\u{9f}').contains(&c))
        .count()
}

/// Whether any node of the view holds a literal underscore, so a list without one skips the view.
pub(super) fn has_literal_underscore(nodes: &[Value], literal: Literal<'_>) -> bool {
    nodes.iter().any(|node| {
        let has = |key: &str| sv(node, key).is_some_and(|v| v.contains('_'));
        match ty(node) {
            "text" | "literal_inline" => has("value"),
            "mention" => sv(node, "label").map_or_else(|| has("target"), |l| l.contains('_')),
            "tag" | "symbol" => has("name"),
            "citation_group" => has("raw"),
            "link" | "autolink" if literal(node).is_some_and(|text| text.contains('_')) => true,
            _ => node
                .get("children")
                .and_then(Value::as_array)
                .is_some_and(|kids| has_literal_underscore(kids, literal)),
        }
    })
}

/// A view of literal text across flattened nodes, with each underscore mapped back to its node.
pub(super) fn inline_underscore_pairs<'v>(
    list: &[&'v Value],
    literal: Literal<'_>,
) -> Option<Pairs<'v>> {
    fn visit<'n>(
        nodes: impl Iterator<Item = &'n Value>,
        view: &mut Vec<char>,
        marks: &mut Vec<(NodeId<'n>, usize, usize)>,
        literal: Literal<'_>,
    ) {
        for node in nodes {
            if let Some(value) = literal(node) {
                for (local, c) in value.chars().enumerate() {
                    if c == '_' {
                        marks.push((NodeId::of(node), local, view.len() + local));
                    }
                }
                view.extend(value.chars());
                continue;
            }
            match ty(node) {
                "soft_break" | "hard_break" => view.push('\n'),
                "raw_inline" => {
                    if sv(node, "format") == Some("html") {
                        view.extend(
                            escape_raw_html(sv(node, "value").unwrap_or(""))
                                .replace("\\_", "~")
                                .chars(),
                        );
                    }
                }
                "comment" => {}
                _ => match node.get("children").and_then(Value::as_array) {
                    Some(kids) => {
                        let flattened = flattened_inlines(node).is_some();
                        if !flattened {
                            view.push('~');
                        }
                        visit(kids.iter(), view, marks, literal);
                        if !flattened {
                            view.push('~');
                        }
                    }
                    // A generated inline may end in punctuation. Treat its unknown edge as punctuation so literal marks cannot pair.
                    None => view.push('~'),
                },
            }
        }
    }
    if !list
        .iter()
        .any(|node| has_literal_underscore(std::slice::from_ref(*node), literal))
    {
        return None;
    }
    let mut view = Vec::new();
    let mut marks = Vec::new();
    visit(list.iter().copied(), &mut view, &mut marks, literal);
    if marks.is_empty() || view.iter().filter(|c| **c == '_').nth(1).is_none() {
        return None;
    }
    let paired = paired_underscores(&view);
    if paired.is_empty() {
        return None;
    }
    let mut by_node = Pairs::new();
    for (node, local, global) in marks {
        if paired.contains(&global) {
            by_node.entry(node).or_default().insert(local);
        }
    }
    Some(by_node)
}

pub(super) fn merged_underscore_pairs<'v>(
    parent: Option<&Pairs<'v>>,
    local: Pairs<'v>,
) -> Pairs<'v> {
    let Some(parent) = parent else {
        return local;
    };
    let mut merged = parent.clone();
    for (node, positions) in local {
        merged.entry(node).or_default().extend(positions);
    }
    merged
}

/// The paired underscores of a node: from the list view around it, else of its own text.
pub(super) fn pairs_of(m: &State<'_, '_>, node: &Value, text: &str) -> HashSet<usize> {
    m.underscore_pairs
        .as_ref()
        .and_then(|pairs| pairs.get(&NodeId::of(node)))
        .cloned()
        .unwrap_or_else(|| own_pairs(text))
}

/// A compiled pattern; the patterns are fixed, so `None` never occurs.
pub(super) type Re = LazyLock<Option<Regex>>;

pub(super) fn hit(re: &Re, text: &str) -> bool {
    re.as_ref().is_some_and(|r| r.is_match(text))
}

static REFERENCE_OPENER: Re = LazyLock::new(|| {
    Regex::new(r"^&(?:#[0-9]{1,7};|#[xX][0-9a-fA-F]{1,6};|[A-Za-z][A-Za-z0-9]*;)").ok()
});

/// Backslash-escapes the characters that would read as Markdown inside a
/// line. An underscore between two letters or digits cannot open or close
/// emphasis, so it stays as written; a `<` is escaped only where it could
/// open HTML. An escaped `]` already keeps a bracket from forming a link, so
/// `[` is escaped only inside a link label, where an unbalanced one would
/// take the label's closing bracket.
pub(super) fn escape_text(text: &str, label: bool) -> String {
    escape_text_autolinks(text, label, &own_pairs(text), None)
}

/// Both GFM readers link an address whatever escape its `@` takes, so an
/// empty comment splits it (0.1 section 8i E1).
pub(super) fn autolink_escape(ch: char, out: &mut String) {
    out.push_str(if ch == '@' { "<!---->" } else { "\\" });
}

pub(super) fn escape_text_autolinks(
    text: &str,
    label: bool,
    paired: &HashSet<usize>,
    autolinks: Option<&HashSet<usize>>,
) -> String {
    let value = clean(text);
    let chars: Vec<(usize, char)> = value.char_indices().collect();
    let mut out = String::with_capacity(value.len());
    for (at, &(byte, ch)) in chars.iter().enumerate() {
        if autolinks.is_some_and(|set| set.contains(&at)) {
            autolink_escape(ch, &mut out);
            out.push(ch);
            continue;
        }
        let after = chars.get(at + 1).map(|c| c.1);
        match ch {
            '_' if paired.contains(&at) => out.push('\\'),
            '\\' | '`' | '*' | '~' | ']' => out.push('\\'),
            '[' if label => out.push('\\'),
            '<' if after
                .is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?')) =>
            {
                out.push('\\');
            }
            '&' => {
                // The reference engine looks at the next 40 UTF-16 units.
                let window: String = value[byte..].chars().take(40).collect();
                if hit(&REFERENCE_OPENER, &window) {
                    out.push('\\');
                }
            }
            _ => {}
        }
        out.push(ch);
    }
    out
}

/// A title keeps a literal entity-looking run, which a reader would decode (carve#7248).
pub(super) fn escape_title(title: &str) -> String {
    let value = clean(title);
    let mut out = String::new();
    for (byte, c) in value.char_indices() {
        match c {
            '\\' | '"' => out.push('\\'),
            '&' if hit(&AMP_REFERENCE, &value[byte..]) => {
                out.push_str("&amp;");
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

static AMP_REFERENCE: Re = LazyLock::new(|| {
    Regex::new(r"^&(?:#[0-9]{1,8};|#[xX][0-9a-fA-F]{1,8};|[a-zA-Z][a-zA-Z0-9]{0,31};)").ok()
});

/// A link or image destination: spaces, angle brackets and pipes
/// percent-encoded, parentheses escaped, and every ampersand that opens a
/// character reference escaped, since a reader decodes those before it reads
/// the scheme.
pub(super) fn destination_text(url: &str) -> String {
    let value = clean(url);
    let pipes = value.contains('|');
    let mut out = String::with_capacity(value.len());
    for (byte, ch) in value.char_indices() {
        match ch {
            '\\' if pipes => out.push_str("%5C"),
            // A backslash before punctuation, or before the parenthesis that closes the destination, is escaped itself.
            '\\' if value[byte + 1..]
                .chars()
                .next()
                .is_none_or(|c| c.is_ascii_punctuation()) =>
            {
                out.push_str("\\\\");
            }
            '\\' => out.push('\\'),
            '|' => out.push_str("%7C"),
            ' ' => out.push_str("%20"),
            '\n' => out.push_str("%0A"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '(' | ')' => {
                out.push('\\');
                out.push(ch);
            }
            '&' if hit(&AMP_REFERENCE, &value[byte..]) => out.push_str("&amp;"),
            _ => out.push(ch),
        }
    }
    out
}

pub(super) fn attr_list<'v>(attrs: Option<&'v Value>, key: &str) -> Vec<&'v str> {
    attrs
        .and_then(|a| a.get(key))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// The HTML attributes of `attrs`, for an element this target writes as inline HTML.
pub(super) fn html_attributes(attrs: Option<&Value>, base: &[&str]) -> String {
    static NAME: Re = LazyLock::new(|| Regex::new(r"^[A-Za-z_:][A-Za-z0-9_.:-]*$").ok());
    let mut out = String::new();
    if let Some(id) = attrs.and_then(|a| sv(a, "id")) {
        let _ = write!(out, " id=\"{}\"", escape_attribute(id));
    }
    let mut classes: Vec<&str> = base.to_vec();
    classes.extend(
        attr_list(attrs, "classes")
            .into_iter()
            .filter(|c| !base.contains(c)),
    );
    if !classes.is_empty() {
        let _ = write!(out, " class=\"{}\"", escape_attribute(&classes.join(" ")));
    }
    for pair in attrs
        .and_then(|a| a.get("keyValues"))
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
    {
        let key = pair.get(0).and_then(Value::as_str).unwrap_or("");
        let value = pair.get(1).and_then(Value::as_str).unwrap_or("");
        let on = key.len() >= 2 && key[..2].eq_ignore_ascii_case("on");
        if hit(&NAME, key) && !on {
            let _ = write!(out, " {key}=\"{}\"", escape_attribute(value));
        }
    }
    out
}

pub(super) fn has_attributes(node: &Value) -> bool {
    node.get("attrs").is_some_and(|a| {
        a.get("id").is_some()
            || a.get("classes")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty())
            || a.get("keyValues")
                .and_then(Value::as_array)
                .is_some_and(|c| !c.is_empty())
    })
}

// Only ASCII spaces, tabs and line feeds are trimmed: a no-break space or
// other Unicode space is content (carve#6438).
pub(super) fn trim_line(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n'])
}

pub(super) fn trim_end_line(text: &str) -> &str {
    text.trim_end_matches([' ', '\t', '\n'])
}

/// A delimiter run followed by whitespace does not open emphasis
/// (`CommonMark` 6.2), so the spaces at the edges of the content move outside
/// the delimiters. Content of spaces only has no delimiter form and takes the
/// HTML element.
pub(super) fn delimited(inner: &str, delimiter: &str, tag: &str) -> String {
    let core_start = inner.len() - inner.trim_start().len();
    let core = inner.trim();
    let lead = &inner[..core_start];
    let trail = &inner[core_start + core.len()..];
    if core.is_empty() {
        return if inner.is_empty() {
            String::new()
        } else {
            format!("<{tag}>{inner}</{tag}>")
        };
    }
    // A final hard break after a closing delimiter would end the paragraph and read as a backslash.
    let trailing_backslashes = core.len() - core.trim_end_matches('\\').len();
    if trailing_backslashes % 2 == 1 && trail.starts_with('\n') {
        let body = core.strip_suffix('\\').unwrap_or(core);
        return format!("{lead}{delimiter}{body}<br>{delimiter}{}", &trail[1..]);
    }
    format!("{lead}{delimiter}{core}{delimiter}{trail}")
}
