//! `tableChart` (C2-X-091): a document transform (C2-X-053) that draws a chart from a pipe table.

use super::{Bundle, DiagramBuilder, DiagramRequest, core_fallback, declaration, fenced};
use crate::api::extension::places::{InPlace, PlaceRenderer, Places, slot};
use crate::api::extension::{CoreReport, EngineTransform, engine_transform};
use crate::api::{
    Attribute, Channel, DocumentTransform, Element, Error, Extension, Output, RenderContext, Tree,
};
use crate::ast::{self, Node, owned};
use crate::html::{NodeOrigin, blocks_text, esc};
use crate::resolve::plain::{generated_smart, text_of_with_style};
use std::fmt::Write as _;
use std::sync::Arc;

const NAME: &str = "carve.tableChart";
const KEY: &str = "chart";
const TABLE: &str = "table";
const CHART_TYPES: [&str; 3] = ["bar", "line", "pie"];

/// Where the table of a [`table_chart`] stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChartTable {
    /// Below the chart.
    #[default]
    Visible,
    /// In a collapsed `<details>` below the chart, which `static` mode writes open.
    Details,
}

/// The options of [`table_chart`].
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct TableChartOptions {
    /// Draws the chart in `static` mode from its Chart.js JSON (C2-X-052); without it that mode
    /// writes the table alone.
    pub build: Option<DiagramBuilder>,
    /// Where the table stands.
    pub table: ChartTable,
    /// The `<summary>` of [`ChartTable::Details`]; default `Data table`.
    pub summary: Option<String>,
}

struct Transform;

impl DocumentTransform for Transform {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        let top = view.top.clone();
        let mut doc = view.into_document();
        draw(&mut doc);
        Ok(Tree::lazy_view(doc, top))
    }
}

impl EngineTransform for Transform {}

/// Puts a chart node in the place of each table that asks for one.
fn draw(doc: &mut owned::Document) {
    let mut drawn = false;
    for node in &mut doc.children {
        drawn |= draw_below(node, false, 0);
    }
    if drawn {
        let declared = [declaration(NAME, &[TABLE])];
        doc.extensions = super::declarations::merge(&declared, doc.extensions.as_deref());
    }
}

/// Whether a table at or below `node` became a chart node. A direct child of a figure group is a
/// `panel`, whose letter belongs to the table.
fn draw_below(node: &mut owned::Node, panel: bool, depth: usize) -> bool {
    use owned::Node;
    if depth > crate::resolve::WALK_CAP || matches!(node, Node::SnippetDefinition(_)) {
        return false;
    }
    if !panel && is_chart(node) {
        chart_node(node);
        return true;
    }
    let group = matches!(node, Node::FigureGroup(_));
    let mut drawn = false;
    let mut visit = |child: &mut Node| drawn |= draw_below(child, group, depth + 1);
    let slots = match node {
        Node::BlockExtension(ext) => {
            ext.children.iter_mut().for_each(&mut visit);
            ext.slots.as_mut()
        }
        Node::InlineExtension(ext) => {
            ext.children.iter_mut().for_each(&mut visit);
            ext.slots.as_mut()
        }
        _ => {
            node.for_each_child_mut(&mut visit);
            None
        }
    };
    for slot in slots.into_iter().flat_map(owned::ExtensionSlots::iter_mut) {
        slot.nodes.iter_mut().for_each(&mut visit);
    }
    drawn
}

fn is_chart(node: &owned::Node) -> bool {
    matches!(node, owned::Node::Table(table) if table.attrs.as_ref().is_some_and(|attrs| {
        attrs.key_values.iter().any(|(key, _)| key.eq_ignore_ascii_case(KEY))
    }))
}

/// Puts the chart node in the place of the table, which moves into its slot.
fn chart_node(node: &mut owned::Node) {
    let mut fallback: owned::Children = std::iter::once(node.clone()).collect();
    core_fallback::lower(&mut fallback);
    let extension = owned::BlockExtension {
        name: NAME.into(),
        version: "1".into(),
        pos: node.pos().cloned(),
        fallback,
        ..Default::default()
    };
    let table = std::mem::replace(node, owned::Node::BlockExtension(Box::new(extension)));
    if let owned::Node::BlockExtension(extension) = node {
        extension.slots = Some([(TABLE, vec![table])].into_iter().collect());
    }
}

