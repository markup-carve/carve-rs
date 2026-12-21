//! Narrow, typed table-structure assessment (C2-T-074 and C2-T-075).

use super::table_marks::TableMarks;
use super::{Entry, Error, ParseOptions, RenderOptions, Tree, TreeReadOptions};
use crate::ast::owned::{Attrs, Node, Table, TableCell, TableColumn, TableRow};
use crate::ast::{TableCellAlign, TableColumnResolvedAlign};
use serde::Serialize;

/// The four output formats in the normative table matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum PreservationTarget {
    /// HTML output.
    Html,
    /// Markdown export.
    Markdown,
    /// Plain text export.
    Plain,
    /// ANSI text export.
    Ansi,
}

impl PreservationTarget {
    /// The writer target name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Markdown => "markdown",
            Self::Plain => "plain",
            Self::Ansi => "ansi",
        }
    }
    /// Reads a target name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "html" => Some(Self::Html),
            "markdown" => Some(Self::Markdown),
            "plain" => Some(Self::Plain),
            "ansi" => Some(Self::Ansi),
            _ => None,
        }
    }
}

pub(crate) fn checked_export_options(
    target: PreservationTarget,
    render: &RenderOptions,
    assess_only: bool,
) -> Result<crate::export::ExportOptions, Error> {
    let mut export = crate::export::ExportOptions::from_render(render);
    if !assess_only && target != PreservationTarget::Html {
        crate::export::check_write_options(target.name().parse()?, &mut export)?;
    }
    Ok(export)
}

pub(crate) enum ExportTargetOptions {
    Html,
    Markdown(crate::export::MarkdownExportOptions),
    Plain(crate::export::PlainTextExportOptions),
    Ansi(crate::export::AnsiExportOptions),
}

impl ExportTargetOptions {
    pub(crate) fn from_flat(
        target: PreservationTarget,
        options: &crate::export::ExportOptions,
    ) -> Self {
        match target {
            PreservationTarget::Html => Self::Html,
            PreservationTarget::Markdown => {
                Self::Markdown(crate::export::MarkdownExportOptions::from_flat(options))
            }
            PreservationTarget::Plain => {
                Self::Plain(crate::export::PlainTextExportOptions::from_flat(options))
            }
            PreservationTarget::Ansi => {
                Self::Ansi(crate::export::AnsiExportOptions::from_flat(options))
            }
        }
    }

    pub(crate) fn as_write_options(&self) -> Option<super::WriteTargetOptions<'_>> {
        match self {
            Self::Html => None,
            Self::Markdown(options) => Some(super::WriteTargetOptions::Markdown(options)),
            Self::Plain(options) => Some(super::WriteTargetOptions::Plain(options)),
            Self::Ansi(options) => Some(super::WriteTargetOptions::Ansi(options)),
        }
    }
}

/// One field of the C2-T-074 matrix, in matrix order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TableFeature {
    /// Caption attachment to its table.
    CaptionAssociation,
    /// Short caption content.
    CaptionShort,
    /// Head, body, and foot table groups.
    GroupPartition,
    /// The authored order of rows.
    RowOrder,
    /// Header cell role.
    HeaderRole,
    /// Row and column spans.
    CellSpan,
    /// Authored table attributes.
    Attributes,
    /// Explicit column widths.
    ColumnWidth,
    /// Cell alignment.
    CellAlignment,
    /// Block boundaries inside cells.
    CellBlocks,
    /// Header scope and identifiers.
    HeaderAssociation,
}

impl TableFeature {
    /// The checked fields in matrix order.
    pub const ALL: [Self; 11] = [
        Self::CaptionAssociation,
        Self::CaptionShort,
        Self::GroupPartition,
        Self::RowOrder,
        Self::HeaderRole,
        Self::CellSpan,
        Self::Attributes,
        Self::ColumnWidth,
        Self::CellAlignment,
        Self::CellBlocks,
        Self::HeaderAssociation,
    ];
}

/// A subject this table-only report does not inspect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum UncheckedFeature {
    /// Semantics outside tables.
    NonTableSemantics,
    /// Referenced assets.
    Assets,
    /// Renderer extensions.
    RendererExtensions,
    /// Host-specific processing.
    HostProcessing,
}

/// How a present field degrades.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
#[non_exhaustive]
pub enum TableReason {
    /// The feature is absent from output.
    Omitted,
    /// The structure is reduced in output.
    Flattened,
    /// Preservation depends on the target output.
    Conditional,
}

/// The single diagnostic code of the table matrix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TableDiagnosticCode {
    /// A present table field is degraded.
    TableFieldDegraded,
}

