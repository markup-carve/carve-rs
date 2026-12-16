//! The leaf nodes of the tree builder: code, comments, definitions,
//! includes and line blocks.

use super::{Builder, delimited};
use crate::ast::{self, Node, owned::Attrs};
use crate::block::events::{LeafKind, LineBlockEntry};
use crate::chars::fold_label;
use crate::inline::{ContentKind, Piece};

impl<'a> Builder<'_, 'a> {
    pub(super) fn other_leaf(
        &self,
        kind: LeafKind,
        attrs: Option<Attrs>,
        lang: Option<&'a str>,
        pos: Option<ast::Pos>,
        start: usize,
        end: usize,
    ) -> Node<'a> {
        match kind {
            LeafKind::Code { value, info } => self.code_leaf(&value, *info, attrs, lang, pos),
            LeafKind::Comment { block, value } => self.comment_leaf(block, &value, attrs, lang, pos),
            LeafKind::Thematic => Node::ThematicBreak(self.arena.alloc(ast::ThematicBreak {
                attrs: self.at(attrs),
                lang,
                pos,
                ..Default::default()
            })),
            LeafKind::Table(data) => self.table(*data, attrs, lang, start, end),
            LeafKind::LinkDef { label, href, title } => {
                Node::LinkReferenceDefinition(self.arena.alloc(ast::LinkReferenceDefinition {
                    key: self.s(&fold_label(&label)),
                    namespace: "link",
                    href: self.s(&href),
                    tooltip: self.os(title.as_deref()),
                    attrs: self.at(attrs),
                    lang,
                    pos,
                    ..Default::default()
                }))
            }
            LeafKind::AbbrDef { key, expansion } => {
                Node::AbbreviationDef(self.arena.alloc(ast::AbbreviationDef {
                    key: self.s(&key),
                    expansion: self.s(&expansion),
                    namespace: "abbr",
                    attrs: self.at(attrs),
                    lang,
                    pos,
                    ..Default::default()
                }))
            }
            LeafKind::Frontmatter { format, value } => {
                Node::Frontmatter(self.arena.alloc(ast::Frontmatter {
                    format: self.s(&format),
                    value: self.s(&value),
                    attrs: self.at(attrs),
                    lang,
                    pos,
                    ..Default::default()
                }))
            }
            LeafKind::Include {
                path,
                section,
                options,
                invalid,
            } => {
                let options = (!options.is_empty())
                    .then(|| self.arena.json(serde_json::Value::Object(options)));
                Node::Include(self.arena.alloc(ast::Include {
                    path: self.s(&path),
                    section: self.os(section.as_deref()),
                    options,
                    invalid: (!invalid.is_empty()).then(|| self.arena.strs(&invalid)),
                    attrs: self.at(attrs),
                    lang,
                    pos,
                    ..Default::default()
                }))
            }
            LeafKind::SnippetUse { name } => {
                let _ = (attrs, lang);
                self.arena.note_snippet_use();
                Node::SnippetUse(self.arena.alloc(ast::SnippetUse {
                    name: self.s(&name),
                    mode: ast::SnippetUseMode::Block,
                    pos,
                    ..Default::default()
                }))
            }
            LeafKind::LineBlock { entries } => self.line_block_leaf(entries, attrs, lang, pos),
            LeafKind::Paragraph { .. }
            | LeafKind::Heading { .. }
            | LeafKind::Term { .. }
            | LeafKind::Caption { .. }
            | LeafKind::SnippetDef { .. }
            | LeafKind::LeafExtension { .. } => {
                Node::ThematicBreak(self.arena.alloc(ast::ThematicBreak::default()))
            }
        }
    }

    fn comment_leaf(
        &self,
        block: bool,
        value: &str,
        attrs: Option<Attrs>,
        lang: Option<&'a str>,
        pos: Option<ast::Pos>,
    ) -> Node<'a> {
        let form = if block {
            ast::CommentForm::Block
        } else {
            ast::CommentForm::Line
        };
        Node::Comment(self.arena.alloc(ast::Comment {
            form,
            value: self.s(value),
            attrs: self.at(attrs),
            lang,
            pos,
            ..Default::default()
        }))
    }

    fn line_block_leaf(
        &self,
        entries: Vec<LineBlockEntry>,
        attrs: Option<Attrs>,
        lang: Option<&'a str>,
        pos: Option<ast::Pos>,
    ) -> Node<'a> {
        let children = self
            .arena
            .fill(entries.into_iter().map(|entry| match entry {
                LineBlockEntry::Line { piece, comments } => self.line_with_comments(piece, comments),
                LineBlockEntry::BlockComment { start, end, value } => {
                    Node::Comment(self.arena.alloc(ast::Comment {
                        form: ast::CommentForm::Block,
                        value: self.s(&value),
                        pos: Some(self.pos(start, end)),
                        ..Default::default()
                    }))
                }
            }));
        Node::LineBlock(self.arena.alloc(ast::LineBlock {
            children,
            attrs: self.at(attrs),
            lang,
            pos,
            ..Default::default()
        }))
    }

    fn code_leaf(
        &self,
        value: &str,
        info: crate::block::shapes::FenceInfo,
        attrs: Option<Attrs>,
        lang: Option<&'a str>,
        pos: Option<ast::Pos>,
    ) -> Node<'a> {
        if let Some(format) = info.raw {
            return Node::RawBlock(self.arena.alloc(ast::RawBlock {
                format: self.s(&format),
                value: self.s(value),
                attrs: self.at(attrs),
                lang,
                pos,
                ..Default::default()
            }));
        }
        if let Some(sep) = delimited::separator(info.language.as_deref(), attrs.as_ref()) {
            return self.delimited_table(value, sep, attrs, lang, pos, info.info_start);
        }
        let title = info.title.map(|(s, e)| {
            let raw = self.src.slice(s, e);
            let value = crate::block::include::unescape(raw);
            self.arena.one(Node::Text(self.arena.alloc(ast::Text {
                value: self.arena.str(&value),
                pos: (value == raw).then(|| self.src.pos(s, e)),
                ..Default::default()
            })))
        });
        Node::CodeBlock(self.arena.alloc(ast::CodeBlock {
            value: self.s(value),
            syntax: self.os(info.language.as_deref()),
            title,
            group_label: self.os(info.label.as_deref()),
            attrs: self.at(attrs),
            lang,
            pos,
            ..Default::default()
        }))
    }

    fn line(&self, p: Piece) -> Node<'a> {
        // C2-A-158: a line with no children has no source character and no `pos`.
        if p.start == p.end {
            return Node::Line(self.arena.alloc(ast::Line::default()));
        }
        let children = self.inline(ContentKind::LineBlockLine, &[p]);
        let pos = (!children.is_empty()).then(|| self.pos(p.start, p.end));
        Node::Line(self.arena.alloc(ast::Line {
            children,
            pos,
            ..Default::default()
        }))
    }

    fn line_with_comments(&self, piece: Piece, comments: Vec<(usize, usize, String)>) -> Node<'a> {
        if comments.is_empty() {
            return self.line(piece);
        }
        let mut children = self
            .inline(ContentKind::LineBlockLine, &[piece])
            .iter_mut()
            .map(|node| {
                std::mem::replace(
                    node,
                    Node::ThematicBreak(self.arena.alloc(ast::ThematicBreak::default())),
                )
            })
            .collect::<Vec<_>>();
        let last = comments.last().map_or(piece.end, |(_, end, _)| *end);
        for (start, end, value) in comments {
            children.push(Node::Comment(self.arena.alloc(ast::Comment {
                form: ast::CommentForm::Line,
                value: self.s(&value),
                pos: Some(self.pos(start, end)),
                ..Default::default()
            })));
        }
        Node::Line(self.arena.alloc(ast::Line {
            children: self.arena.fill(children.into_iter()),
            pos: Some(self.pos(piece.start, last)),
            ..Default::default()
        }))
    }
}
