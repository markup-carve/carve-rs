//! An HTML renderer that takes an iterator of [`Event`]s and emits HTML.

use crate::jotdown::Alignment;
use crate::jotdown::Attributes;
use crate::jotdown::Container;
use crate::jotdown::CowStr;
use crate::jotdown::Event;
use crate::jotdown::LinkType;
use crate::jotdown::ListKind;
use crate::jotdown::Map;
use crate::jotdown::OrderedListNumbering::AlphaLower;
use crate::jotdown::OrderedListNumbering::AlphaUpper;
use crate::jotdown::OrderedListNumbering::Decimal;
use crate::jotdown::OrderedListNumbering::RomanLower;
use crate::jotdown::OrderedListNumbering::RomanUpper;
use crate::jotdown::Render;
use crate::jotdown::SpanLinkType;
use crate::jotdown::Set;
use crate::chars::fold_label;

/// Render events into a string.
///
/// This is a convenience function for using [`Renderer::push_events`] with fewer imports and
/// without an intermediate variable.
///
/// # Examples
///
/// ```text
/// let events = jotdown::Parser::new("hello");
/// assert_eq!(jotdown::html::render_to_string(events), "<p>hello</p>\n");
/// ```
pub fn render_to_string<'s, I>(events: I) -> String
where
    I: Iterator<Item = Event<'s>>,
{
    let mut s = String::new();
    Renderer::default().push_events(events, &mut s).unwrap();
    s
}

/// Render HTML for the Carve Djot import bridge, retaining authored footnote keys.
/// Also says whether authored markup in it could be read as note markup (carve#7561).
pub(crate) fn render_to_string_for_import<'s, I>(events: I, nested_marker: &str) -> (String, bool)
where
    I: Iterator<Item = Event<'s>>,
{
    let mut s = String::new();
    let mut renderer = Renderer::default();
    renderer.nested_marker = nested_marker.to_string();
    renderer.carve_footnote_labels = true;
    renderer.carve_div_class_first = true;
    renderer.footnotes.keep_unreferenced = true;
    renderer.push_events(events, &mut s).unwrap();
    (s, renderer.note_like)
}

#[derive(Clone)]
/// Options for indentation of HTML output.
pub struct Indentation {
    /// String to use for each indentation level.
    ///
    /// NOTE: The resulting HTML output may be invalid depending on the contents of this string.
    ///
    /// # Examples
    ///
    /// Defaults to a single tab character:
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// let src = "> a\n";
    /// let events = Parser::new(src);
    ///
    /// let mut html = String::new();
    /// let mut renderer = Renderer::indented(Indentation::default());
    /// renderer.push_events(events.clone(), &mut html).unwrap();
    /// assert_eq!(
    ///     html,
    ///     concat!(
    ///         "<blockquote>\n",
    ///         "\t<p>a</p>\n",
    ///         "</blockquote>\n",
    ///     ),
    /// );
    /// ```
    ///
    /// To indent with e.g. 4 spaces, set to `"    "`:
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// # let src = "> a\n";
    /// # let events = Parser::new(src);
    /// # let mut html = String::new();
    /// let mut renderer = Renderer::indented(Indentation {
    ///     string: "    ".to_string(),
    ///     ..Indentation::default()
    /// });
    /// renderer.push_events(events.clone(), &mut html).unwrap();
    /// assert_eq!(
    ///     html,
    ///     concat!(
    ///         "<blockquote>\n",
    ///         "    <p>a</p>\n",
    ///         "</blockquote>\n",
    ///     ),
    /// );
    /// ```
    pub string: String,
    /// Number of indentation levels to use for the outermost elements.
    ///
    /// # Examples
    ///
    /// Defaults to zero:
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// let src = "> a\n";
    /// let events = Parser::new(src);
    ///
    /// let mut html = String::new();
    /// let mut renderer = Renderer::indented(Indentation::default());
    /// renderer.push_events(events.clone(), &mut html).unwrap();
    /// assert_eq!(
    ///     html,
    ///     concat!(
    ///         "<blockquote>\n",
    ///         "\t<p>a</p>\n",
    ///         "</blockquote>\n",
    ///     ),
    /// );
    /// ```
    ///
    /// Set to a non-zero value to use a starting indent:
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// # let src = "> a\n";
    /// # let events = Parser::new(src);
    /// # let mut html = String::new();
    /// let mut renderer = Renderer::indented(Indentation {
    ///     initial_level: 2,
    ///     ..Indentation::default()
    /// });
    /// renderer.push_events(events.clone(), &mut html).unwrap();
    /// assert_eq!(
    ///     html,
    ///     concat!(
    ///         "\t\t<blockquote>\n",
    ///         "\t\t\t<p>a</p>\n",
    ///         "\t\t</blockquote>\n",
    ///     ),
    /// );
    /// ```
    pub initial_level: usize,
}