/// One degraded table field at its RFC 6901 pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TablePreservationDiagnostic {
    /// Fixed code for a table field loss.
    pub code: TableDiagnosticCode,
    /// Pointer into the supplied tree.
    pub path: String,
    /// Matrix field.
    pub field: TableFeature,
    /// Target-specific loss kind.
    pub reason: TableReason,
}

/// The assessment a [`TablePreservationReport`] carries (C2-T-074).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[non_exhaustive]
pub enum TableAssessment {
    /// The table structure of contract 2.0, `table-structure-v2`.
    #[serde(rename = "table-structure-v2")]
    TableStructureV2,
}

impl TableAssessment {
    /// The wire name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TableStructureV2 => "table-structure-v2",
        }
    }
}

/// A bounded report. `complete` remains false even with no findings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct TablePreservationReport {
    /// Assessment kind.
    pub assessment: TableAssessment,
    /// Assessed target.
    pub target: PreservationTarget,
    /// True only for full-document assessment; this report never is.
    pub complete: bool,
    /// The fields examined.
    pub checked: Vec<TableFeature>,
    /// The subjects outside the matrix.
    pub unchecked: Vec<UncheckedFeature>,
    /// Bounded details.
    pub diagnostics: Vec<TablePreservationDiagnostic>,
    /// Count of every finding, including omitted details.
    pub total_diagnostics: usize,
    /// Whether details were omitted by the cap.
    pub truncated: bool,
    /// Detail cap.
    pub max_diagnostics: usize,
}

/// Settings for the table assessment.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct TablePreservationOptions<'a> {
    /// Maximum stored details; the total still counts all findings.
    pub max_diagnostics: usize,
    /// Refuse any degraded table field.
    pub strict_preservation: bool,
    /// Declarations for host extension nodes.
    pub read: TreeReadOptions<'a>,
    /// HTML renderer options for the combined call.
    pub html: Option<&'a RenderOptions>,
    /// Export renderer options for the combined call.
    pub export: Option<super::WriteTargetOptions<'a>>,
    /// Parser options when the combined call receives source text.
    pub parse: Option<&'a ParseOptions>,
}

impl Default for TablePreservationOptions<'_> {
    fn default() -> Self {
        Self {
            max_diagnostics: 100,
            strict_preservation: false,
            read: TreeReadOptions::default(),
            html: None,
            export: None,
            parse: None,
        }
    }
}

/// Output and the independent assessment of the same tree.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct TablePreservedOutput {
    /// Losses omitted from the diagnostic list by the target's limit.
    pub suppressed_diagnostics: usize,
    /// The target output.
    pub output: String,
    /// The target renderer's diagnostics.
    pub diagnostics: Vec<Entry>,
    /// The table-only assessment.
    pub preservation: TablePreservationReport,
}

/// Input to the combined table assessment and renderer.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum TableSource<'a> {
    /// Parse source text once.
    Source(super::Input<'a>),
    /// Use an existing typed tree.
    Tree(&'a Tree),
}

impl<'a> From<&'a str> for TableSource<'a> {
    fn from(value: &'a str) -> Self {
        Self::Source(super::Input::Text(value))
    }
}

impl<'a> From<super::Input<'a>> for TableSource<'a> {
    fn from(value: super::Input<'a>) -> Self {
        Self::Source(value)
    }
}

impl<'a> From<&'a Tree> for TableSource<'a> {
    fn from(value: &'a Tree) -> Self {
        Self::Tree(value)
    }
}

/// Assesses every table in a valid typed tree.
///
/// # Errors
/// Refuses an invalid tree or a strict preservation loss.
pub fn assess_table_preservation(
    tree: &Tree,
    target: PreservationTarget,
    options: TablePreservationOptions<'_>,
) -> Result<TablePreservationReport, Error> {
    validate_target_options(target, options)?;
    super::validate_tree(tree, &options.read)?;
    let html_flattens_table = target == PreservationTarget::Html
        && options.html.is_some_and(|html| {
            crate::tables::PROFILES.iter().any(|row| {
                row.name == html.profile.as_str()
                    && (row.denied_block.contains(&"table")
                        || row
                            .allowed_block
                            .is_some_and(|allowed| !allowed.contains(&"table")))
            })
        });
    let mut walk = TableWalker::new(target, options.max_diagnostics, html_flattens_table);
    for (index, node) in tree.document().children.iter().enumerate() {
        walk.visit(node, &format!("/children/{index}"));
    }
    walk.report.truncated = walk.report.total_diagnostics > walk.report.diagnostics.len();
    if options.strict_preservation && walk.report.total_diagnostics > 0 {
        return Err(Error::Preservation {
            report: Box::new(walk.report),
        });
    }
    Ok(walk.report)
}

