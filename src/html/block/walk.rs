//! The walk over blocks. Each included file nests to the limits of its own (C2-A-171), so what
//! an open block still has to write waits on the heap, not in a stack frame per level.

use super::{Node, Renderer};
use crate::html::table::Cells;

/// What is left of an open block. The last step runs first.
#[derive(Clone, Copy)]
pub(in crate::html) enum Step<'r, 'a> {
    /// Sibling blocks at a depth.
    Blocks(&'r [Node<'a>], usize),
    /// One line at a depth.
    Line(&'static str, usize),
    /// The closing line of a container whose body starts at `body` in the output (C2-H-008).
    Close {
        line: &'static str,
        body: usize,
        depth: usize,
    },
    /// A block that is written but for its long descriptions, and its profile levels.
    Leave { levels: usize, depth: usize },
    /// The rest of the innermost open output.
    Output,
    /// The blocks of a slot from `at` on.
    Body {
        nodes: &'r [Node<'a>],
        at: usize,
        depth: usize,
    },
    PlaceEnd,
    Items(Items<'r, 'a>),
    /// The blocks of a list item behind the one on its marker line.
    ItemRest(&'r [Node<'a>], usize),
    /// An item whose blocks a profile degrades is written.
    Degraded,
    Definitions(&'r [Node<'a>], usize),
    /// The caption of a figure, whose inner block is written.
    FigureCaption(&'r Node<'a>, usize),
    /// The blocks of a figure group, its caption and its closing line.
    Panels(&'r [Node<'a>], usize),
    GroupCaption(&'r Node<'a>, usize),
    GroupEnd { empty: bool, depth: usize },
    /// The include file around an extension whose fallback is written.
    Fallback(Option<&'r str>),
    /// The endnotes behind the blocks of the directive that places them.
    Endnotes(&'r Node<'a>, usize),
    /// The groups of the innermost open table.
    TableBody(usize),
    Groups(&'r [Node<'a>], usize),
    Rows(Cells<'r, 'a>),
    Cells(Cells<'r, 'a>),
    CellBlocks(&'r [Node<'a>], usize),
    CellEnd {
        from: usize,
        depth: usize,
        header: bool,
        started: bool,
    },
    RowEnd,
    TableEnd(usize),
}

/// The items of a list that are not written yet.
#[derive(Clone, Copy)]
pub(in crate::html) struct Items<'r, 'a> {
    pub nodes: &'r [Node<'a>],
    pub depth: usize,
    pub tight: bool,
    pub ordered: bool,
}

impl<'r, 'a> Renderer<'r, 'a> {
    /// Writes one block at `depth` with all it holds.
    pub(in crate::html) fn block(&mut self, n: &'r Node<'a>, depth: usize) {
        let base = self.steps.len();
        self.open_block(n, depth);
        self.drain(base);
    }

    /// Runs the steps above `base`.
    pub(in crate::html) fn drain(&mut self, base: usize) {
        while self.steps.len() > base
            && let Some(step) = self.steps.pop()
        {
            self.step(step);
        }
    }

    /// Runs `step` once the steps above `base` are done.
    pub(in crate::html) fn after(&mut self, base: usize, step: Step<'r, 'a>) {
        if self.steps.len() == base {
            self.step(step);
        } else {
            self.steps.insert(base, step);
        }
    }

    /// Calls `write` for each node. Where one leaves steps, `rest` names those of its siblings.
    pub(in crate::html) fn siblings(
        &mut self,
        mut nodes: &'r [Node<'a>],
        write: impl Fn(&mut Self, &'r Node<'a>),
        rest: impl FnOnce(&'r [Node<'a>]) -> Step<'r, 'a>,
    ) {
        let base = self.steps.len();
        while let Some((n, tail)) = nodes.split_first() {
            nodes = tail;
            write(self, n);
            if self.steps.len() > base {
                if !nodes.is_empty() {
                    self.steps.insert(base, rest(nodes));
                }
                return;
            }
        }
    }

    fn step(&mut self, step: Step<'r, 'a>) {
        match step {
            Step::Blocks(nodes, depth) => self.siblings(
                nodes,
                |r, n| r.open_block(n, depth),
                |rest| Step::Blocks(rest, depth),
            ),
            Step::Line(line, depth) => self.line(depth, line),
            Step::Close { line, body, depth } => {
                // C2-H-008: judged on the output, as a raw block of another format writes nothing.
                if self.out.len() == body {
                    self.blank();
                }
                self.line(depth, line);
            }
            Step::Leave { levels, depth } => {
                self.profile_depth -= levels;
                self.long_descriptions(depth);
            }
            Step::Items(items) => self.items(items),
            Step::ItemRest(nodes, depth) => self.item_rest(nodes, depth),
            Step::Degraded => self.degrading -= 1,
            Step::Definitions(nodes, depth) => self.definitions(nodes, depth),
            Step::Output => self.output_step(),
            Step::Body { nodes, at, depth } => self.slot_body(nodes, at, depth),
            Step::PlaceEnd => self.leave_place(true),
            Step::Fallback(file) => self.fallback_file = file,
            Step::Endnotes(n, depth) => self.placed_endnotes(n, depth),
            step => self.figure_step(step),
        }
    }

    fn figure_step(&mut self, step: Step<'r, 'a>) {
        match step {
            Step::FigureCaption(c, depth) => {
                self.caption_inner = None;
                self.caption(c, CaptionTag::Figure, depth);
            }
            Step::Panels(nodes, depth) => self.panels(nodes, depth),
            Step::GroupCaption(c, depth) => self.caption(c, CaptionTag::Figure, depth),
            Step::GroupEnd { empty, depth } => {
                if empty {
                    self.blank();
                }
                self.line(depth, "</figure>");
            }
            step => self.table_step(step),
        }
    }

    /// C2-H-080: the long descriptions of the images of a block, after it.
    fn long_descriptions(&mut self, depth: usize) {
        while let Some(nodes) = self.long_desc.pop() {
            self.steps.push(Step::Blocks(nodes, depth));
        }
    }
}