impl Default for Indentation {
    fn default() -> Self {
        Self {
            string: "\t".to_string(),
            initial_level: 0,
        }
    }
}

impl<'s> Renderer<'s> {
    /// Create a renderer that emits no whitespace between elements.
    ///
    /// # Examples
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// let src = concat!(
    ///     "- a\n",
    ///     "\n",
    ///     "  - b\n",
    ///     "\n",
    ///     "  - c\n",
    /// );
    /// let mut actual = String::new();
    /// let mut renderer = Renderer::minified();
    /// renderer.push_events(Parser::new(src), &mut actual).unwrap();
    /// let expected =
    ///     "<ul><li>a<ul><li><p>b</p></li><li><p>c</p></li></ul></li></ul>";
    /// assert_eq!(actual, expected);
    /// ```
    #[must_use]
    pub fn minified() -> Self {
        Self::new(None)
    }

    /// Create a renderer that indents lines based on their block element depth.
    ///
    /// See the [`Indentation`] struct for indentation options.
    ///
    /// # Examples
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// let src = concat!(
    ///     "- a\n",
    ///     "\n",
    ///     "  - b\n",
    ///     "\n",
    ///     "  - c\n",
    /// );
    /// let mut actual = String::new();
    /// let mut renderer = Renderer::indented(Indentation::default());
    /// renderer.push_events(Parser::new(src), &mut actual).unwrap();
    /// let expected = concat!(
    ///     "<ul>\n",
    ///     "\t<li>\n",
    ///     "\t\ta\n",
    ///     "\t\t<ul>\n",
    ///     "\t\t\t<li>\n",
    ///     "\t\t\t\t<p>b</p>\n",
    ///     "\t\t\t</li>\n",
    ///     "\t\t\t<li>\n",
    ///     "\t\t\t\t<p>c</p>\n",
    ///     "\t\t\t</li>\n",
    ///     "\t\t</ul>\n",
    ///     "\t</li>\n",
    ///     "</ul>\n",
    /// );
    /// assert_eq!(actual, expected);
    /// ```
    #[must_use]
    pub fn indented(indent: Indentation) -> Self {
        Self::new(Some(indent))
    }
}

impl<'s> Default for Renderer<'s> {
    /// Place block elements on separate lines.
    ///
    /// This is the default behavior and matches the reference implementation.
    ///
    /// # Examples
    ///
    /// ```text
    /// # use jotdown::*;
    /// # use jotdown::html::*;
    /// let src = concat!(
    ///     "- a\n",
    ///     "\n",
    ///     "  - b\n",
    ///     "\n",
    ///     "  - c\n",
    /// );
    /// let mut actual = String::new();
    /// let mut renderer = Renderer::default();
    /// renderer.push_events(Parser::new(src), &mut actual).unwrap();
    /// let expected = concat!(
    ///     "<ul>\n",
    ///     "<li>\n",
    ///     "a\n",
    ///     "<ul>\n",
    ///     "<li>\n",
    ///     "<p>b</p>\n",
    ///     "</li>\n",
    ///     "<li>\n",
    ///     "<p>c</p>\n",
    ///     "</li>\n",
    ///     "</ul>\n",
    ///     "</li>\n",
    ///     "</ul>\n",
    /// );
    /// assert_eq!(actual, expected);
    /// ```
    fn default() -> Self {
        Self::new(Some(Indentation {
            string: String::new(),
            initial_level: 0,
        }))
    }
}

impl<'s> Render<'s> for Renderer<'s> {
    fn push_event<W>(&mut self, event: Event<'s>, mut out: W) -> std::fmt::Result
    where
        W: std::fmt::Write,
    {
        self.render_event(event, &mut out)
    }
}

#[derive(Default)]
enum Raw {
    #[default]
    None,
    Html,
    Other,
}

#[derive(Clone, Copy)]
enum BlockContext {
    TightList,
    LooseList,
    Item,
    Other,
}

/// [`Render`] implementor that writes HTML output.
///
/// By default, block elements are placed on separate lines. To configure the formatting of the
/// output, see the [`Renderer::minified`] and [`Renderer::indented`] constructors.
pub struct Renderer<'s> {
    indent: Option<Indentation>,
    depth: usize,
    raw: Raw,
    img_alt_text: usize,
    /// The outermost open image has an undefined reference: djot.js writes no alt and no src for it.
    img_unresolved: bool,
    block_context: Vec<BlockContext>,
    /// The last paragraph is written without its element.
    bare_paragraph: bool,
    first_line: bool,
    ignore: bool,
    footnotes: Footnotes<'s>,
    carve_footnote_labels: bool,
    /// The Djot import bridge puts a named div's class before authored classes.
    carve_div_class_first: bool,
    /// Per open link, whether it is written as a span (carve#7237).
    link_spans: Vec<bool>,
    /// The attribute that writes a nested link as a span.
    nested_marker: String,
    /// Open superscripts.
    superscripts: usize,
    /// The output holds authored markup that could be read as note markup.
    note_like: bool,
}