/// Renders and assesses the same supplied tree.
///
/// # Errors
/// Refuses invalid trees, strict degradation, or a target renderer failure.
pub fn render_with_table_preservation<'a>(
    source: impl Into<TableSource<'a>>,
    target: PreservationTarget,
    options: TablePreservationOptions<'a>,
) -> Result<TablePreservedOutput, Error> {
    super::Carve::default().render_with_table_preservation(source, target, options)
}

impl super::Carve {
    /// Renders and assesses a table with this host's includes and extensions.
    ///
    /// # Errors
    /// As [`render_with_table_preservation`].
    pub fn render_with_table_preservation<'a>(
        &self,
        source: impl Into<TableSource<'a>>,
        target: PreservationTarget,
        options: TablePreservationOptions<'a>,
    ) -> Result<TablePreservedOutput, Error> {
        let default_parse = ParseOptions::default();
        let mut parse_diagnostics = Vec::new();
        let mut suppressed = 0;
        let mut source_text = None;
        let tree = match source.into() {
            TableSource::Source(text) => {
                source_text = match text {
                    super::Input::Text(value) => Some(value),
                    super::Input::Bytes(value) => std::str::from_utf8(value).ok(),
                };
                let parsed =
                    self.parse_with_diagnostics(text, options.parse.unwrap_or(&default_parse))?;
                parse_diagnostics = parsed.diagnostics;
                suppressed = parsed.suppressed_diagnostics;
                std::borrow::Cow::Owned(parsed.tree)
            }
            TableSource::Tree(tree) => std::borrow::Cow::Borrowed(tree),
        };
        let preservation = assess_table_preservation(&tree, target, options)?;
        let default_html = RenderOptions::default();
        let default_export = crate::export::ExportOptions::default();
        let mut written: super::WriterResult = if target == PreservationTarget::Html {
            let rendered = self.render_pipeline(
                tree.into_owned(),
                options.html.unwrap_or(&default_html),
                false,
                source_text,
            )?;
            rendered.into()
        } else if let Some(export) = options.export {
            self.write_to(target.name(), &tree, export)?
        } else {
            self.write_export_flat(target.name(), &tree, &default_export)?
        };
        parse_diagnostics.append(&mut written.diagnostics);
        Ok(TablePreservedOutput {
            output: written.output,
            suppressed_diagnostics: suppressed + written.suppressed_diagnostics,
            diagnostics: parse_diagnostics,
            preservation,
        })
    }
}

fn validate_target_options(
    target: PreservationTarget,
    options: TablePreservationOptions<'_>,
) -> Result<(), Error> {
    let invalid = match target {
        PreservationTarget::Html if options.export.is_some() => Some("export"),
        PreservationTarget::Markdown | PreservationTarget::Plain | PreservationTarget::Ansi
            if options.html.is_some() =>
        {
            Some("html")
        }
        _ => None,
    };
    if let Some(option) = invalid {
        return Err(Error::unread_option(option, "unsupported for this target"));
    }
    Ok(())
}

struct TableWalker {
    target: PreservationTarget,
    html_flattens_table: bool,
    marks: TableMarks,
    report: TablePreservationReport,
    pending: Vec<Vec<TablePreservationDiagnostic>>,
}

impl TableWalker {
    fn new(target: PreservationTarget, max_diagnostics: usize, html_flattens_table: bool) -> Self {
        Self {
            target,
            html_flattens_table,
            marks: TableMarks::empty(),
            pending: vec![Vec::new(); TableFeature::ALL.len()],
            report: TablePreservationReport {
                assessment: TableAssessment::TableStructureV2,
                target,
                complete: false,
                checked: TableFeature::ALL.to_vec(),
                unchecked: vec![
                    UncheckedFeature::NonTableSemantics,
                    UncheckedFeature::Assets,
                    UncheckedFeature::RendererExtensions,
                    UncheckedFeature::HostProcessing,
                ],
                diagnostics: Vec::new(),
                total_diagnostics: 0,
                truncated: false,
                max_diagnostics,
            },
        }
    }

    fn finding(&mut self, path: &str, field: TableFeature, reason: TableReason) {
        self.report.total_diagnostics += 1;
        if let Some(bucket) = TableFeature::ALL
            .iter()
            .position(|item| *item == field)
            .and_then(|index| self.pending.get_mut(index))
            && bucket.len() < self.report.max_diagnostics
        {
            bucket.push(TablePreservationDiagnostic {
                code: TableDiagnosticCode::TableFieldDegraded,
                path: path.into(),
                field,
                reason,
            });
        }
    }

