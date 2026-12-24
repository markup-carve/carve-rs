//! Effective Google Docs clipboard styles, C2-M-102.

use super::attrs;
use super::dom::{Dom, Id, Kind};
use super::paste::{css_text, declarations, element, replace, set_attrs, style};
use html5ever::LocalName;

#[derive(Clone, Copy, Default)]
struct DocsStyle {
    bold: bool,
    italic: bool,
    unmapped: UnmappedStyle,
}

#[derive(Clone, Copy, Default)]
struct UnmappedStyle {
    weight: bool,
    style: bool,
}

#[derive(Clone, Copy)]
struct DocsRun {
    id: Id,
    bold: bool,
    italic: bool,
}

impl DocsRun {
    fn new(id: Id, state: DocsStyle) -> Self {
        Self {
            id,
            bold: state.bold,
            italic: state.italic,
        }
    }

    fn plain(id: Id) -> Self {
        Self {
            id,
            bold: false,
            italic: false,
        }
    }
}

fn set_name(dom: &mut Dom, id: Id, name: &str) {
    if let Some(Kind::Element { name: tag, .. }) = dom.nodes.get_mut(id).map(|node| &mut node.kind)
    {
        *tag = LocalName::from(name);
    }
}

fn is_normal(value: &str) -> bool {
    value == "normal" || value.parse::<u16>().is_ok_and(|weight| weight < 600)
}

fn is_bold(value: &str) -> bool {
    value == "bold" || value.parse::<u16>().is_ok_and(|weight| weight >= 600)
}

fn kept_style(dom: &mut Dom, id: Id, consume_weight: bool, consume_style: bool) {
    let attrs = dom
        .attrs(id)
        .iter()
        .flat_map(|(key, value)| {
            if key != "style" {
                return vec![(key.clone(), value.clone())];
            }
            let kept: Vec<_> = declarations(value)
                .into_iter()
                .filter(|entry| {
                    !(entry.name == "font-weight" && consume_weight
                        || entry.name == "font-style" && consume_style)
                })
                .collect();
            if kept.is_empty() {
                Vec::new()
            } else {
                vec![(key.clone(), css_text(&kept))]
            }
        })
        .collect();
    set_attrs(dom, id, attrs);
}

fn unmapped(inherited: DocsStyle, weight: &str, font_style: &str, shorthand: bool) -> (bool, bool) {
    (
        inherited.unmapped.weight
            || shorthand
            || !weight.is_empty() && !is_bold(weight) && !is_normal(weight),
        inherited.unmapped.style
            || shorthand
            || !font_style.is_empty() && font_style != "italic" && font_style != "normal",
    )
}

fn span_style(
    dom: &mut Dom,
    id: Id,
    inherited: DocsStyle,
    weight: &str,
    font_style: &str,
    shorthand: bool,
) -> DocsStyle {
    let (unmapped_weight, unmapped_style) = unmapped(inherited, weight, font_style, shorthand);
    let bold = if is_bold(weight) {
        true
    } else if is_normal(weight) {
        false
    } else {
        inherited.bold
    };
    let italic = if font_style == "italic" {
        true
    } else if font_style == "normal" {
        false
    } else {
        inherited.italic
    };
    kept_style(
        dom,
        id,
        !unmapped_weight && (is_bold(weight) || is_normal(weight)),
        !unmapped_style && (font_style == "italic" || font_style == "normal"),
    );
    DocsStyle {
        bold,
        italic,
        unmapped: UnmappedStyle {
            weight: unmapped_weight,
            style: unmapped_style,
        },
    }
}

fn docs_style(dom: &mut Dom, id: Id, inherited: DocsStyle) -> DocsStyle {
    let weight = style(dom, id, "font-weight")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let font_style = style(dom, id, "font-style")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let shorthand = style(dom, id, "font").is_some();
    if dom.is(id, "span") {
        return span_style(dom, id, inherited, &weight, &font_style, shorthand);
    }
    DocsStyle {
        unmapped: UnmappedStyle {
            weight: inherited.unmapped.weight || !weight.is_empty() || shorthand,
            style: inherited.unmapped.style || !font_style.is_empty() || shorthand,
        },
        ..inherited
    }
}

fn wrap(dom: &mut Dom, children: Vec<Id>, bold: bool, italic: bool) -> Vec<Id> {
    if children.is_empty() {
        return Vec::new();
    }
    let inner = if italic {
        vec![element(dom, "em", Vec::new(), children)]
    } else {
        children
    };
    if bold {
        vec![element(dom, "strong", Vec::new(), inner)]
    } else {
        inner
    }
}

fn finish(dom: &mut Dom, runs: Vec<DocsRun>) -> Vec<Id> {
    let mut output = Vec::new();
    let mut pending = Vec::new();
    let mut bold = false;
    let mut italic = false;
    for run in runs {
        if !pending.is_empty() && (run.bold != bold || run.italic != italic) {
            output.extend(wrap(dom, std::mem::take(&mut pending), bold, italic));
        }
        bold = run.bold;
        italic = run.italic;
        pending.push(run.id);
    }
    output.extend(wrap(dom, pending, bold, italic));
    output
}

fn children(dom: &mut Dom, parent: Id, state: DocsStyle) -> Vec<DocsRun> {
    dom.children(parent)
        .to_vec()
        .into_iter()
        .flat_map(|child| node(dom, child, state))
        .collect()
}

