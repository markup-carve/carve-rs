//! Tables (C2-H-055 to C2-H-059, C2-H-061, C2-H-152, C2-H-153).

use super::Renderer;
use super::attrs::El;
use super::block::{CaptionTag, Step};
use crate::ast::{Node, Table, TableCell, TableCellScope};
use crate::hash::AddrMap;
use crate::resolve::order::addr;
use crate::resolve::table::layout;

/// The keys that a table in a figure of a renderer leaves out: those of the figure, then the ones never written.
const BARE_KEYS: &[&str] = &[
    "lang",
    "dir",
    "aligns",
    "valigns",
    "widths",
    "header-rows",
    "footer-rows",
    "body-rows",
    "body-header-rows",
    "body-header-cols",
];

/// The table attributes that are read and never written (C2-H-153).
const READ_ONLY_KEYS: &[&str] = BARE_KEYS.split_at(2).1;

/// A table whose closing line is not written yet.
pub(super) struct Open<'r, 'a> {
    table: &'r Table<'a>,
    /// The column of each cell.
    columns: AddrMap<usize, usize>,
}

/// The rows of a group, or the cells of a row, that are not written yet.
#[derive(Clone, Copy)]
pub(in crate::html) struct Cells<'r, 'a> {
    nodes: &'r [Node<'a>],
    head: bool,
    row_heads: Option<i64>,
    depth: usize,
}

fn row_head_column(col: Option<usize>, count: Option<i64>) -> bool {
    col.and_then(|i| i64::try_from(i).ok())
        .zip(count)
        .is_some_and(|(i, n)| i < n)
}

fn table_column<'r, 'a>(
    table: &'r Table<'a>,
    col: Option<usize>,
) -> Option<&'r crate::ast::TableColumn<'a>> {
    match col.and_then(|i| table.columns.get(i)) {
        Some(Node::TableColumn(column)) => Some(column),
        _ => None,
    }
}

impl<'r, 'a> Renderer<'r, 'a> {
    pub(super) fn table(&mut self, n: &'r Node<'a>, depth: usize) {
        let Node::Table(t) = n else { return };
        let mut el = self.el(t.attrs, t.lang, n);
        el.skip_keys = READ_ONLY_KEYS;
        let bare = self.bare_table == Some(addr(n));
        if bare {
            (el.id, el.lang, el.dir) = (None, None, None);
            el.skip_keys = BARE_KEYS;
        }
        let open = format!("<table{}>", el.write(self.filter()));
        self.line(depth, &open);
        self.tables.push(Open {
            table: t,
            columns: AddrMap::default(),
        });
        let base = self.steps.len();
        if let Some(c) = t.caption.as_deref().filter(|_| !bare) {
            self.caption(c, CaptionTag::Table, depth + 1);
        }
        self.after(base, Step::TableBody(depth));
    }

    fn table_body(&mut self, depth: usize) {
        let Some(open) = self.tables.last_mut() else { return };
        let t = open.table;
        open.columns = layout(t).iter().map(|p| (addr(p.node), p.col)).collect();
        self.colgroup(t, depth + 1);
        let base = self.steps.len();
        self.groups(t.children, depth + 1);
        self.after(base, Step::TableEnd(depth));
    }

    pub(super) fn table_step(&mut self, step: Step<'r, 'a>) {
        match step {
            Step::TableBody(depth) => self.table_body(depth),
            Step::Groups(nodes, depth) => self.groups(nodes, depth),
            Step::Rows(rows) => self.rows(rows),
            Step::Cells(cells) => self.cells(cells),
            Step::CellBlocks(nodes, depth) => self.cell_blocks(nodes, depth),
            Step::CellEnd {
                from,
                depth,
                header,
                started,
            } => {
                self.started = started;
                if self.out.len() == from + 1 {
                    self.out.truncate(from);
                } else {
                    self.out.push('\n');
                    for _ in 0..depth {
                        self.out.push_str("  ");
                    }
                }
                self.out.push_str(close_tag(header));
            }
            Step::RowEnd => self.out.push_str("</tr>"),
            Step::TableEnd(depth) => {
                self.tables.pop();
                self.line(depth, "</table>");
            }
            _ => {}
        }
    }