    fn finish_table(&mut self) {
        for bucket in &mut self.pending {
            for finding in bucket.drain(..) {
                if self.report.diagnostics.len() < self.report.max_diagnostics {
                    self.report.diagnostics.push(finding);
                }
            }
        }
    }

    fn visit(&mut self, node: &Node, path: &str) {
        if let Node::Table(table) = node {
            self.assess_table(table, path);
        }
        if let Some(children) = node.children() {
            for (index, child) in children.iter().enumerate() {
                self.visit(child, &format!("{path}/children/{index}"));
            }
        }
        if let Node::Table(table) = node {
            if let Some(caption) = &table.caption {
                self.visit(caption, &format!("{path}/caption"));
            }
            for (index, column) in table.columns.iter().enumerate() {
                self.visit(column, &format!("{path}/columns/{index}"));
            }
        }
        if let Node::BlockExtension(extension) = node {
            for (index, child) in extension.fallback.iter().enumerate() {
                self.visit(child, &format!("{path}/fallback/{index}"));
            }
        }
        self.visit_slots(node, path);
    }

    fn visit_slots(&mut self, node: &Node, path: &str) {
        let slots = match node {
            Node::BlockExtension(extension) => extension.slots.as_ref(),
            Node::InlineExtension(extension) => extension.slots.as_ref(),
            _ => None,
        };
        for slot in slots.into_iter().flatten() {
            let escaped = slot.name.replace('~', "~0").replace('/', "~1");
            for (index, node) in slot.nodes.iter().enumerate() {
                self.visit(node, &format!("{path}/slots/{escaped}/{index}"));
            }
        }
    }

    fn assess_table(&mut self, table: &Table, path: &str) {
        self.marks = TableMarks::of(table);
        if self.html_flattens_table {
            self.finding(path, TableFeature::GroupPartition, TableReason::Flattened);
        }
        if let Some(caption) = &table.caption {
            self.assess_caption(caption, &format!("{path}/caption"));
        }
        if self.target != PreservationTarget::Html {
            self.assess_attrs(table.attrs.as_deref(), path);
        }
        self.assess_groups(table, path);
        for (index, column) in table.columns.iter().enumerate() {
            if let Node::TableColumn(column) = column {
                self.assess_column(column, &format!("{path}/columns/{index}"), index);
            }
        }
        self.finish_table();
    }

    fn assess_caption(&mut self, caption: &Node, path: &str) {
        if self.target != PreservationTarget::Html {
            self.finding(
                path,
                TableFeature::CaptionAssociation,
                TableReason::Flattened,
            );
        }
        if let Node::Caption(caption) = caption
            && caption.short.as_ref().is_some_and(|s| !s.is_empty())
        {
            self.finding(
                &format!("{path}/short"),
                TableFeature::CaptionShort,
                TableReason::Omitted,
            );
        }
    }

    fn assess_column(&mut self, column: &TableColumn, path: &str, index: usize) {
        if self.target != PreservationTarget::Html && column.width.is_some() {
            let reason = if self.target == PreservationTarget::Markdown {
                TableReason::Conditional
            } else {
                TableReason::Omitted
            };
            self.finding(path, TableFeature::ColumnWidth, reason);
        }
        self.assess_column_alignment(path, index);
    }

    /// A column mark the target drops, reported once on the column when one
    /// of its cells has no mark of its own.
    fn assess_column_alignment(&mut self, path: &str, index: usize) {
        let Some(marks) = self.marks.columns.get(index).copied() else {
            return;
        };
        let dropped = self.target != PreservationTarget::Html || self.html_flattens_table;
        if dropped
            && self.target != PreservationTarget::Markdown
            && marks.align_fallback
            && marks
                .align
                .is_some_and(|align| align != TableColumnResolvedAlign::Left)
        {
            self.finding(path, TableFeature::CellAlignment, TableReason::Omitted);
        }
        if dropped && marks.valign_fallback && marks.valign.is_some() {
            self.finding(path, TableFeature::CellAlignment, TableReason::Omitted);
        }
    }

    fn assess_groups(&mut self, table: &Table, path: &str) {
        let groups = table
            .children
            .iter()
            .filter(|group| !matches!(group, Node::Comment(_)))
            .count();
        let mut rows_seen = 0;
        for (index, group) in table.children.iter().enumerate() {
            self.assess_group(
                group,
                &format!("{path}/children/{index}"),
                groups,
                &mut rows_seen,
            );
        }
    }