/// Whether an importer could take an element with this attribute for note markup.
fn is_note_like(key: &str, value: &str) -> bool {
    (key.eq_ignore_ascii_case("role") && value.contains("doc-"))
        || (key.eq_ignore_ascii_case("class") && value.contains("footnote"))
        || key
            .get(..13)
            .is_some_and(|k| k.eq_ignore_ascii_case("data-footnote"))
}

/// carve#7237: the attribute that writes a nested link as a span, which the
/// HTML parser does not split; the importer turns it back into a link.
const NESTED_LINK: &str = "data-carve-djot-nested-link";

/// The marker attribute, one `input` does not spell (carve-js `markerFor`).
pub(crate) fn nested_link_marker(input: &str) -> String {
    let lower = input.to_lowercase();
    if !lower.contains(NESTED_LINK) {
        return NESTED_LINK.into();
    }
    (0usize..)
        .map(|index| format!("{NESTED_LINK}-{index}"))
        .find(|name| !lower.contains(name.as_str()))
        .unwrap_or_default()
}

impl<'s> Renderer<'s> {
    fn new(indent: Option<Indentation>) -> Self {
        let depth = if let Some(indent) = &indent {
            indent.initial_level
        } else {
            0
        };
        Self {
            indent,
            depth,
            raw: Raw::default(),
            img_alt_text: 0,
            img_unresolved: false,
            block_context: Vec::new(),
            bare_paragraph: false,
            first_line: true,
            ignore: false,
            footnotes: Footnotes::default(),
            carve_footnote_labels: false,
            carve_div_class_first: false,
            link_spans: Vec::new(),
            nested_marker: String::new(),
            superscripts: 0,
            note_like: false,
        }
    }

    fn block<W>(&mut self, out: &mut W, depth_change: isize) -> std::fmt::Result
    where
        W: std::fmt::Write,
    {
        if self.indent.is_none() {
            return Ok(());
        }

        if !self.first_line {
            out.write_char('\n')?;
        }

        let next_depth = (self.depth as isize + depth_change) as usize;
        if depth_change < 0 {
            self.depth = next_depth;
        }
        self.indent(out)?;
        if depth_change > 0 {
            self.depth = next_depth;
        }

        Ok(())
    }

    fn indent<W>(&self, out: &mut W) -> std::fmt::Result
    where
        W: std::fmt::Write,
    {
        if let Some(indent) = &self.indent {
            if !indent.string.is_empty() {
                for _ in 0..self.depth {
                    out.write_str(&indent.string)?;
                }
            }
        }
        Ok(())
    }

    fn tight_item_paragraph(&self) -> bool {
        matches!(
            self.block_context.as_slice(),
            [.., BlockContext::TightList, BlockContext::Item]
        )
    }