fn semantic(dom: &Dom, id: Id, inherited: DocsStyle) -> (bool, bool, bool) {
    let bold = dom.is(id, "strong") || dom.is(id, "b");
    let italic = dom.is(id, "em") || dom.is(id, "i");
    let span = dom.is(id, "span")
        && !inherited.bold
        && !inherited.italic
        && (style(dom, id, "font-weight").is_some_and(|s| is_bold(&s.to_ascii_lowercase()))
            || style(dom, id, "font-style").is_some_and(|s| s.eq_ignore_ascii_case("italic")));
    (bold, italic, span)
}

fn is_social_strong(dom: &Dom, id: Id) -> bool {
    if !dom.is(id, "strong") {
        return false;
    }
    let Some(parent) = dom.parent(id).filter(|&p| dom.is(p, "span")) else {
        return false;
    };
    let class = dom.attr(parent, "class").unwrap_or("");
    class
        .split_ascii_whitespace()
        .next()
        .is_some_and(|first| first == "mention" || first == "tag")
}

fn semantic_inline(dom: &mut Dom, id: Id, runs: &[DocsRun], first: DocsRun) -> DocsRun {
    replace(dom, id, runs.iter().map(|run| run.id).collect());
    let is_bold = dom.is(id, "strong") || dom.is(id, "b");
    let is_italic = dom.is(id, "em") || dom.is(id, "i");
    if (!first.bold && is_bold) || (!first.italic && is_italic) {
        set_name(dom, id, "span");
        return first.with_id(id);
    }
    DocsRun {
        id,
        bold: first.bold && !is_bold,
        italic: first.italic && !is_italic,
    }
}

impl DocsRun {
    fn with_id(self, id: Id) -> Self {
        Self { id, ..self }
    }
}

fn uniform_inline(
    dom: &mut Dom,
    id: Id,
    runs: Vec<DocsRun>,
    first: DocsRun,
    inherited: DocsStyle,
    semantic_span: bool,
) -> Vec<DocsRun> {
    if matches!(dom.tag(id), Some("strong" | "b" | "em" | "i")) {
        return vec![semantic_inline(dom, id, &runs, first)];
    }
    replace(dom, id, runs.iter().map(|run| run.id).collect());
    if semantic_span && (first.bold || first.italic) {
        set_name(dom, id, if first.bold { "strong" } else { "em" });
        if first.bold && first.italic {
            let children = dom.children(id).to_vec();
            let em = element(dom, "em", Vec::new(), children);
            replace(dom, id, vec![em]);
        }
        return vec![DocsRun::plain(id)];
    }
    if dom.is(id, "a") && ((first.bold && !inherited.bold) || (first.italic && !inherited.italic)) {
        let styled = finish(dom, runs);
        replace(dom, id, styled);
        return vec![DocsRun::plain(id)];
    }
    vec![first.with_id(id)]
}

fn inline(
    dom: &mut Dom,
    id: Id,
    state: DocsStyle,
    inherited: DocsStyle,
    semantic_span: bool,
) -> Vec<DocsRun> {
    let runs = children(dom, id, state);
    let Some(first) = runs.first().copied() else {
        return vec![DocsRun::new(id, state)];
    };
    if runs
        .iter()
        .all(|run| run.bold == first.bold && run.italic == first.italic)
    {
        return uniform_inline(dom, id, runs, first, inherited, semantic_span);
    }
    if matches!(dom.tag(id), Some("strong" | "b" | "em" | "i")) {
        set_name(dom, id, "span");
    }
    let styled = finish(dom, runs);
    replace(dom, id, styled);
    vec![DocsRun::plain(id)]
}

fn is_boundary(dom: &Dom, id: Id) -> bool {
    attrs::is_block_element(dom, id)
        || matches!(
            dom.tag(id),
            Some("tbody" | "thead" | "tfoot" | "tr" | "td" | "th" | "colgroup" | "col")
        )
}

fn node(dom: &mut Dom, id: Id, inherited: DocsStyle) -> Vec<DocsRun> {
    if !dom.is_element(id) {
        return vec![DocsRun::new(id, inherited)];
    }
    if dom.is(id, "b")
        && dom
            .attr(id, "id")
            .is_some_and(|value| value.starts_with("docs-internal-guid-"))
    {
        return children(dom, id, inherited);
    }
    let (semantic_bold, semantic_italic, semantic_span) = semantic(dom, id, inherited);
    let state = docs_style(
        dom,
        id,
        DocsStyle {
            bold: inherited.bold || semantic_bold,
            italic: inherited.italic || semantic_italic,
            ..inherited
        },
    );
    if is_boundary(dom, id) {
        let runs = children(dom, id, state);
        let styled = finish(dom, runs);
        replace(dom, id, styled);
        return vec![DocsRun::plain(id)];
    }
    if (semantic_bold || semantic_italic) && dom.attrs(id).is_empty() && !is_social_strong(dom, id)
    {
        return children(dom, id, state);
    }
    if dom.is(id, "span") && dom.attrs(id).is_empty() {
        return children(dom, id, state);
    }
    inline(dom, id, state, inherited, semantic_span)
}

pub(super) fn normalize(dom: &mut Dom) {
    let root = dom.root;
    let runs = children(dom, root, DocsStyle::default());
    let styled = finish(dom, runs);
    replace(dom, root, styled);
}