/// Why a table stays a table: the way from the table to the node that breaks a condition.
struct Refusal {
    at: Vec<usize>,
    reason: String,
}

impl Refusal {
    fn table(reason: impl Into<String>) -> Self {
        Self {
            at: Vec::new(),
            reason: reason.into(),
        }
    }

    fn row(row: &Row<'_, '_>, reason: impl Into<String>) -> Self {
        Self {
            at: vec![row.group, row.at],
            reason: reason.into(),
        }
    }

    /// `row` and `column` count from 0 and are named from 1.
    fn cell(row: &Row<'_, '_>, column: usize, reason: &str) -> Self {
        let reason = format!("row {}, column {} {reason}", row.number, column + 1);
        Self {
            at: vec![row.group, row.at, column],
            reason,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Head,
    Body,
    Foot,
}

struct Row<'n, 'a> {
    part: Part,
    /// The place of its group in the table, and its own in the group.
    group: usize,
    at: usize,
    /// Its number in the table, from 1.
    number: usize,
    cells: &'n [Node<'a>],
}

fn rows<'n, 'a>(table: &'n ast::Table<'a>) -> Vec<Row<'n, 'a>> {
    let mut rows = Vec::new();
    for (group, node) in table.children.iter().enumerate() {
        let part = match node {
            Node::TableHead(_) => Part::Head,
            Node::TableBody(_) => Part::Body,
            Node::TableFoot(_) => Part::Foot,
            _ => continue,
        };
        for (at, row) in node.children().into_iter().flatten().enumerate() {
            if let Node::TableRow(row) = row {
                // `body-header-rows` makes header rows that stand in a body.
                let is_header = |cell: &Node| matches!(cell, Node::TableCell(cell) if cell.header);
                let part = match part {
                    Part::Body if row.children.iter().all(is_header) => Part::Head,
                    part => part,
                };
                rows.push(Row {
                    part,
                    group,
                    at,
                    number: rows.len() + 1,
                    cells: row.children,
                });
            }
        }
    }
    rows
}

/// What a chart is drawn from.
struct Data<'n, 'a> {
    kind: &'static str,
    header: &'n [Node<'a>],
    body: Vec<Row<'n, 'a>>,
}

impl<'n, 'a> Data<'n, 'a> {
    fn of(table: &'n ast::Table<'a>) -> Result<Self, Refusal> {
        let pairs = table.attrs.map_or(&[][..], |attrs| attrs.key_values);
        let value = pairs.iter().find(|(key, _)| key.eq_ignore_ascii_case(KEY));
        let kind = CHART_TYPES
            .into_iter()
            .find(|kind| value.is_some_and(|(_, value)| value == kind))
            .ok_or_else(|| {
                let types = CHART_TYPES.join(", ");
                Refusal::table(format!("the chart type is not one of {types}"))
            })?;
        let mut rows = rows(table);
        find_cell(&rows, |_, _, cell| {
            is_merged(cell).then_some("is a merged cell")
        })?;
        let header = header(kind, &rows)?;
        find_cell(&rows, |row, column, cell| match (row.part, column) {
            (Part::Foot, _) | (Part::Head, 0) => None,
            (Part::Body, 1..) => bad_value(cell),
            _ => name(cell)
                .trim()
                .is_empty()
                .then_some("has no text for the chart"),
        })?;
        rows.retain(|row| row.part == Part::Body);
        Ok(Self {
            kind,
            header,
            body: rows,
        })
    }