    fn render_event<W>(&mut self, e: Event<'s>, out: &mut W) -> std::fmt::Result
    where
        W: std::fmt::Write,
    {
        if let Event::Start(Container::Footnote { label }, ..) = e {
            self.footnotes.start(label, Vec::new());
            return Ok(());
        } else if let Some(events) = self.footnotes.current() {
            if matches!(e, Event::End(Container::Footnote { .. })) {
                self.footnotes.end();
            } else {
                events.push(e);
            }
            return Ok(());
        }

        if matches!(&e, Event::Start(Container::LinkDefinition { .. }, ..)) {
            self.ignore = true;
            return Ok(());
        }

        if matches!(&e, Event::End(Container::LinkDefinition { .. })) {
            self.ignore = false;
            return Ok(());
        }

        if self.ignore {
            return Ok(());
        }

        if self.img_unresolved
            && !matches!(&e, Event::Start(Container::Image(..), _) | Event::End(Container::Image(..)))
        {
            return Ok(());
        }

        match e {
            Event::Start(c, attrs) => {
                if c.is_block() {
                    self.block(out, c.is_block_container().into())?;
                }
                if self.img_alt_text > 0 && !matches!(c, Container::Image(..)) {
                    return Ok(());
                }
                if c.is_block_container() {
                    self.block_context.push(match &c {
                        Container::List { tight: true, .. } => BlockContext::TightList,
                        Container::List { .. } => BlockContext::LooseList,
                        Container::ListItem | Container::TaskListItem { .. } => BlockContext::Item,
                        _ => BlockContext::Other,
                    });
                }
                match &c {
                    Container::Document => return Ok(()),
                    Container::Blockquote => out.write_str("<blockquote")?,
                    Container::List { kind, .. } => {
                        match kind {
                            ListKind::Unordered(..) | ListKind::Task(..) => out.write_str("<ul")?,
                            ListKind::Ordered {
                                numbering, start, ..
                            } => {
                                out.write_str("<ol")?;
                                if *start > 1 {
                                    write!(out, r#" start="{start}""#)?;
                                }
                                if let Some(ty) = match numbering {
                                    Decimal => None,
                                    AlphaLower => Some('a'),
                                    AlphaUpper => Some('A'),
                                    RomanLower => Some('i'),
                                    RomanUpper => Some('I'),
                                } {
                                    write!(out, r#" type="{ty}""#)?;
                                }
                            }
                        }
                    }
                    Container::ListItem | Container::TaskListItem { .. } => {
                        out.write_str("<li")?;
                    }
                    Container::DescriptionList => out.write_str("<dl")?,
                    Container::DescriptionDetails => out.write_str("<dd")?,
                    Container::Footnote { .. } => unreachable!(),
                    Container::Table => out.write_str("<table")?,
                    Container::TableRow { .. } => out.write_str("<tr")?,
                    Container::Section { .. } => out.write_str("<section")?,
                    Container::Div { class } => {
                        self.note_like |= is_note_like("class", class);
                        out.write_str("<div")?;
                    }
                    Container::Paragraph => {
                        // carve-rs#5306: attributes need the element to reach the importer.
                        self.bare_paragraph =
                            self.tight_item_paragraph() && attrs.unique_pairs().next().is_none();
                        if self.bare_paragraph {
                            return Ok(());
                        }
                        out.write_str("<p")?;
                    }
                    Container::Heading { level, .. } => write!(out, "<h{level}")?,
                    Container::TableCell { head: false, .. } => out.write_str("<td")?,
                    Container::TableCell { head: true, .. } => out.write_str("<th")?,
                    Container::Caption => out.write_str("<caption")?,
                    Container::DescriptionTerm => out.write_str("<dt")?,
                    Container::CodeBlock { .. } => out.write_str("<pre")?,
                    Container::Span | Container::Math { .. } => out.write_str("<span")?,
                    Container::Link(dst, ty) => {
                        let span = !self.nested_marker.is_empty()
                            && attrs.unique_pairs().any(|(a, _)| a == self.nested_marker);
                        self.link_spans.push(span);
                        out.write_str(if span { "<span" } else { "<a" })?;
                        if !matches!(ty, LinkType::Span(SpanLinkType::Unresolved)) {
                            out.write_str(r#" href=""#)?;
                            if matches!(ty, LinkType::Email) {
                                out.write_str("mailto:")?;
                            }
                            write_attr(dst, out)?;
                            out.write_char('"')?;
                        }
                    }
                    Container::Image(_, ty) => {
                        self.img_alt_text += 1;
                        if self.img_alt_text == 1 {
                            self.img_unresolved = matches!(ty, SpanLinkType::Unresolved);
                            out.write_str("<img")?;
                        } else {
                            return Ok(());
                        }
                    }
                    Container::Verbatim => out.write_str("<code")?,
                    Container::RawBlock { format } | Container::RawInline { format } => {
                        self.raw = if format == "html" {
                            Raw::Html
                        } else {
                            Raw::Other
                        };
                        return Ok(());
                    }
                    Container::Subscript => out.write_str("<sub")?,
                    Container::Superscript => {
                        self.superscripts += 1;
                        out.write_str("<sup")?;
                    }
                    Container::Insert => out.write_str("<ins")?,
                    Container::Delete => out.write_str("<del")?,
                    Container::Strong => out.write_str("<strong")?,
                    Container::Emphasis => out.write_str("<em")?,
                    Container::Mark => out.write_str("<mark")?,
                    Container::LinkDefinition { .. } => return Ok(()),
                }

                let mut alt_carrier = String::from("data-carve-djot-alt-carrier");
                if matches!(c, Container::Image(..)) {
                    for (name, _) in attrs.unique_pairs() {
                        if let Some(suffix) = name
                            .to_ascii_lowercase()
                            .strip_prefix("data-carve-djot-alt-carrier")
                            && suffix.bytes().all(|byte| byte == b'_')
                        {
                            while alt_carrier.len() <= name.len() {
                                alt_carrier.push('_');
                            }
                        }
                    }
                }
                let mut id_written = false;
                let mut class_written = false;
                for (a, v) in attrs.unique_pairs() {
                    self.note_like = self.note_like || is_note_like(a, &v.to_string());
                    // The image's HTML alt spells its Djot description. Keep an
                    // authored alt attribute in a separate import carrier.
                    let name = if matches!(c, Container::Image(..)) && a == "alt" {
                        alt_carrier.as_str()
                    } else {
                        a
                    };
                    write!(out, r#" {name}=""#)?;
                    let div_name_first = a == "class"
                        && self.carve_div_class_first
                        && matches!(&c, Container::Div { class } if !class.is_empty());
                    if div_name_first {
                        write_class(&c, false, out)?;
                        if v.parts().any(|part| !part.is_empty()) {
                            out.write_char(' ')?;
                        }
                    }
                    v.parts().try_for_each(|part| write_attr(part, out))?;
                    match a {
                        "class" => {
                            class_written = true;
                            if !div_name_first {
                                write_class(&c, true, out)?;
                            }
                        }
                        "id" => id_written = true,
                        _ => {}
                    }
                    out.write_char('"')?;
                }

                if let Container::Heading {
                    id,
                    has_section: false,
                    ..
                }
                | Container::Section { id } = &c
                {
                    if !id_written && !id.is_empty() {
                        out.write_str(r#" id=""#)?;
                        write_attr(id, out)?;
                        out.write_char('"')?;
                    }
                } else if (matches!(c.clone(), Container::Div { class } if !class.is_empty())
                    || matches!(
                        c,
                        Container::Math { .. }
                            | Container::List {
                                kind: ListKind::Task(..),
                                ..
                            }
                    ))
                    && !class_written
                {
                    out.write_str(r#" class=""#)?;
                    write_class(&c, false, out)?;
                    out.write_char('"')?;
                }

                match c {
                    Container::TableCell { alignment, .. }
                        if !matches!(alignment, Alignment::Unspecified) =>
                    {
                        let a = match alignment {
                            Alignment::Unspecified => unreachable!(),
                            Alignment::Left => "left",
                            Alignment::Center => "center",
                            Alignment::Right => "right",
                        };
                        write!(out, r#" style="text-align: {a};">"#)?;
                    }
                    Container::CodeBlock { language } => {
                        if language.is_empty() {
                            out.write_str("><code>")?;
                        } else {
                            out.write_str(r#"><code class="language-"#)?;
                            write_attr(&language, out)?;
                            out.write_str(r#"">"#)?;
                        }
                    }
                    Container::Image(..) => {
                        if self.img_alt_text == 1 && !self.img_unresolved {
                            out.write_str(r#" alt=""#)?;
                        }
                    }
                    Container::Math { display } => {
                        out.write_str(if display { r">\[" } else { r">\(" })?;
                    }
                    Container::TaskListItem { checked } => {
                        out.write_char('>')?;
                        self.block(out, 0)?;
                        if checked {
                            out.write_str(r#"<input disabled="" type="checkbox" checked=""/>"#)?;
                        } else {
                            out.write_str(r#"<input disabled="" type="checkbox"/>"#)?;
                        }
                    }
                    _ => out.write_char('>')?,
                }
            }
            Event::End(c) => {
                if c.is_block_container() {
                    self.block(out, -1)?;
                }
                if self.img_alt_text > 0 && !matches!(c, Container::Image(..)) {
                    return Ok(());
                }
                if c.is_block_container() {
                    self.block_context.pop();
                }
                match c {
                    Container::Document => return self.render_epilogue(out),
                    Container::Blockquote => out.write_str("</blockquote>")?,
                    Container::List { kind, .. } => {
                        match kind {
                            ListKind::Unordered(..) | ListKind::Task(..) => {
                                out.write_str("</ul>")?;
                            }
                            ListKind::Ordered { .. } => out.write_str("</ol>")?,
                        }
                    }
                    Container::ListItem | Container::TaskListItem { .. } => {
                        out.write_str("</li>")?;
                    }
                    Container::DescriptionList => out.write_str("</dl>")?,
                    Container::DescriptionDetails => out.write_str("</dd>")?,
                    Container::Footnote { .. } => unreachable!(),
                    Container::Table => out.write_str("</table>")?,
                    Container::TableRow { .. } => out.write_str("</tr>")?,
                    Container::Section { .. } => out.write_str("</section>")?,
                    Container::Div { .. } => out.write_str("</div>")?,
                    Container::Paragraph => {
                        if self.bare_paragraph {
                            return Ok(());
                        }
                        out.write_str("</p>")?;
                    }
                    Container::Heading { level, .. } => write!(out, "</h{level}>")?,
                    Container::TableCell { head: false, .. } => out.write_str("</td>")?,
                    Container::TableCell { head: true, .. } => out.write_str("</th>")?,
                    Container::Caption => out.write_str("</caption>")?,
                    Container::DescriptionTerm => out.write_str("</dt>")?,
                    Container::CodeBlock { .. } => out.write_str("</code></pre>")?,
                    Container::Span => out.write_str("</span>")?,
                    Container::Link(..) => {
                        let span = self.link_spans.pop().unwrap_or(false);
                        out.write_str(if span { "</span>" } else { "</a>" })?;
                    }
                    Container::Image(src, ty) => {
                        if self.img_alt_text == 1 && self.img_unresolved {
                            out.write_char('>')?;
                            self.img_unresolved = false;
                        } else if self.img_alt_text == 1 {
                            // carve-rs#5221: as djot.js, an empty destination is a present, empty `src`.
                            if !src.is_empty() || ty != SpanLinkType::Unresolved {
                                out.write_str(r#"" src=""#)?;
                                write_attr(&src, out)?;
                            }
                            out.write_str(r#"">"#)?;
                        }
                        self.img_alt_text -= 1;
                    }
                    Container::Verbatim => out.write_str("</code>")?,
                    Container::Math { display } => {
                        out.write_str(if display { r"\]</span>" } else { r"\)</span>" })?;
                    }
                    Container::RawBlock { .. } | Container::RawInline { .. } => {
                        self.raw = Raw::None;
                    }
                    Container::Subscript => out.write_str("</sub>")?,
                    Container::Superscript => {
                        self.superscripts = self.superscripts.saturating_sub(1);
                        out.write_str("</sup>")?;
                    }
                    Container::Insert => out.write_str("</ins>")?,
                    Container::Delete => out.write_str("</del>")?,
                    Container::Strong => out.write_str("</strong>")?,
                    Container::Emphasis => out.write_str("</em>")?,
                    Container::Mark => out.write_str("</mark>")?,
                    Container::LinkDefinition { .. } => unreachable!(),
                }
            }
            Event::Str(s) => match self.raw {
                Raw::None if self.img_alt_text > 0 => write_attr(&s, out)?,
                Raw::None => write_text(&s, out)?,
                Raw::Html => out.write_str(&s)?,
                Raw::Other => {}
            },
            // Escaped brackets in an alt note label survive as authored scalar text.
            Event::FootnoteReference(label, attrs) => {
                if self.img_alt_text > 0 && (label.contains('[') || label.ends_with('\\')) {
                    write_attr(&label, out)?;
                } else if self.img_alt_text == 0 {
                    let number = self.footnotes.reference(label);
                    self.note_like |= self.superscripts > 0;
                    self.render_reference(number, &attrs, out)?;
                }
            }
            Event::Symbol(sym) => write!(out, ":{sym}:")?,
            // Image descriptions are authored scalar text, even when Djot would smarten
            // the same marks in ordinary prose (carve-rs#5117).
            Event::LeftSingleQuote | Event::RightSingleQuote if self.img_alt_text > 0 => {
                write_attr("'", out)?;
            }
            Event::LeftDoubleQuote | Event::RightDoubleQuote if self.img_alt_text > 0 => {
                write_attr("\"", out)?;
            }
            Event::Ellipsis if self.img_alt_text > 0 => write_attr("...", out)?,
            Event::EnDash if self.img_alt_text > 0 => write_attr("--", out)?,
            Event::EmDash if self.img_alt_text > 0 => write_attr("---", out)?,
            Event::LeftSingleQuote => out.write_str("‘")?,
            Event::RightSingleQuote => out.write_str("’")?,
            Event::LeftDoubleQuote => out.write_str("“")?,
            Event::RightDoubleQuote => out.write_str("”")?,
            Event::Ellipsis => out.write_str("…")?,
            Event::EnDash => out.write_str("–")?,
            Event::EmDash => out.write_str("—")?,
            // djot.js alt text keeps no nonbreaking space.
            Event::NonBreakingSpace if self.img_alt_text > 0 => {}
            Event::NonBreakingSpace => out.write_str("&nbsp;")?,
            Event::Hardbreak => {
                if self.img_alt_text > 0 {
                    out.write_char('\n')?;
                } else {
                    out.write_str("<br>")?;
                    self.block(out, 0)?;
                }
            }
            Event::Softbreak => {
                out.write_char('\n')?;
                self.indent(out)?;
            }
            Event::Escape | Event::Blankline | Event::Attributes(..) => {}
            Event::ThematicBreak(attrs) => {
                self.block(out, 0)?;
                out.write_str("<hr")?;
                for (a, v) in attrs.unique_pairs() {
                    write!(out, r#" {a}=""#)?;
                    v.parts().try_for_each(|part| write_attr(part, out))?;
                    out.write_char('"')?;
                }
                out.write_str(">")?;
            }
        }
        self.first_line = false;

        Ok(())
    }

    /// An authored id replaces the generated one, which would otherwise win as the first of two.
    fn render_reference<W>(
        &mut self,
        number: usize,
        attrs: &Attributes<'s>,
        out: &mut W,
    ) -> std::fmt::Result
    where
        W: std::fmt::Write,
    {
        // HTML attribute names are case-insensitive: `ID=q` is the id (carve-rs#5541).
        let is_id = |key: &str| key.eq_ignore_ascii_case("id");
        out.write_str("<a id=\"")?;
        match attrs.unique_pairs().find(|(key, _)| is_id(key)) {
            Some((_, id)) => write_attr(&id.to_string(), out)?,
            None => write!(out, "fnref{number}")?,
        }
        write!(out, r##"" href="#fn{number}" role="doc-noteref""##)?;
        for (key, value) in attrs.unique_pairs().filter(|(key, _)| !is_id(key)) {
            let value = value.to_string();
            self.note_like |= is_note_like(key, &value);
            write!(out, r#" {key}=""#)?;
            write_attr(&value, out)?;
            out.write_char('"')?;
        }
        write!(out, "><sup>{number}</sup></a>")
    }

    fn render_epilogue<W>(&mut self, out: &mut W) -> std::fmt::Result
    where
        W: std::fmt::Write,
    {
        if self.footnotes.reference_encountered() || self.footnotes.unreferenced_pending() {
            let import_keys = self
                .carve_footnote_labels
                .then(|| self.footnotes.import_keys());
            self.block(out, 0)?;
            out.write_str("<section role=\"doc-endnotes\">")?;
            self.block(out, 0)?;
            out.write_str("<hr>")?;
            self.block(out, 0)?;
            out.write_str("<ol>")?;

            while let Some((number, events)) = self.footnotes.next() {
                self.block(out, 0)?;
                write!(out, "<li id=\"fn{number}\"")?;
                if let Some(key) = import_keys
                    .as_ref()
                    .and_then(|keys| keys.get(number - 1))
                    .and_then(Option::as_deref)
                {
                    out.write_str(" data-carve-footnote-label=\"")?;
                    write_attr(key, out)?;
                    out.write_char('"')?;
                }
                out.write_char('>')?;

                // The importer drops backlinks, so none is written.
                for e in events.into_iter().flatten() {
                    if matches!(&e, Event::Blankline | Event::Escape) {
                        continue;
                    }
                    self.render_event(e, out)?;
                }

                self.block(out, 0)?;
                out.write_str("</li>")?;
            }

            self.block(out, 0)?;
            out.write_str("</ol>")?;
            self.block(out, 0)?;
            out.write_str("</section>")?;
        }

        if self.indent.is_some() {
            out.write_char('\n')?;
        }

        Ok(())
    }
}

fn write_class<W>(c: &Container, mut first_written: bool, out: &mut W) -> std::fmt::Result
where
    W: std::fmt::Write,
{
    if let Some(cls) = match c {
        Container::List {
            kind: ListKind::Task(..),
            ..
        } => Some("task-list"),
        Container::Math { display: false } => Some("math inline"),
        Container::Math { display: true } => Some("math display"),
        _ => None,
    } {
        first_written = true;
        out.write_str(cls)?;
    }
    if let Container::Div { class } = c {
        if !class.is_empty() {
            if first_written {
                out.write_char(' ')?;
            }
            out.write_str(class)?;
        }
    }
    Ok(())
}

fn write_text<W>(s: &str, out: &mut W) -> std::fmt::Result
where
    W: std::fmt::Write,
{
    write_escape(s, false, out)
}

fn write_attr<W>(s: &str, out: &mut W) -> std::fmt::Result
where
    W: std::fmt::Write,
{
    write_escape(s, true, out)
}

fn write_escape<W>(mut s: &str, escape_quotes: bool, out: &mut W) -> std::fmt::Result
where
    W: std::fmt::Write,
{
    let mut ent = "";
    while let Some(i) = s.find(|c| {
        match c {
            '<' => Some("&lt;"),
            '>' => Some("&gt;"),
            '&' => Some("&amp;"),
            '"' if escape_quotes => Some("&quot;"),
            _ => None,
        }
        .is_some_and(|s| {
            ent = s;
            true
        })
    }) {
        out.write_str(&s[..i])?;
        out.write_str(ent)?;
        s = &s[i + 1..];
    }
    out.write_str(s)
}

/// Helper to aggregate footnotes for rendering at the end of the document. It will cache footnote
/// events until they should be emitted at the end.
///
/// When footnotes should be rendered, they can be pulled with the [`Footnotes::next`] function in
/// the order they were first referenced.
#[derive(Default)]
struct Footnotes<'s> {
    /// Stack of current open footnotes, with label and staging buffer.
    open: Vec<(CowStr<'s>, Vec<Event<'s>>)>,
    /// Footnote references in the order they were first encountered.
    references: Vec<CowStr<'s>>,
    /// Events for each footnote.
    events: Map<CowStr<'s>, Vec<Event<'s>>>,
    /// Number of last footnote that was emitted.
    number: usize,
    /// carve-rs: footnote labels in definition order, and whether a note no reference reaches is
    /// still written after the referenced ones, as the carve-js importer does (carve-js#5908).
    defined: Vec<CowStr<'s>>,
    keep_unreferenced: bool,
    unreferenced_at: usize,
}

impl<'s> Footnotes<'s> {
    /// Keys carried through the HTML importer. A numeric fallback has no carrier.
    fn import_keys(&self) -> Vec<Option<String>> {
        let folded: Vec<String> = self
            .reachable_references()
            .iter()
            .map(|key| fold_label(key))
            .collect();
        let mut counts: Map<&str, usize> = Map::new();
        for key in &folded {
            *counts.entry(key.as_str()).or_default() += 1;
        }
        let mut used = Set::new();
        let mut keys: Vec<Option<String>> = folded
            .iter()
            .map(|key| {
                (counts.get(key.as_str()) == Some(&1) && representable_note_key(key))
                    .then(|| key.clone())
            })
            .collect();
        for key in keys.iter().flatten() {
            used.insert(key.clone());
        }
        for (index, key) in keys.iter_mut().enumerate() {
            if key.is_none() {
                *key = Some(fallback_note_key(index + 1, &mut used));
            }
        }
        keys.into_iter()
            .enumerate()
            .map(|(index, key)| key.filter(|key| key != &(index + 1).to_string()))
            .collect()
    }

    /// The epilogue discovers references inside note bodies as it emits notes.
    fn reachable_references(&self) -> Vec<CowStr<'s>> {
        let mut references = self.references.clone();
        let mut seen: Set<CowStr<'s>> = references.iter().cloned().collect();
        let mut index = 0;
        let mut cursor = 0;
        loop {
            if index == references.len() {
                let Some(label) = self.next_unreferenced(&mut cursor, |label| seen.contains(label))
                else {
                    break;
                };
                seen.insert(label.clone());
                references.push(label);
            }
            if let Some(events) = self.events.get(&references[index]) {
                let mut images = 0usize;
                for event in events {
                    match event {
                        Event::Start(Container::Image(..), _) => images += 1,
                        Event::End(Container::Image(..)) => images = images.saturating_sub(1),
                        _ => {}
                    }
                    if let Event::FootnoteReference(label, _) = event
                        && images == 0
                        && seen.insert(fold_label(label).into())
                    {
                        references.push(fold_label(label).into());
                    }
                }
            }
            index += 1;
        }
        references
    }

    fn unreferenced_pending(&self) -> bool {
        self.keep_unreferenced && !self.defined.is_empty()
    }

    /// The next defined label from `cursor` on not yet numbered, when unreferenced notes are kept.
    fn next_unreferenced(
        &self,
        cursor: &mut usize,
        numbered: impl Fn(&CowStr<'s>) -> bool,
    ) -> Option<CowStr<'s>> {
        if !self.keep_unreferenced {
            return None;
        }
        while let Some(label) = self.defined.get(*cursor) {
            *cursor += 1;
            if !numbered(label) {
                return Some(label.clone());
            }
        }
        None
    }

    /// Returns `true` if any reference has been encountered.
    fn reference_encountered(&self) -> bool {
        !self.references.is_empty()
    }

    /// Add a footnote reference.
    fn reference(&mut self, label: CowStr<'s>) -> usize {
        let label: CowStr<'s> = fold_label(&label).into();
        self.references
            .iter()
            .position(|t| *t == label)
            .map_or_else(
                || {
                    self.references.push(label);
                    self.references.len()
                },
                |i| i + 1,
            )
    }

    /// Start aggregating a footnote.
    fn start(&mut self, label: CowStr<'s>, events: Vec<Event<'s>>) {
        self.open.push((fold_label(&label).into(), events));
    }

    /// Obtain the current (most recently started) footnote.
    fn current(&mut self) -> Option<&mut Vec<Event<'s>>> {
        self.open.last_mut().map(|(_, e)| e)
    }

    /// End the current (most recently started) footnote.
    fn end(&mut self) {
        let (label, stage) = self.open.pop().unwrap();
        if self.events.insert(label.clone(), stage).is_none() {
            self.defined.push(label);
        }
    }
}

impl<'s> Iterator for Footnotes<'s> {
    type Item = (usize, Option<Vec<Event<'s>>>);

    fn next(&mut self) -> Option<Self::Item> {
        if self.number == self.references.len() {
            let mut cursor = self.unreferenced_at;
            let references = &self.references;
            let next = self.next_unreferenced(&mut cursor, |label| references.contains(label));
            self.unreferenced_at = cursor;
            if let Some(label) = next {
                self.references.push(label);
            }
        }
        self.references.get(self.number).map(|label| {
            self.number += 1;
            (self.number, self.events.remove(label))
        })
    }
}

/// A key must read as both a Carve footnote reference and definition.
fn representable_note_key(key: &str) -> bool {
    if key.is_empty() || key.match_indices("%%").any(|(at, _)| {
        key.get(..at)
            .and_then(|before| before.chars().next_back())
            .is_some_and(crate::chars::is_flank_space)
    }) {
        return false;
    }
    let marker = format!("[^{key}]: body");
    crate::block::shapes::footnote_marker_len(&marker) == Some(key.len() + 4)
}

/// Use the next available numbered key when an authored one cannot be kept.
fn fallback_note_key(number: usize, used: &mut Set<String>) -> String {
    let mut candidate = number;
    loop {
        let key = candidate.to_string();
        if used.insert(key.clone()) {
            return key;
        }
        candidate += 1;
    }
}