    /// C2-H-152.
    fn colgroup(&mut self, t: &Table, depth: usize) {
        let widths: Vec<Option<f64>> = t
            .columns
            .iter()
            .map(|c| {
                if let Node::TableColumn(c) = c {
                    c.width
                } else {
                    None
                }
            })
            .collect();
        if widths.iter().all(Option::is_none) {
            return;
        }
        self.line(depth, "<colgroup>");
        for w in widths {
            match w {
                Some(w) => self.line(
                    depth + 1,
                    &format!("<col style=\"width: {}%;\">", percent(w)),
                ),
                None => self.line(depth + 1, "<col>"),
            }
        }
        self.line(depth, "</colgroup>");
    }

    fn groups(&mut self, nodes: &'r [Node<'a>], depth: usize) {
        self.siblings(
            nodes,
            |r, g| r.group(g, depth),
            |rest| Step::Groups(rest, depth),
        );
    }

    fn group(&mut self, g: &'r Node<'a>, depth: usize) {
        let (open, close, nodes, row_heads): (_, _, &'r [Node<'a>], _) = match g {
            Node::TableHead(x) => ("<thead", "</thead>", x.children, None),
            Node::TableBody(x) => ("<tbody", "</tbody>", x.children, x.row_head_columns),
            Node::TableFoot(x) => ("<tfoot", "</tfoot>", x.children, None),
            _ => return,
        };
        if !nodes.iter().any(|r| matches!(r, Node::TableRow(_))) {
            return;
        }
        let el = self.el(g.attrs(), None, g);
        let f = self.filter();
        self.line_with(depth, |_, out| {
            out.push_str(open);
            el.write_into(f, out);
            out.push('>');
            true
        });
        let base = self.steps.len();
        self.rows(Cells {
            nodes,
            head: matches!(g, Node::TableHead(_)),
            row_heads,
            depth: depth + 1,
        });
        self.after(base, Step::Line(close, depth));
    }

    fn rows(&mut self, rows: Cells<'r, 'a>) {
        self.siblings(
            rows.nodes,
            |r, row| r.row(row, rows),
            |nodes| Step::Rows(Cells { nodes, ..rows }),
        );
    }

    fn row(&mut self, n: &'r Node<'a>, place: Cells<'r, 'a>) {
        let Node::TableRow(row) = n else { return };
        let el = self.el(row.attrs, row.lang, n);
        let f = self.filter();
        self.line_with(place.depth, |_, out| {
            out.push_str("<tr");
            el.write_into(f, out);
            out.push('>');
            true
        });
        let base = self.steps.len();
        self.cells(Cells {
            nodes: row.children,
            ..place
        });
        self.after(base, Step::RowEnd);
    }

    fn cells(&mut self, cells: Cells<'r, 'a>) {
        self.siblings(
            cells.nodes,
            |r, c| r.cell(c, cells),
            |nodes| Step::Cells(Cells { nodes, ..cells }),
        );
    }

    /// C2-H-056 to C2-H-058.
    fn cell(&mut self, c: &'r Node<'a>, place: Cells<'r, 'a>) {
        let Node::TableCell(x) = c else { return };
        if x.span.is_some() {
            return;
        }
        let Some(open) = self.tables.last() else { return };
        let col = open.columns.get(&addr(c)).copied();
        let column = table_column(open.table, col);
        let mut el = El::new(x.attrs, x.lang);
        el.dir = x.dir;
        el.skip_keys = &["rowspan", "colspan"];
        if let Some(v) = x.rowspan.filter(|v| *v > 1) {
            el.structural.push(("rowspan", Some(v.to_string().into())));
        }
        if let Some(v) = x.colspan.filter(|v| *v > 1) {
            el.structural.push(("colspan", Some(v.to_string().into())));
        }
        let header = x.header || row_head_column(col, place.row_heads);
        let scope = x.scope.map(TableCellScope::as_str).or_else(|| {
            header.then_some(if place.head {
                "col"
            } else {
                "row"
            })
        });
        if let Some(s) = scope {
            el.structural.push(("scope", Some(s.into())));
        }
        if let Some(ids) = &x.header_ids {
            el.structural.push(("headers", Some(ids.join(" ").into())));
        }
        let align = x
            .align
            .map(super::super::ast::TableCellAlign::as_str)
            .or_else(|| {
                column
                    .and_then(|c| c.resolved_align)
                    .map(super::super::ast::TableColumnResolvedAlign::as_str)
            });
        if let Some(a) = align {
            el.style_after.push(format!("text-align: {a};"));
        }
        let valign = x
            .valign
            .map(super::super::ast::TableCellValign::as_str)
            .or_else(|| {
                column
                    .and_then(|c| c.resolved_valign)
                    .map(super::super::ast::TableColumnResolvedValign::as_str)
            });
        if let Some(v) = valign {
            el.style_after.push(format!("vertical-align: {v};"));
        }
        let mut out = std::mem::take(&mut self.out);
        out.push_str(if header { "<th" } else { "<td" });
        el.write_into(self.filter(), &mut out);
        out.push('>');
        self.out = out;
        self.cell_content(x, place.depth, header);
    }

    /// The content of a cell behind its opening tag. What takes lines of its own is left as steps.
    fn cell_content(&mut self, x: &'r TableCell<'a>, depth: usize, header: bool) {
        let mut out = std::mem::take(&mut self.out);
        let rest = if let [Node::CellParagraph(p)] = &*x.children {
            self.leaf_into(p.children, &mut out);
            &[]
        } else {
            self.cell_first(x.children, &mut out)
        };
        self.out = out;
        if rest.is_empty() {
            self.out.push_str(close_tag(header));
            return;
        }
        self.steps.push(Step::CellEnd {
            from: self.out.len(),
            depth,
            header,
            started: std::mem::replace(&mut self.started, false),
        });
        self.out.push('\n');
        self.steps.push(Step::CellBlocks(rest, depth + 1));
    }

    fn cell_first(&mut self, children: &'r [Node<'a>], out: &mut String) -> &'r [Node<'a>] {
        let Some(first) = children.first() else {
            return children;
        };
        match first {
            p @ Node::Paragraph(_) if crate::resolve::order::caption_of(p).is_none() => {
                out.push_str(&self.cell_paragraph(p));
            }
            Node::Include(i) if i.caption.is_none() => {
                self.report_include(i);
                out.push_str("<p>");
                out.push_str(&super::esc::text_str(&super::block::include_text(i)));
                out.push_str("</p>");
            }
            _ => return children,
        }
        children.get(1..).unwrap_or_default()
    }

    fn cell_paragraph(&mut self, node: &'r Node<'a>) -> String {
        let html = self.paragraph(node, false).unwrap_or_default();
        if html.is_empty() || html.starts_with("<p") {
            html
        } else {
            format!("<p>{html}</p>")
        }
    }

    fn cell_blocks(&mut self, nodes: &'r [Node<'a>], depth: usize) {
        self.siblings(
            nodes,
            |r, c| r.cell_block(c, depth),
            |rest| Step::CellBlocks(rest, depth),
        );
    }

    fn cell_block(&mut self, c: &'r Node<'a>, depth: usize) {
        match c {
            Node::CellParagraph(p) => {
                let s = self.leaf(p.children);
                self.line(depth, &s);
            }
            p @ Node::Paragraph(_) if crate::resolve::order::caption_of(p).is_none() => {
                let html = self.cell_paragraph(p);
                if !html.is_empty() {
                    self.line(depth, &html);
                }
            }
            other => self.open_block(other, depth),
        }
    }
}

const fn close_tag(header: bool) -> &'static str {
    if header { "</th>" } else { "</td>" }
}

/// A width as a percentage without trailing zeros (C2-H-152).
pub(crate) fn percent(w: f64) -> String {
    (w * 100.0).to_string()
}