/// The element of a caption.
#[derive(Clone, Copy)]
pub(in crate::html) enum CaptionTag {
    Figure,
    Table,
}

impl CaptionTag {
    pub(in crate::html) const fn open(self) -> &'static str {
        match self {
            Self::Figure => "<figcaption>",
            Self::Table => "<caption>",
        }
    }

    pub(in crate::html) const fn close(self) -> &'static str {
        match self {
            Self::Figure => "</figcaption>",
            Self::Table => "</caption>",
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Arena;
    use crate::ast::{
        BlockExtension, BlockQuote, Div, Document, List, ListItem, ListSpacing, Node, Paragraph,
        Table, TableBody, TableCell, TableColumn, TableRow, Text,
    };
    use crate::options::RenderOptions;

    /// Past the cap of the recursive walks, and too many for a stack frame each in 256 KB. The HTML grows with the square.
    const LEVELS: usize = crate::resolve::WALK_CAP + 200;

    fn table<'a>(arena: &'a Arena, children: &'a mut [Node<'a>]) -> Node<'a> {
        let cell = Node::TableCell(arena.alloc(TableCell {
            children,
            ..Default::default()
        }));
        let row = Node::TableRow(arena.alloc(TableRow {
            children: arena.one(cell),
            ..Default::default()
        }));
        let body = Node::TableBody(arena.alloc(TableBody {
            children: arena.one(row),
            ..Default::default()
        }));
        Node::Table(arena.alloc(Table {
            children: arena.one(body),
            columns: arena.one(Node::TableColumn(arena.alloc(TableColumn::default()))),
            ..Default::default()
        }))
    }

    /// Containers of every kind in each other.
    fn chain(arena: &Arena) -> Document<'_> {
        let text = Node::Text(arena.alloc(Text {
            value: "INNERMOST",
            ..Default::default()
        }));
        let mut children = arena.one(Node::Paragraph(arena.alloc(Paragraph {
            children: arena.one(text),
            ..Default::default()
        })));
        for level in 0..LEVELS {
            let node = match level % 5 {
                0 => Node::BlockQuote(arena.alloc(BlockQuote {
                    children,
                    ..Default::default()
                })),
                1 => Node::Div(arena.alloc(Div {
                    children,
                    ..Default::default()
                })),
                2 => Node::BlockExtension(arena.alloc(BlockExtension {
                    fallback: children,
                    ..Default::default()
                })),
                3 => table(arena, children),
                _ => {
                    let item = ListItem {
                        children,
                        ..Default::default()
                    };
                    Node::List(arena.alloc(List {
                        spacing: ListSpacing::Loose,
                        children: arena.one(Node::ListItem(arena.alloc(item))),
                        ..Default::default()
                    }))
                }
            };
            // Every other list stands behind a paragraph.
            children = if level % 10 == 3 {
                let text = Node::Text(arena.alloc(Text {
                    value: "lead",
                    ..Default::default()
                }));
                let lead = Paragraph {
                    children: arena.one(text),
                    ..Default::default()
                };
                arena.fill([Node::Paragraph(arena.alloc(lead)), node].into_iter())
            } else {
                arena.one(node)
            };
        }
        Document {
            children,
            ..Default::default()
        }
    }

    #[test]
    fn a_chain_of_containers_renders_on_a_small_stack() {
        let run = || {
            let arena = Arena::new();
            let html = crate::html::render(&chain(&arena), &RenderOptions::default());
            let count = |tag: &str| html.matches(tag).count();
            (
                count("INNERMOST"),
                count("<blockquote>"),
                count("</blockquote>"),
                count("</div>"),
                count("</td>"),
                count("</li>"),
            )
        };
        let each = LEVELS / 5;
        let thread = std::thread::Builder::new().stack_size(1 << 18).spawn(run);
        assert_eq!(
            thread.ok().and_then(|t| t.join().ok()),
            Some((1, each, each, each, each, each))
        );
    }
}