    /// The Chart.js configuration. Text enters it as string values only, never as a key.
    fn json(&self) -> String {
        let mut out = format!(r#"{{"type":"{}","data":{{"labels":["#, self.kind);
        let comma = |at: usize| if at > 0 { "," } else { "" };
        for (at, cell) in self
            .body
            .iter()
            .filter_map(|row| row.cells.first())
            .enumerate()
        {
            out.push_str(comma(at));
            json_string(&name(cell), &mut out);
        }
        out.push_str(r#"],"datasets":["#);
        for (column, cell) in self.header.iter().enumerate().skip(1) {
            out.push_str(comma(column - 1));
            out.push_str(r#"{"label":"#);
            json_string(&name(cell), &mut out);
            out.push_str(r#","data":["#);
            let cells = self.body.iter().filter_map(|row| row.cells.get(column));
            for (at, cell) in cells.enumerate() {
                out.push_str(comma(at));
                bare_text(cell.children().unwrap_or_default(), &mut out);
            }
            out.push_str("]}");
        }
        out.push_str("]}}");
        out
    }
}

/// The cells of the one header row, where the rows have the shape of a chart.
fn header<'n, 'a>(kind: &str, rows: &[Row<'n, 'a>]) -> Result<&'n [Node<'a>], Refusal> {
    let mut heads = rows.iter().filter(|row| row.part == Part::Head);
    let Some(header) = heads.next() else {
        return Err(Refusal::table("the table has no header row"));
    };
    if let Some(more) = heads.next() {
        let reason = "the table has more than one header row";
        return Err(Refusal::row(more, reason));
    }
    let width = header.cells.len();
    if width < 2 {
        return Err(Refusal::row(header, "the table has no data column"));
    }
    if kind == "pie" && width > 2 {
        let reason = "is a second data column of a pie chart";
        return Err(Refusal::cell(header, 2, reason));
    }
    let mut body = rows.iter().filter(|row| row.part == Part::Body).peekable();
    if body.peek().is_none() {
        return Err(Refusal::table("the table has no data row"));
    }
    if let Some(row) = body.find(|row| row.cells.len() != width) {
        let reason = format!(
            "row {} has another number of cells than the header row",
            row.number
        );
        return Err(Refusal::row(row, reason));
    }
    Ok(header.cells)
}

/// Refuses the first cell for which `test` gives a reason.
fn find_cell<'n, 'a>(
    rows: &[Row<'n, 'a>],
    test: impl Fn(&Row<'n, 'a>, usize, &Node<'a>) -> Option<&'static str>,
) -> Result<(), Refusal> {
    for row in rows {
        for (column, cell) in row.cells.iter().enumerate() {
            if let Some(reason) = test(row, column, cell) {
                return Err(Refusal::cell(row, column, reason));
            }
        }
    }
    Ok(())
}

fn is_merged(cell: &Node<'_>) -> bool {
    let is_wide = |span: Option<i64>| span.is_some_and(|span| span > 1);
    matches!(cell, Node::TableCell(cell)
        if cell.span.is_some() || is_wide(cell.colspan) || is_wide(cell.rowspan))
}

/// The plain text of a cell without the controls the table does not show either (C2-H-172).
fn name(cell: &Node<'_>) -> String {
    let blocks = cell.children().unwrap_or_default().iter();
    let texts: Vec<String> = blocks
        .map(|block| match block {
            Node::CellParagraph(p) => text_of_with_style(p.children, None, generated_smart()),
            _ => blocks_text(std::slice::from_ref(block)),
        })
        .collect();
    texts.join(" ").replace(esc::bidi, "")
}

fn bad_value(cell: &Node<'_>) -> Option<&'static str> {
    let mut value = String::new();
    let is_text = bare_text(cell.children().unwrap_or_default(), &mut value);
    match (is_text, value.as_str()) {
        (true, "") => Some("is empty"),
        (true, value) if is_plain_number(value) => None,
        _ => Some("is not a plain number"),
    }
}

/// Appends the text of the blocks of a cell; false where it holds more than text, such as a
/// deletion, which would make the value a guess. Under `roundtrip` a snippet use stands in a span.
fn bare_text(nodes: &[Node<'_>], out: &mut String) -> bool {
    nodes.iter().all(|node| match node {
        Node::Text(text) => {
            out.push_str(text.value);
            true
        }
        Node::CellParagraph(paragraph) => bare_text(paragraph.children, out),
        Node::Span(span) if span.attrs.is_none() && is_snippet_use(node) => {
            bare_text(span.children, out)
        }
        _ => false,
    })
}

fn is_snippet_use(node: &Node<'_>) -> bool {
    let at = node.payload_addr();
    crate::snippet::expand::with_side(|side| {
        side.is_some_and(|side| side.carriers.contains_key(&at))
    })
}

/// The JSON number grammar without an exponent, so the authored digits are copied as they are.
fn is_plain_number(value: &str) -> bool {
    let is_digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let value = value.strip_prefix('-').unwrap_or(value);
    let (whole, fraction) = value
        .split_once('.')
        .map_or((value, None), |(whole, fraction)| (whole, Some(fraction)));
    is_digits(whole) && (whole == "0" || !whole.starts_with('0')) && fraction.is_none_or(is_digits)
}

/// Appends a JSON string that escapes only what the clause names; a general writer escapes U+007F
/// or U+2028 too.
fn json_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            '\0'..='\u{1f}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
}

struct Chart {
    options: Arc<TableChartOptions>,
    /// The function of `static` mode, the channel this renderer then has.
    build: Option<DiagramBuilder>,
}

/// One chart that is written.
struct Figure<'s, 'n, 'a> {
    places: &'s Places<'n, 'a>,
    origin: &'s NodeOrigin<'s, 's>,
    cx: &'s RenderContext<'s>,
    table: &'n ast::Table<'a>,
}

impl<'n, 'a> Figure<'_, 'n, 'a> {
    fn line(&self, deeper: usize) -> Output {
        Output::text(format!("\n{}", "  ".repeat(self.cx.block_depth() + deeper)))
    }

    /// The attributes of an element in the order the core writes them; `pos` gives its source line.
    fn attributes(
        &self,
        attrs: &ast::Attrs<'_>,
        (lang, dir): (Option<&str>, Option<&str>),
        pos: Option<ast::Pos>,
    ) -> Vec<Attribute> {
        let mut element = ast::BlockExtension {
            attrs: Some(attrs),
            lang,
            dir,
            pos,
            ..Default::default()
        };
        let element = Node::BlockExtension(&mut element);
        self.cx.attributes(&self.origin.node(&element))
    }

    /// C2-H-062: the figure takes the id, the language and the direction of the table.
    fn attrs(&self) -> Vec<Attribute> {
        let table = self.table;
        let pairs = table.attrs.map_or(&[][..], |attrs| attrs.key_values);
        let is_kept =
            |key: &str| key.eq_ignore_ascii_case("lang") || key.eq_ignore_ascii_case("dir");
        let keys: Vec<_> = pairs
            .iter()
            .copied()
            .filter(|(key, _)| is_kept(key))
            .collect();
        let attrs = ast::Attrs {
            id: table.attrs.and_then(|attrs| attrs.id),
            classes: &["chart-figure"],
            key_values: &keys,
        };
        self.attributes(&attrs, (table.lang, table.dir), table.pos)
    }

    fn caption(&self) -> &'n [Node<'a>] {
        let caption = self.table.caption.as_deref();
        caption.and_then(Node::children).unwrap_or_default()
    }

    fn marker(&self, drawing: Output) -> Output {
        let texts: Vec<String> = self
            .caption()
            .iter()
            .filter_map(|block| match block {
                Node::Paragraph(p) => Some(&*p.children),
                Node::Heading(h) => Some(&*h.children),
                _ => None,
            })
            .map(|inlines| text_of_with_style(inlines, None, generated_smart()))
            .collect();
        let text = texts.join(" ");
        let label = match text.trim() {
            "" => "chart",
            text => text,
        };
        let attrs = ast::Attrs {
            id: None,
            classes: &["chart"],
            key_values: &[("role", "img"), ("aria-label", label)],
        };
        Element::new("div")
            .with_attributes(self.attributes(&attrs, (None, None), None))
            .with_child(drawing)
            .into()
    }

    /// C2-H-065: one paragraph is written bare, as in the caption of a table.
    fn caption_lines(&self) -> Vec<Output> {
        if self.table.caption.is_none() {
            return Vec::new();
        }
        let body = match self.caption() {
            [Node::Paragraph(p)]
                if p.caption.is_none() && p.attrs.is_none() && p.lang.is_none() =>
            {
                vec![self.places.inlines(p.children)]
            }
            blocks => vec![
                Output::text("\n"),
                self.places.blocks(blocks, Some(self.cx.block_depth() + 2)),
                self.line(1),
            ],
        };
        let caption = Element::new("figcaption").with_children(body);
        vec![self.line(1), caption.into()]
    }

    fn table_lines(
        &self,
        table: &'n Node<'a>,
        options: &TableChartOptions,
        open: bool,
    ) -> Vec<Output> {
        let depth = self.cx.block_depth();
        if options.table == ChartTable::Visible {
            return vec![Output::text("\n"), self.places.bare_table(table, depth + 1)];
        }
        let mut details = Element::new("details");
        if open {
            details = details.with_flag("open");
        }
        let summary = options.summary.as_deref().unwrap_or("Data table");
        let details = details.with_children([
            self.line(2),
            Element::new("summary")
                .with_child(Output::text(summary))
                .into(),
            Output::text("\n"),
            self.places.bare_table(table, depth + 2),
            self.line(1),
        ]);
        vec![self.line(1), details.into()]
    }
}

impl PlaceRenderer for Chart {
    fn render<'n, 'a>(
        &self,
        node: &'n Node<'a>,
        origin: &NodeOrigin<'_, '_>,
        places: &Places<'n, 'a>,
        cx: &RenderContext<'_>,
    ) -> Result<Output, Error> {
        let held = slot(node, TABLE).and_then(<[_]>::first);
        let Some(held @ Node::Table(table)) = held else {
            return Err(Error::option("renderer", format!("{NAME} holds one table")));
        };
        // Not checked in the transform: a later one may change the table, and a note without a use
        // is not written.
        let json = match Data::of(table) {
            Ok(data) => data.json(),
            Err(refusal) => {
                let report = CoreReport {
                    slot: TABLE,
                    steps: std::iter::once(0).chain(refusal.at).collect(),
                    message: format!("{NAME} kept the table without a chart: {}", refusal.reason),
                };
                let table = std::slice::from_ref(held);
                return Ok(places.reported(table, cx.block_depth(), report));
            }
        };
        let drawing = match &self.build {
            Some(build) => Output::raw(build.call(&DiagramRequest { source: &json })?),
            None => fenced::json_script(&json),
        };
        let figure = Figure {
            places,
            origin,
            cx,
            table,
        };
        let mut children = figure.caption_lines();
        children.extend([figure.line(1), figure.marker(drawing)]);
        children.extend(figure.table_lines(held, &self.options, self.build.is_some()));
        children.push(figure.line(0));
        Ok(Element::new("figure")
            .with_attributes(figure.attrs())
            .with_children(children)
            .into())
    }
}

/// Draws a chart from each pipe table with the attribute `chart=bar`, `chart=line` or `chart=pie`,
/// for a client library or through `options.build` in `static` mode; the table stays below it.
#[must_use]
pub fn table_chart(options: TableChartOptions) -> Bundle {
    let options = Arc::new(options);
    let chart = |build| {
        Box::new(InPlace(Chart {
            options: options.clone(),
            build,
        }))
    };
    let mut extension = Extension {
        // C2-X-086: the JSON script and the build output are raw output, as for the `chart` fence.
        trusted_raw: true,
        declaration: declaration(NAME, &[TABLE]),
        renderers: vec![(Channel::Interactive, chart(None))],
        transform: Some(engine_transform(Box::new(Transform))),
    };
    if let Some(build) = &options.build {
        let renderer = chart(Some(build.clone()));
        extension.renderers.push((Channel::BuildTime, renderer));
    }
    Bundle {
        extensions: vec![extension],
        host: super::HostFields::default(),
        matchers: Vec::new(),
    }
}