    fn assess_group(&mut self, group: &Node, path: &str, groups: usize, rows_seen: &mut usize) {
        if matches!(group, Node::Comment(_)) {
            return;
        }
        let Some(rows) = group.children() else { return };
        self.assess_group_partition(group, rows, path, groups);
        for (index, row) in rows.iter().enumerate() {
            let Node::TableRow(row) = row else { continue };
            let first_header = *rows_seen == 0
                && !row.children.is_empty()
                && row
                    .children
                    .iter()
                    .all(|cell| matches!(cell, Node::TableCell(c) if c.header || c.span.is_some()));
            let row_path = format!("{path}/children/{index}");
            self.assess_row(row, &row_path, first_header);
            *rows_seen += 1;
        }
    }

    fn assess_group_partition(&mut self, group: &Node, rows: &[Node], path: &str, groups: usize) {
        let has_rows = rows.iter().any(|row| matches!(row, Node::TableRow(_)));
        if self.target == PreservationTarget::Html && !has_rows {
            self.finding(path, TableFeature::GroupPartition, TableReason::Omitted);
        } else if self.target != PreservationTarget::Html
            && (groups > 1 || !matches!(group, Node::TableBody(_)))
        {
            self.finding(path, TableFeature::GroupPartition, TableReason::Flattened);
        }
    }

    fn assess_row(&mut self, row: &TableRow, path: &str, first_header: bool) {
        if self.target != PreservationTarget::Html {
            self.assess_attrs(row.attrs.as_deref(), path);
        }
        for (index, cell) in row.children.iter().enumerate() {
            if let Node::TableCell(cell) = cell {
                self.assess_cell(
                    cell,
                    &format!("{path}/children/{index}"),
                    first_header,
                    index,
                );
            }
        }
    }

    fn assess_cell(&mut self, cell: &TableCell, path: &str, first_header: bool, index: usize) {
        if self.target == PreservationTarget::Html {
            return;
        }
        if cell.colspan.is_some_and(|n| n > 1) || cell.rowspan.is_some_and(|n| n > 1) {
            self.finding(path, TableFeature::CellSpan, TableReason::Flattened);
        }
        if cell.header && (self.target != PreservationTarget::Markdown || !first_header) {
            let reason = if self.target == PreservationTarget::Markdown {
                TableReason::Conditional
            } else {
                TableReason::Flattened
            };
            self.finding(path, TableFeature::HeaderRole, reason);
        }
        self.assess_cell_alignment(cell, path, index);
        self.assess_attrs(cell.attrs.as_deref(), path);
        if cell.scope.is_some() {
            self.finding(path, TableFeature::HeaderAssociation, TableReason::Omitted);
        }
        if cell.header_ids.as_ref().is_some_and(|ids| !ids.is_empty()) {
            self.finding(path, TableFeature::HeaderAssociation, TableReason::Omitted);
        }
        if cell.children.len() > 1
            || cell
                .children
                .iter()
                .any(|child| !matches!(child, Node::CellParagraph(_)))
        {
            let reason = if self.target == PreservationTarget::Markdown {
                TableReason::Conditional
            } else {
                TableReason::Flattened
            };
            self.finding(path, TableFeature::CellBlocks, reason);
        }
    }

    fn assess_cell_alignment(&mut self, cell: &TableCell, path: &str, index: usize) {
        if let Some(align) = cell.align {
            if self.target == PreservationTarget::Markdown {
                if !self.marks.markdown_keeps(index, align) {
                    self.finding(path, TableFeature::CellAlignment, TableReason::Conditional);
                }
            } else if align != TableCellAlign::Left {
                self.finding(path, TableFeature::CellAlignment, TableReason::Omitted);
            }
        }
        if cell.valign.is_some() {
            self.finding(path, TableFeature::CellAlignment, TableReason::Omitted);
        }
    }

    fn assess_attrs(&mut self, attrs: Option<&Attrs>, path: &str) {
        let Some(attrs) = attrs else { return };
        let reason = if self.target == PreservationTarget::Markdown {
            TableReason::Conditional
        } else {
            TableReason::Omitted
        };
        if attrs.id.is_some() {
            self.finding(
                &format!("{path}/attrs/id"),
                TableFeature::Attributes,
                reason,
            );
        }
        for index in 0..attrs.classes.len() {
            self.finding(
                &format!("{path}/attrs/classes/{index}"),
                TableFeature::Attributes,
                reason,
            );
        }
        for index in 0..attrs.key_values.len() {
            self.finding(
                &format!("{path}/attrs/keyValues/{index}"),
                TableFeature::Attributes,
                reason,
            );
        }
    }
}
