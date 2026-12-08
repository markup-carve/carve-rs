//! The canonical writer of `writer.md`: a tree, and optionally the sidecar
//! that was returned with it, as Carve source (C2-W-001). Blocks that a blank
//! line separates are written and tested on their own; a group is parsed again
//! and written again until it reads back as its blocks (C2-W-089).
//!
//! This engine places every opener found by a repair round of C2-W-088, with
//! the work limit of C2-W-133; the bytes are those the clauses define (C2-W-010).

use crate::ast::NodeKind;
use crate::write::node::kind;
mod attrs;
mod backtick_kind;
mod blocks;
mod captions;
mod carets;
mod check;
mod controls;
mod counter;
mod extension;
mod facts;
pub(crate) use facts::locate_wraps;
mod flatten;
mod inline;
mod kinds;
mod leaf;
mod markers;
mod memo;
pub(crate) mod node;
mod pairs;
mod reference_href;
mod scope;
mod spans;
mod stage_b;
pub(crate) use spans::{RowSlot, table_slots};
mod state;
mod table;
mod trim;
mod typed;
mod width_data;

pub(crate) use blocks::include_spelling;
pub(crate) use extension::div_record;
pub(crate) use table::display_width;

/// The visible Carve spelling of an inline attribute run, for export fallbacks.
pub(crate) fn visible_attributes(node: &serde_json::Value) -> String {
    attrs::plain_block(V::from(node))
}

use crate::api::{Entry, Range};
use crate::hash::{AddrMap, AddrSet};
use crate::shared_value::Value as Imp;
use crate::view::{Arr, V};
use check::{Check, Chunk, compare_blocks, escape_at, escape_openers, exhausted};
use node::{N, children, has, id, span, text};
use serde_json::Value;
use state::{GroupCertificate, Writer, lose};
use std::collections::HashSet;
use typed::report_nested_empty_captions;
pub(crate) use typed::{write_owned_normalized, write_owned_view};

pub(crate) use scope::{Definition, SourceScope};

/// How one write runs.
#[derive(Debug, Clone, Default)]
pub struct Settings {
    /// C2-W-068.
    pub align_tables: bool,
    /// The standard extensions the write enables, by name.
    pub extensions: Vec<String>,
    /// The sidecar facts; `None` writes the defaults of C2-W-083 (C2-W-102, C2-W-127).
    pub layout: Option<Vec<facts::Entry>>,
    /// The source of the tree, for C2-W-144; `None` for a supplied tree.
    pub source: Option<String>,
    /// What the document around a nested write defines, in place of its definitions.
    pub scope: Option<SourceScope>,
    /// C2-W-088, C2-W-127: the source only the authored-block fallback reads, where `source` is withheld.
    pub fallback_source: Option<String>,
    /// The paths of the record carry the offset of a lost text value behind [`TEXT_AT`], for
    /// [`Coalesced::remap`]; only the write of joined texts asks for it and takes it out.
    pub text_at: bool,
    /// The tree was just parsed from the source by `format`, so its resolved hrefs are current.
    pub parsed_source: bool,
}

/// Separates the offset of a lost text value from its path while joined texts are mapped back.
const TEXT_AT: char = '\u{0}';

impl Settings {
    /// The facts of a sidecar JSON value (C2-L-009).
    #[must_use]
    pub fn with_layout(mut self, layout: Option<&Value>) -> Self {
        self.layout = layout.map(|l| facts::from_layout(V::Json(l)));
        // C2-L-056: a base64 source holds bytes, not the text the positions count.
        self.source = layout
            .filter(|l| l.get("encoding").and_then(Value::as_str) != Some("base64"))
            .and_then(|l| l.get("source"))
            .and_then(Value::as_str)
            .map(str::to_string);
        self
    }
}

/// C2-W-134: the codes that a call returning only source cannot hide.
#[must_use]
pub fn has_loss(entries: &[Entry]) -> bool {
    entries.iter().any(|e| {
        matches!(
            e.code.as_str(),
            "writer-refused" | "structure-unspellable" | "field-unspellable"
        )
    })
}

/// The canonical source of `src`: parsed, its facts read from the source unless
/// `normalize` (C2-W-127), and written. Returns the source and the writer's record.
#[must_use]
pub fn format_tree(doc: &Value, src: Option<&str>, settings: &Settings) -> (String, Vec<Entry>) {
    let pool = typed_arena::Arena::new();
    format_view(V::Json(doc), &pool, src, settings)
}

/// [`format_tree`] of a view; `pool` holds the nodes the writer makes and outlives the tree.
pub(crate) fn format_view<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    src: Option<&str>,
    settings: &Settings,
) -> (String, Vec<Entry>) {
    let mut settings = settings.clone();
    if let Some(src) = src {
        settings.layout = Some(facts::from_source(doc, src));
        if settings.source.is_none() && settings.fallback_source.is_none() {
            settings.fallback_source = Some(src.to_string());
        }
    }
    write_trimmed(doc, pool, &settings, src.map(str::len), None)
}

/// The nodes the writer makes while it writes a tree (C2-W-089 stand-ins).
pub(crate) type Pool = typed_arena::Arena<Value>;

/// `format` of a body with every default, or `None` where the writer reports a loss.
pub(crate) fn format_plain(body: &str) -> Option<String> {
    let doc = parse_plain(body)?;
    let (out, losses) = format_tree(&doc, Some(body), &Settings::default());
    (!has_loss(&losses)).then_some(out)
}

/// [`format_plain`] inside `scope`: an escape, a term or a shortcut reference
/// in `body` is read as it reads there.
pub(crate) fn format_in_scope(body: &str, scope: &SourceScope) -> Option<String> {
    if scope.is_empty() {
        return format_plain(body);
    }
    let doc = parse_in_scope(body, scope)?;
    let (out, losses) = format_tree(&doc, Some(body), &scope.settings());
    (!has_loss(&losses)).then_some(out)
}

/// [`parse_plain`] of a part of a document that defines `scope`.
pub(crate) fn parse_in_scope(body: &str, scope: &SourceScope) -> Option<Value> {
    if scope.is_empty() {
        return parse_plain(body);
    }
    crate::tree_value_in_context(body, &scope.link_keys, &scope.abbreviations)
}

pub(crate) fn parse_plain(body: &str) -> Option<Value> {
    crate::api::writer::tree_value(&crate::tree_json(body, &crate::Options::default())).ok()
}

#[cfg(test)]
thread_local! {
    static REPAIR_PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PAIR_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static WRITTEN_BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PROBE_SORTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static INLINE_BUFFERS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static READ_CHARS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod verbatim_pass_settlement_test {
    use super::*;

    #[test]
    fn cc_2323_ends_after_one_kind_round_when_verbatim_refs_read_back()
    -> Result<(), Box<dyn std::error::Error>> {
        for lines in [113, 455, 910, 7281] {
            let source = "[a *[a][]*[x]: /u\n".repeat(lines);
            let before = REPAIR_PARSES.with(std::cell::Cell::get);
            let result = crate::api::Carve::new()
                .format_with_diagnostics(&source, &crate::api::FormatOptions::default())?;
            let comparisons = REPAIR_PARSES.with(std::cell::Cell::get) - before;
            assert!(
                result
                    .diagnostics
                    .iter()
                    .all(|loss| loss.code != "writer-refused")
            );
            // C2-W-088 checks the bare, bulk, and reported-opener candidates.
            assert_eq!(
                comparisons,
                3,
                "{} bytes: bounded Stage B comparisons",
                source.len()
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod probe_bracket_chain_test {
    #[test]
    fn preserves_long_escaped_bracket_content() -> Result<(), Box<dyn std::error::Error>> {
        let line = "\\[^[\\`[`[[^]\\[]][]\\[\n";
        for count in [390, 1560] {
            let source = line.repeat(count);
            let result = crate::api::Carve::new()
                .format_with_diagnostics(&source, &crate::api::FormatOptions::default())?;
            assert_eq!(
                result.output,
                format!(
                    "{}{}",
                    line.repeat(count - 1),
                    line.strip_suffix("\\[\n").unwrap_or(line)
                ) + "[\n"
            );
            assert!(
                result.diagnostics.is_empty(),
                "{count} lines: {:?}",
                result.diagnostics
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod nested_inline_write_test {
    use super::*;

    /// The inline buffers one write of a paragraph of `depth` nested superscripts makes.
    fn buffers(depth: usize) -> usize {
        let src = format!("{}a{}\n", "{^".repeat(depth), "^}".repeat(depth));
        let arena = crate::Arena::for_input(&src);
        let doc =
            crate::parse_resolved_in(&src, &crate::Options::default(), &arena).unwrap_or_default();
        let pool = Pool::new();
        let mut w = Writer::new(&pool, false);
        let before = INLINE_BUFFERS.with(std::cell::Cell::get);
        blocks::write_blocks(&mut w, children(V::Doc(&doc)), "", 0, false);
        assert_eq!(w.lines, [src.trim_end()]);
        INLINE_BUFFERS.with(std::cell::Cell::get) - before
    }

    #[test]
    fn nested_marks_write_into_one_buffer() {
        assert_eq!(buffers(1), buffers(200));
    }
}

#[cfg(test)]
mod prune_candidates_test {
    use super::*;

    #[test]
    fn a_brace_before_a_bare_pair_opener_is_no_candidate() {
        // carve-rs#4660: `{*` would read as a braced opener and take the strong's mark.
        assert_eq!(format_plain("\\{*x* a\n"), Some("\\{*x* a\n".into()));
        assert_eq!(format_plain("\\{/x/ a\n"), Some("\\{/x/ a\n".into()));
        // Stage B removes an escape when the resulting source reads back as the same tree.
        assert_eq!(format_plain("\\{*x a\n"), Some("{*x a\n".into()));
    }
}

#[cfg(test)]
mod probe_sort_test {
    use super::PROBE_SORTED;

    /// The escape offsets a probe sorts for nested links (carve-js#5262).
    fn sorted(n: usize) -> usize {
        let src = format!("{}^*[*x](u){}\n", "^*[*[[*".repeat(n), "^]]](u)".repeat(n));
        let before = PROBE_SORTED.with(std::cell::Cell::get);
        let written = crate::api::Carve::new()
            .format_with_diagnostics(src.as_str(), &crate::api::FormatOptions::default());
        assert!(written.is_ok_and(|w| w.diagnostics.is_empty()));
        PROBE_SORTED.with(std::cell::Cell::get) - before
    }

    #[test]
    fn probe_escapes_sort_once_per_node_and_round() {
        let (small, large) = (sorted(300), sorted(1200));
        assert!(
            large <= small * 5,
            "n = 300 sorts {small} offsets, n = 1200 {large}"
        );
    }
}

#[cfg(test)]
mod nested_write_test {
    use super::WRITTEN_BLOCKS;

    /// The top-level blocks every write of a format with `carve.tabs` takes,
    /// nested source-body writes included.
    fn blocks_written(groups: usize) -> usize {
        let unit = |k: usize| {
            format!(
                ":::: tabs\n::: tab \"T0\"\nsee [x{k}][r{k}]\n:::\n\n::: tab \"T1\"\nb\n:::\n::::\n\n[r{k}]: http://x/{k}\n"
            )
        };
        let src: String = (0..groups).map(unit).collect::<Vec<_>>().join("\n");
        let opts = crate::api::FormatOptions {
            extensions: vec!["carve.tabs".into()],
            ..crate::api::FormatOptions::default()
        };
        let before = WRITTEN_BLOCKS.with(std::cell::Cell::get);
        let output = crate::api::Carve::new()
            .format_with_diagnostics(src.as_str(), &opts)
            .map_or_else(|e| e.to_string(), |w| w.output);
        assert_eq!(output, src);
        WRITTEN_BLOCKS.with(std::cell::Cell::get) - before
    }

    #[test]
    fn source_bodies_do_not_copy_every_definition() {
        let (small, large) = (blocks_written(8), blocks_written(32));
        assert!(
            large <= small * 5,
            "8 groups write {small} blocks, 32 groups {large}"
        );
    }
}

#[cfg(test)]
mod group_reads_test {
    use super::*;
    use std::fmt::Write as _;

    /// The characters the read-back parses of `fmt` take on `n` paragraphs of `shape`.
    fn read_chars(shape: &str, n: usize) -> (usize, usize) {
        let mut src = String::new();
        for i in 0..n {
            let _ = write!(src, "{shape} w{i}\n\n");
        }
        let arena = crate::Arena::for_input(&src);
        let doc =
            crate::parse_resolved_in(&src, &crate::Options::default(), &arena).unwrap_or_default();
        let pool = Pool::new();
        let before = READ_CHARS.with(std::cell::Cell::get);
        let (out, losses) = format_view(V::Doc(&doc), &pool, Some(&src), &Settings::default());
        assert!(!out.is_empty() && losses.is_empty());
        (READ_CHARS.with(std::cell::Cell::get) - before, src.len())
    }

    /// carve-rs#4779, carve-rs#4780: a text the rounds of a group wrote before is not parsed again, and the
    /// parses grow with the page.
    #[test]
    fn rounds_read_a_written_text_once() {
        // Each text read once is about 5 and 2.2 times the page; reading the repeats again took 8.4 and 2.9.
        for (shape, tenths) in [(r"x{#a\_--}", 60), (r"{_=\._}", 25)] {
            let (small, small_src) = read_chars(shape, 64);
            let (large, large_src) = read_chars(shape, 256);
            assert!(
                large * 10 <= tenths * large_src,
                "{shape}: {large} characters read for {large_src}"
            );
            assert!(
                large * small_src <= small * large_src * 11 / 10,
                "{shape}: {small} then {large}"
            );
        }
    }
}

#[cfg(test)]
mod first_write_test {
    use super::*;
    use std::fmt::Write as _;

    /// The output of `fmt` on `n` paragraphs of `shape` and the characters its read-back parses take.
    fn format_page(shape: &str, n: usize) -> (String, usize, usize) {
        let mut src = String::new();
        for i in 0..n {
            let _ = write!(src, "{shape} w{i}\n\n");
        }
        let arena = crate::Arena::for_input(&src);
        let doc =
            crate::parse_resolved_in(&src, &crate::Options::default(), &arena).unwrap_or_default();
        let pool = Pool::new();
        let before = READ_CHARS.with(std::cell::Cell::get);
        let (out, losses) = format_view(V::Doc(&doc), &pool, Some(&src), &Settings::default());
        assert!(losses.is_empty());
        (
            out,
            READ_CHARS.with(std::cell::Cell::get) - before,
            src.len(),
        )
    }

    /// Stage B spends the bare and verification reads, with linear total work.
    #[test]
    fn case_backslashes_have_linear_readback_work() {
        for shape in [
            r"x{#a\_--}",
            r"{_\=._}",
            r"See \[foo[https://e.com/?q=\](uri)](https://e.com/x) and \[x [a\]b](u) with *em* text.",
        ] {
            let (out, small, small_src) = format_page(shape, 64);
            assert!(out.starts_with(&format!("{shape} w0\n")), "{shape}: {out}");
            let (_, large, large_src) = format_page(shape, 256);
            assert!(
                large * 10 <= 22 * large_src,
                "{shape}: {large} characters read for {large_src}"
            );
            assert!(
                large * small_src <= small * large_src * 11 / 10,
                "{shape}: {small} then {large}"
            );
        }
    }
}

#[cfg(test)]
mod plain_table_certificate_test {
    use super::*;

    fn format_typed(src: &str) -> String {
        let arena = crate::Arena::for_input(src);
        let doc =
            crate::parse_resolved_in(src, &crate::Options::default(), &arena).unwrap_or_default();
        let pool = Pool::new();
        let (out, losses) = format_view(V::Doc(&doc), &pool, Some(src), &Settings::default());
        assert_eq!(losses.len(), 0);
        out
    }

    #[test]
    fn ordinary_rows_need_no_repair_parse() {
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let pairs_before = PAIR_SCANS.with(std::cell::Cell::get);
        let output = format_typed("|alpha|beta|\n|7|x|\n");
        assert_eq!(output, "| alpha | beta |\n| 7 | x |\n");
        assert_eq!(REPAIR_PARSES.with(std::cell::Cell::get) - before, 0);
        assert_eq!(PAIR_SCANS.with(std::cell::Cell::get) - pairs_before, 0);
    }

    #[test]
    fn marked_cells_keep_the_repair_parse() {
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let output = format_typed("|*alpha*|beta|\n");
        assert_eq!(output, "| *alpha* | beta |\n");
        assert!(REPAIR_PARSES.with(std::cell::Cell::get) > before);
    }

    #[test]
    fn explicit_empty_text_keeps_the_repair_parse() {
        use crate::ast::{
            CellParagraph, Document, Node, Table, TableBody, TableCell, TableColumn, TableRow, Text,
        };

        let arena = crate::Arena::new();
        let text = Node::Text(arena.alloc(Text::default()));
        let paragraph = Node::CellParagraph(arena.alloc(CellParagraph {
            children: arena.one(text),
            ..CellParagraph::default()
        }));
        let cell = Node::TableCell(arena.alloc(TableCell {
            children: arena.one(paragraph),
            ..TableCell::default()
        }));
        let row = Node::TableRow(arena.alloc(TableRow {
            children: arena.one(cell),
            ..TableRow::default()
        }));
        let body = Node::TableBody(arena.alloc(TableBody {
            children: arena.one(row),
            ..TableBody::default()
        }));
        let table = Node::Table(arena.alloc(Table {
            children: arena.one(body),
            columns: arena.one(Node::TableColumn(arena.alloc(TableColumn::default()))),
            ..Table::default()
        }));
        let doc = Document {
            ast_version: "3.0",
            children: arena.one(table),
            ..Document::default()
        };
        let pool = Pool::new();
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let _ = format_view(V::Doc(&doc), &pool, None, &Settings::default());
        assert!(REPAIR_PARSES.with(std::cell::Cell::get) > before);
    }

    #[test]
    fn zero_cell_row_keeps_its_closing_pipe() {
        let mut doc = parse_plain("||\n").unwrap_or_default();
        if let Some(row_children) = doc.pointer_mut("/children/0/children/0/children/0/children") {
            *row_children = serde_json::json!([]);
        }
        let (out, losses) = write_value(&doc, &Settings::default());
        assert_eq!(out, "||\n");
        assert!(losses.iter().any(|e| e.code == "structure-unspellable"));
    }
}

#[cfg(test)]
mod batched_repair_test {
    use super::*;

    #[test]
    fn djot_reference_lines_take_bounded_readbacks() -> Result<(), Box<dyn std::error::Error>> {
        use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

        for lines in [400, 800] {
            let source = "[a [a][][x]: /u\n".repeat(lines);
            let before = REPAIR_PARSES.with(std::cell::Cell::get);
            Carve::new().import_from(
                &source,
                ImportFormat::Djot,
                &ImportOptions::default(),
                &LossOptions::default(),
            )?;
            let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
            assert!(parses < 80, "{lines} lines took {parses} readbacks");
        }
        Ok(())
    }

    #[test]
    fn dense_superscripts_need_only_a_few_rounds() -> Result<(), Box<dyn std::error::Error>> {
        let mut de = serde_json::Deserializer::from_str(include_str!(
            "../../spec-conformance/clause-cases.json"
        ));
        de.disable_recursion_limit();
        let cases: Value = serde::Deserialize::deserialize(&mut de)?;
        let case = cases
            .get("cases")
            .and_then(Value::as_array)
            .and_then(|cases| {
                cases
                    .iter()
                    .find(|c| c.get("id").and_then(Value::as_str) == Some("CC-1566"))
            })
            .ok_or("CC-1566")?;
        let source = case.get("input").and_then(Value::as_str).ok_or("source")?;
        let expected = case
            .get("expected")
            .and_then(|value| value.get("carve"))
            .and_then(Value::as_str)
            .ok_or("output")?;
        let tree = parse_plain(source).ok_or("parsed source")?;
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let (output, losses) = format_tree(&tree, Some(source), &Settings::default());
        let rounds = REPAIR_PARSES.with(std::cell::Cell::get) - before;
        assert_eq!(output, expected);
        assert!(losses.is_empty());
        // This paragraph nests to the inline depth cap. Its repair rounds may
        // follow that depth, but no longer one round per escaped byte.
        assert!(rounds <= 200, "{rounds} read-back parses for one paragraph");
        Ok(())
    }

    #[test]
    fn alike_superscript_units_share_their_probes() -> Result<(), Box<dyn std::error::Error>> {
        // carve-rs#4849: each unit probed its own copy of the same inlines, about 45 parses per unit.
        let src = format!("{}\n", "{^\\{^^} ".repeat(128));
        let tree = parse_plain(&src).ok_or("parsed source")?;
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let (output, losses) = format_tree(&tree, Some(&src), &Settings::default());
        let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
        assert!(losses.is_empty());
        assert!(parses < 200, "{parses} read-back parses for 128 units");
        let again = parse_plain(&output).ok_or("parsed output")?;
        assert!(node::trees_equal(V::Json(&tree), V::Json(&again)));
        Ok(())
    }

    #[test]
    fn nested_links_take_a_few_repair_parses() -> Result<(), Box<dyn std::error::Error>> {
        // carve#6411: the probe rounds escape by kind (C2-W-088), not one escape per parse.
        for n in [146, 584] {
            let src = format!("{}^*[*x](u){}\n", "^*[*[[*".repeat(n), "^]]](u)".repeat(n));
            let tree = parse_plain(&src).ok_or("parsed source")?;
            let before = REPAIR_PARSES.with(std::cell::Cell::get);
            let (output, losses) = format_tree(&tree, Some(&src), &Settings::default());
            let rounds = REPAIR_PARSES.with(std::cell::Cell::get) - before;
            assert!(losses.is_empty());
            assert!(rounds < 20, "{rounds} read-back parses at n = {n}");
            let again = parse_plain(&output).ok_or("parsed output")?;
            assert_eq!(
                format_tree(&again, Some(&output), &Settings::default()).0,
                output
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod nested_span_import_cost_test {
    use super::READ_CHARS;
    use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

    fn read_chars(depth: usize) -> Result<usize, Box<dyn std::error::Error>> {
        let html = format!("<p>{}</p>\n", "<span title=\"a\nb\">[ ".repeat(depth));
        let before = READ_CHARS.with(std::cell::Cell::get);
        let result = Carve::new().import_from(
            &html,
            ImportFormat::Html,
            &ImportOptions::default(),
            &LossOptions::default(),
        )?;
        assert!(!result.source.is_empty());
        assert!(
            !result
                .diagnostics
                .iter()
                .any(|d| d.code == "writer-refused")
        );
        Ok(READ_CHARS.with(std::cell::Cell::get) - before)
    }

    #[test]
    fn one_lone_bracket_per_nested_span_reads_linearly() -> Result<(), Box<dyn std::error::Error>> {
        let (small, large) = (read_chars(25)?, read_chars(100)?);
        let capped = read_chars(200)?;
        assert!(
            large <= small * 5,
            "25 spans read {small} chars, 100 read {large}"
        );
        assert!(
            capped <= small * 8,
            "25 spans read {small} chars, 200 read {capped}"
        );
        Ok(())
    }
}

#[cfg(test)]
mod capped_run_test {
    use super::*;
    use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

    /// carve#6474: `n` brackets, a link and a pipe, a line break, `| x |` and `n` brackets more.
    fn brackets(n: usize) -> String {
        let run = "[".repeat(n);
        format!("{run}x [[t](/v)]|\n| x |{run}a\n")
    }

    fn import(
        src: &str,
        format: ImportFormat,
    ) -> Result<(String, usize, usize), Box<dyn std::error::Error>> {
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let out = Carve::new().import_from(
            src,
            format,
            &ImportOptions::default(),
            &LossOptions::default(),
        )?;
        let parses = REPAIR_PARSES.with(std::cell::Cell::get) - before;
        Ok((out.source, out.diagnostics.len(), parses))
    }

    #[test]
    fn bracket_runs_past_the_depth_cap_take_a_few_rounds() -> Result<(), Box<dyn std::error::Error>>
    {
        for format in [ImportFormat::Markdown, ImportFormat::Djot] {
            assert_eq!(import(&brackets(8), format)?.0, brackets(8));
            for n in [400, 1600] {
                let (source, losses, parses) = import(&brackets(n), format)?;
                assert_eq!(losses, 0);
                assert!(parses < 40, "{parses} read-back parses at n = {n}");
                // The run keeps its first bracket and those from the depth cap on escaped, as one round each did.
                let first = source.lines().next().unwrap_or("");
                assert!(first.starts_with("\\[["));
                assert!(first.ends_with("x \\[[t](/v)]|"));
            }
            let (source, losses, _) = import(&brackets(4000), format)?;
            assert_eq!(losses, 0);
            assert!(source.contains("[t](/v)]|"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod chain_batch_test {
    use super::*;
    use crate::api::{Carve, ImportFormat, ImportOptions, LossOptions};

    /// carve-rs#5047: a bracket run and `lines` reference-like lines, imported from Markdown.
    fn import(lines: usize) -> Result<(String, usize), Box<dyn std::error::Error>> {
        let src = format!("{}{}", "[".repeat(400), "[a *[a][]*[x]: /u\n".repeat(lines));
        let before = REPAIR_PARSES.with(std::cell::Cell::get);
        let out = Carve::new().import_from(
            &src,
            ImportFormat::Markdown,
            &ImportOptions::default(),
            &LossOptions::default(),
        )?;
        assert!(out.diagnostics.is_empty());
        Ok((
            out.source,
            REPAIR_PARSES.with(std::cell::Cell::get) - before,
        ))
    }

    #[test]
    fn repeating_escape_chains_take_fewer_parses_than_lines()
    -> Result<(), Box<dyn std::error::Error>> {
        for lines in [100, 200] {
            let (source, parses) = import(lines)?;
            // Each line still escapes its opening bracket and its slash, one round each before the batch.
            assert_eq!(source.matches("\\[a /").count(), lines);
            assert!(
                parses < lines,
                "{parses} read-back parses for {lines} lines"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod capped_probe_test {
    use super::*;

    /// carve-rs#4719: a probe reads nested content apart from the constructs around it. Read from the top, the
    /// content past the depth cap would nest again, and each level would be probed over the whole content.
    #[test]
    fn probes_of_content_past_the_cap_read_it_at_its_depth() {
        let u = |t: &str, n: usize| t.repeat(n);
        let source = format!(
            "{}[[[]]](){}{}{}{}%x ^[\n%a \\] b^^]\\]\n",
            u("{^", 24),
            u("{^", 192),
            u("^}", 21),
            u("{^", 378),
            u("^}", 276)
        );
        let tree = parse_plain(&source).unwrap_or_default();
        let before = READ_CHARS.with(std::cell::Cell::get);
        let (output, losses) = format_tree(&tree, Some(&source), &Settings::default());
        let read = READ_CHARS.with(std::cell::Cell::get) - before;
        assert!(losses.is_empty() && !output.is_empty());
        assert!(
            read <= 60 * source.len(),
            "{read} characters read back for {} written",
            source.len()
        );
    }
}

#[cfg(test)]
mod escape_prune_test {
    use super::*;

    /// The characters the read-back parses of one `format` of `unit` repeated `n` times read.
    fn read_chars(unit: &str, written: &str, n: usize) -> usize {
        let source = unit.repeat(n);
        let tree = parse_plain(&source).unwrap_or_default();
        let before = READ_CHARS.with(std::cell::Cell::get);
        let (output, losses) = format_tree(&tree, Some(&source), &Settings::default());
        assert_eq!(output, written.repeat(n));
        assert_eq!(losses.len(), 0);
        READ_CHARS.with(std::cell::Cell::get) - before
    }

    fn assert_linear(unit: &str, written: &str) {
        let (small, large) = (
            read_chars(unit, written, 16),
            read_chars(unit, written, 128),
        );
        assert!(
            large <= small * 12,
            "16 units read {small} characters, 128 units {large}"
        );
    }

    #[test]
    fn list_items_with_kept_escapes_read_linearly() {
        assert_linear("* * * {\\{#i}\n* * * # h\n", "* * * {\\{#i}\n* * * = h\n");
    }

    #[test]
    fn paragraph_lines_with_kept_escapes_read_linearly() {
        assert_linear("w {\\{#i}\n", "w {\\{#i}\n");
    }
}

/// The whole-tree checks the writer makes on a supplied JSON tree, read in one walk: each tree
/// walk of a large import misses the cache throughout.
#[allow(clippy::struct_excessive_bools)] // one flag per check
#[derive(Clone, Copy)]
pub(crate) struct JsonFacts {
    /// [`has_attribute_lines`]
    attribute_lines: bool,
    /// [`has_adjacent_plain_text`]
    adjacent_plain_text: bool,
    /// A text value ends in a space or tab, as in `trim::has_spaced_text`.
    spaced_text: bool,
    /// [`pairs::json_has_mark_text`]
    mark_text: bool,
    /// A table cell spans more than one row or column, as in `spans::json_has_counts`.
    counts: bool,
    /// A link's first child is a text starting with a caret: a superset of [`check::holds_caret_link`].
    caret_link: bool,
    /// A table cell has a `span` field.
    span_marks: bool,
    /// A caption or a table cell holds blocks that source cannot hold ([`flatten::is_block_slot`]).
    block_slots: bool,
    /// A node [`markers::report`] reads: a caption, a definition term or description.
    marker_nodes: bool,
    /// [`json_estimate`]
    estimate: usize,
    /// The count of each [`COUNTED`] node type, for the GFM import assessments (carve#7059).
    nodes: [u32; COUNTED.len()],
}

/// The node types whose count the GFM import assessments compare.
const COUNTED: [NodeKind; 21] = [
    NodeKind::Admonition,
    NodeKind::BlockQuote,
    NodeKind::Code,
    NodeKind::CodeBlock,
    NodeKind::Delete,
    NodeKind::Div,
    NodeKind::Emphasis,
    NodeKind::Footnote,
    NodeKind::FootnoteRef,
    NodeKind::Frontmatter,
    NodeKind::HardBreak,
    NodeKind::Heading,
    NodeKind::Image,
    NodeKind::Link,
    NodeKind::List,
    NodeKind::Math,
    NodeKind::RawBlock,
    NodeKind::RawInline,
    NodeKind::Strong,
    NodeKind::Table,
    NodeKind::ThematicBreak,
];

/// The index of `kind` in [`COUNTED`].
fn counted_at(kind: NodeKind) -> Option<usize> {
    COUNTED.iter().position(|&counted| counted == kind)
}

impl JsonFacts {
    fn of(doc: &Value) -> Self {
        let mut facts = Self::of_parts();
        facts.estimate = facts.visit(doc);
        facts
    }

    fn visit(&mut self, value: &Value) -> usize {
        match value {
            Value::String(s) => s.len().saturating_mul(2).saturating_add(2),
            Value::Array(items) => {
                if !self.adjacent_plain_text {
                    self.adjacent_plain_text =
                        items.windows(2).any(|pair| pair.iter().all(is_plain_text));
                }
                items
                    .iter()
                    .fold(2, |sum: usize, item| sum.saturating_add(self.visit(item)))
            }
            Value::Object(map) => {
                self.read(V::Json(value));
                map.values()
                    .fold(2, |sum: usize, item| sum.saturating_add(self.visit(item)))
            }
            _ => 2,
        }
    }

    /// [`JsonFacts::of`] in one pass without recursion, `None` where a path of `doc` holds more than `limit`
    /// nodes of the kinds `nests` counts as nesting blocks or inlines.
    pub(crate) fn checked(
        doc: &Imp,
        limit: usize,
        nests: impl Fn(&str) -> (bool, bool),
    ) -> Option<Self> {
        let mut facts = Self::of_parts();
        let mut pending = vec![(doc, 0usize, 0usize)];
        while let Some((value, blocks, inlines)) = pending.pop() {
            facts.estimate = facts.estimate.saturating_add(match value {
                Imp::String(s) => s.len().saturating_mul(2).saturating_add(2),
                _ => 2,
            });
            match value {
                Imp::Array(items) => {
                    if !facts.adjacent_plain_text {
                        facts.adjacent_plain_text = items
                            .windows(2)
                            .any(|pair| pair.iter().all(is_plain_imp_text));
                    }
                    pending.extend(items.iter().rev().map(|v| (v, blocks, inlines)));
                }
                Imp::Object(map) => {
                    let (block, inline) = nests(facts.read(V::Imp(value)));
                    let blocks = blocks + usize::from(block);
                    let inlines = inlines + usize::from(inline);
                    if blocks > limit || inlines > limit {
                        return None;
                    }
                    pending.extend(map.values().rev().map(|v| (v, blocks, inlines)));
                }
                _ => {}
            }
        }
        Some(facts)
    }

    const fn of_parts() -> Self {
        Self {
            attribute_lines: false,
            adjacent_plain_text: false,
            spaced_text: false,
            mark_text: false,
            counts: false,
            caret_link: false,
            span_marks: false,
            block_slots: false,
            marker_nodes: false,
            estimate: 0,
            nodes: [0; COUNTED.len()],
        }
    }

    /// The facts of the importer's own tree `doc` as the writer reads them.
    pub(crate) fn of_imported(doc: &Imp) -> Self {
        Self::checked(doc, usize::MAX, |_| (false, false)).unwrap_or_else(Self::of_parts)
    }

    /// The number of `kind` nodes in the tree, where `kind` is one of [`COUNTED`].
    pub(crate) fn nodes(&self, kind: &str) -> Option<usize> {
        let at = counted_at(NodeKind::from_name(kind))?;
        self.nodes.get(at).map(|&n| n as usize)
    }

    /// The checks on one object, its type returned. Only the keys its type needs are looked up: each key
    /// compared is a read of its own allocation.
    fn read<'v>(&mut self, node: V<'v>) -> &'v str {
        let field = |key: &str| node.get(key);
        let kind = node.ty().as_str().unwrap_or("");
        let attrs = if self.attribute_lines {
            None
        } else {
            field("attrs")
        };
        if !self.attribute_lines {
            self.attribute_lines = attrs
                .and_then(|a| a.get("keyValues"))
                .and_then(V::as_array)
                .is_some_and(|pairs| {
                    pairs
                        .iter()
                        .any(|pair| pair.item(1).as_str().is_some_and(|v| v.contains('\n')))
                });
        }
        let nk = match node {
            V::Node(n) => n.kind(),
            _ => NodeKind::from_name(kind),
        };
        if let Some(n) = counted_at(nk).and_then(|at| self.nodes.get_mut(at)) {
            *n = n.saturating_add(1);
        }
        self.block_slots = self.block_slots || flatten::is_block_slot(node, nk);
        self.marker_nodes |= markers::is_marker(nk);
        match nk {
            NodeKind::Text => {
                if let Some(text) = field("value").and_then(V::as_str) {
                    self.spaced_text |= text.ends_with([' ', '\t']);
                    self.mark_text |= text.bytes().any(pairs::is_asked_byte);
                }
            }
            NodeKind::TableCell => {
                let counted = |v: Option<V<'_>>| v.and_then(V::as_i64).unwrap_or(1) > 1;
                self.counts |= counted(field("colspan")) || counted(field("rowspan"));
                self.span_marks |= field("span").is_some();
            }
            NodeKind::Link => {
                self.caret_link |= field("children")
                    .and_then(V::as_array)
                    .and_then(Arr::first)
                    .and_then(|t| t.get("value"))
                    .and_then(V::as_str)
                    .is_some_and(|t| t.starts_with('^'));
            }
            _ => {}
        }
        kind
    }
}

/// C2-W-050: a key value cannot carry a line feed in its one-line brace block.
#[cfg(test)]
fn has_attribute_lines(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            if map
                .get("attrs")
                .and_then(|a| a.get("keyValues"))
                .and_then(Value::as_array)
                .is_some_and(|pairs| {
                    pairs.iter().any(|pair| {
                        pair.get(1)
                            .and_then(Value::as_str)
                            .is_some_and(|v| v.contains('\n'))
                    })
                })
            {
                return true;
            }
            map.values().any(has_attribute_lines)
        }
        Value::Array(items) => items.iter().any(has_attribute_lines),
        _ => false,
    }
}

fn replace_attribute_lines(value: &mut Value, path: &str, losses: &mut Vec<Entry>) {
    match value {
        Value::Object(map) => {
            if let Some(pairs) = map
                .get_mut("attrs")
                .and_then(|a| a.get_mut("keyValues"))
                .and_then(Value::as_array_mut)
            {
                for (index, pair) in pairs.iter_mut().enumerate() {
                    if let Some(Value::String(text)) = pair.get_mut(1)
                        && text.contains('\n')
                    {
                        *text = text.replace('\n', " ");
                        losses.push(loss_entry(
                            "field-unspellable",
                            "Carve source cannot spell a line feed in an attribute value".into(),
                            format!("{path}/attrs/keyValues/{index}/1"),
                            None,
                        ));
                    }
                }
            }
            // C2-W-158: the fields of a node, then its slots in C2-L-011 order, so the losses stand in document order.
            let slots: Vec<&str> = map
                .get("type")
                .and_then(Value::as_str)
                .map(|t| {
                    let mut names = vec!["title", "children", "caption"];
                    for p in node::slot_paths(NodeKind::from_name(t)) {
                        if let Some(first) = p.first()
                            && !names.contains(&first.as_str())
                        {
                            names.push(first.as_str());
                        }
                    }
                    names
                })
                .unwrap_or_default();
            let mut order: Vec<(usize, &str, &mut Value)> = map
                .iter_mut()
                .filter(|(key, _)| key.as_str() != "attrs")
                .map(|(key, child)| {
                    let at = slots.iter().position(|s| s == key).map_or(0, |i| i + 1);
                    (at, key.as_str(), child)
                })
                .collect();
            order.sort_by_key(|(at, _, _)| *at);
            for (_, key, child) in order {
                replace_attribute_lines(
                    child,
                    &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                    losses,
                );
            }
        }
        Value::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
                replace_attribute_lines(item, &format!("{path}/{index}"), losses);
            }
        }
        _ => {}
    }
}

/// C2-A-040: a run of unadorned text nodes has one value for writing.
/// Keep one empty node where the whole run is empty, so its loss remains visible.
struct Coalesced {
    kept: std::collections::HashMap<String, Vec<usize>>,
    offsets: std::collections::HashMap<String, usize>,
}

impl Coalesced {
    /// The path in the tree as supplied. A lost text value with its offset behind [`TEXT_AT`] is
    /// reported at the joined text that holds that offset.
    fn remap(&self, path: &str) -> String {
        let (path, at) = path
            .split_once(TEXT_AT)
            .map_or((path, None), |(p, at)| (p, at.parse::<usize>().ok()));
        let mut original = String::new();
        let mut result = String::new();
        let steps: Vec<&str> = path.split('/').skip(1).collect();
        for (n, step) in steps.iter().enumerate() {
            let old = self.kept.get(&original).and_then(|indices| {
                step.parse::<usize>()
                    .ok()
                    .and_then(|index| indices.get(index))
            });
            let old = match (old, at) {
                (Some(&first), Some(at)) if n + 2 == steps.len() => {
                    Some(self.piece_at(&original, first, at))
                }
                (old, _) => old.copied(),
            };
            original.push('/');
            if let Some(index) = old {
                original.push_str(&index.to_string());
            } else {
                original.push_str(step);
            }
            result.push('/');
            if let Some(index) = old {
                result.push_str(&index.to_string());
            } else {
                result.push_str(step);
            }
        }
        result
    }

    /// The index in `parent` of the joined text that holds offset `at` of the run that starts at `first`.
    fn piece_at(&self, parent: &str, first: usize, at: usize) -> usize {
        let mut index = first;
        while self
            .offsets
            .get(&format!("{parent}/{}", index + 1))
            .is_some_and(|start| *start <= at)
        {
            index += 1;
        }
        index
    }

    fn forward(&self, path: &str) -> String {
        let mut original = String::new();
        let mut result = String::new();
        for step in path.split('/').skip(1) {
            let mapped = self.kept.get(&original).and_then(|indices| {
                step.parse::<usize>().ok().map(|index| {
                    indices
                        .partition_point(|kept| *kept <= index)
                        .saturating_sub(1)
                })
            });
            original.push('/');
            original.push_str(step);
            result.push('/');
            if let Some(index) = mapped {
                result.push_str(&index.to_string());
            } else {
                result.push_str(step);
            }
        }
        result
    }
}

fn plain_text_value(node: &Value) -> Option<&str> {
    let map = node.as_object()?;
    (map.len() == 2 && map.get("type")?.as_str()? == "text")
        .then(|| map.get("value").and_then(Value::as_str))
        .flatten()
}

fn coalesce_text_list(
    nodes: &mut Vec<Value>,
    path: &str,
    kept: &mut std::collections::HashMap<String, Vec<usize>>,
    offsets: &mut std::collections::HashMap<String, usize>,
) {
    let original_len = nodes.len();
    let mut retained = Vec::with_capacity(original_len);
    let mut source = std::mem::take(nodes).into_iter().enumerate().peekable();
    while let Some((index, mut node)) = source.next() {
        if let Some(first) = plain_text_value(&node) {
            let mut joined = first.to_string();
            while source
                .peek()
                .and_then(|(_, next)| plain_text_value(next))
                .is_some()
            {
                if let Some((next_index, next)) = source.next()
                    && let Some(piece) = plain_text_value(&next)
                {
                    offsets.insert(format!("{path}/{next_index}"), joined.len());
                    joined.push_str(piece);
                }
            }
            if let Some(value) = node.get_mut("value") {
                *value = Value::String(joined);
            }
        }
        retained.push(index);
        nodes.push(node);
    }
    if retained.len() != original_len || retained.iter().enumerate().any(|(i, old)| i != *old) {
        kept.insert(path.to_string(), retained);
    }
}

fn restore_table_form(
    value: &mut Value,
    original_table: Option<Value>,
    path: &str,
    kept: &mut std::collections::HashMap<String, Vec<usize>>,
    offsets: &mut std::collections::HashMap<String, usize>,
) {
    if let Some(original) = original_table
        && table::writes_delimited(V::Json(&original), None)
            != table::writes_delimited(V::Json(value), None)
    {
        *value = original;
        let prefix = format!("{path}/");
        kept.retain(|at, _| at != path && !at.starts_with(&prefix));
        offsets.retain(|at, _| at != path && !at.starts_with(&prefix));
    }
}

fn coalesce_plain_text(
    value: &mut Value,
    path: &str,
    kept: &mut std::collections::HashMap<String, Vec<usize>>,
    offsets: &mut std::collections::HashMap<String, usize>,
) {
    let original_table = (value.get("type").and_then(Value::as_str) == Some("table")
        && has_adjacent_plain_text(value))
    .then(|| value.clone());
    match value {
        Value::Object(fields) => {
            for (key, child) in fields.iter_mut() {
                coalesce_plain_text(
                    child,
                    &format!("{path}/{}", key.replace('~', "~0").replace('/', "~1")),
                    kept,
                    offsets,
                );
            }
            restore_table_form(value, original_table, path, kept, offsets);
        }
        Value::Array(nodes) => {
            for (index, child) in nodes.iter_mut().enumerate() {
                coalesce_plain_text(child, &format!("{path}/{index}"), kept, offsets);
            }
            coalesce_text_list(nodes, path, kept, offsets);
        }
        _ => {}
    }
}

#[cfg(test)]
mod coalesced_path_tests {
    use super::{Coalesced, coalesce_plain_text};
    use serde_json::json;

    #[test]
    fn paths_of_following_and_nested_nodes_survive_text_coalescing() {
        let mut tree = json!({"children": [
            {"type":"text","value":"a"}, {"type":"text","value":"b"},
            {"children": [{"type":"text","value":"c"}, {"type":"text","value":"d"}, {"type":"strong"}]}
        ]});
        let mut kept = std::collections::HashMap::new();
        let mut offsets = std::collections::HashMap::new();
        coalesce_plain_text(&mut tree, "", &mut kept, &mut offsets);
        let paths = Coalesced { kept, offsets };
        assert_eq!(paths.forward("/children/1"), "/children/0");
        assert_eq!(paths.offsets.get("/children/1"), Some(&1));
        assert_eq!(
            paths.forward("/children/2/children/2"),
            "/children/1/children/1"
        );
        assert_eq!(paths.offsets.get("/children/2/children/1"), Some(&1));
        assert_eq!(
            paths.remap("/children/1/children/1/type"),
            "/children/2/children/2/type"
        );
    }
}

/// A text node with no field but its value.
fn is_plain_text(node: &Value) -> bool {
    node.as_object().is_some_and(|m| {
        m.len() == 2
            && m.get("type").and_then(Value::as_str) == Some("text")
            && m.get("value").and_then(Value::as_str).is_some()
    })
}

/// [`is_plain_text`] of an import value.
fn is_plain_imp_text(node: &Imp) -> bool {
    node.as_object().is_some_and(|m| {
        m.len() == 2
            && m.get("type").and_then(Imp::as_str) == Some("text")
            && m.get("value").and_then(Imp::as_str).is_some()
    })
}

fn has_adjacent_plain_text(value: &Value) -> bool {
    match value {
        Value::Object(fields) => fields.values().any(has_adjacent_plain_text),
        Value::Array(nodes) => {
            nodes.windows(2).any(|pair| {
                pair.first().is_some_and(is_plain_text) && pair.get(1).is_some_and(is_plain_text)
            }) || nodes.iter().any(has_adjacent_plain_text)
        }
        _ => false,
    }
}

/// Writes the tree `doc` (its JSON value, read and checked).
#[must_use]
pub fn write_value(doc: &Value, settings: &Settings) -> (String, Vec<Entry>) {
    let (source, entries) = write_value_with(doc, settings, JsonFacts::of(doc));
    (source, report_nested_empty_captions(V::Json(doc), entries))
}

/// C2-W-117: each original text value changed by a losing joined run keeps
/// its own field entry, even when the joined write emitted only one.
fn joined_value_losses(doc: &Value, joined: &Coalesced, losses: &[Entry]) -> Vec<Entry> {
    let fields: std::collections::HashMap<&str, &Entry> = losses
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| {
            let path = entry.path.as_deref()?;
            Some((path.split_once(TEXT_AT).map_or(path, |(p, _)| p), entry))
        })
        .collect();
    if fields.is_empty() {
        return Vec::new();
    }
    let mut additional = Vec::new();
    for path in joined.offsets.keys() {
        let Some(value) = doc
            .pointer(path)
            .and_then(|n| n.get("value"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        if !value.contains('\n') && !value.starts_with([' ', '\t']) {
            continue;
        }
        let field = format!("{path}/value");
        let coalesced_field = joined.forward(&field);
        if let Some(loss) = fields.get(coalesced_field.as_str()) {
            let mut entry = (*loss).clone();
            entry.path = Some(field);
            additional.push(entry);
        }
    }
    additional
}

fn append_new_losses(losses: &mut Vec<Entry>, additional: Vec<Entry>) {
    if additional.is_empty() {
        return;
    }
    let mut seen: HashSet<String> = losses
        .iter()
        .filter(|entry| entry.code == "field-unspellable")
        .filter_map(|entry| entry.path.clone())
        .collect();
    for entry in additional {
        if entry
            .path
            .as_ref()
            .is_some_and(|path| seen.insert(path.clone()))
        {
            losses.push(entry);
        }
    }
}

/// [`write_value`] with the [`JsonFacts`] of `doc`.
pub(crate) fn write_value_with(
    doc: &Value,
    settings: &Settings,
    facts: JsonFacts,
) -> (String, Vec<Entry>) {
    let pool = Pool::new();
    if !facts.attribute_lines && !facts.adjacent_plain_text {
        return write_trimmed(V::Json(doc), &pool, settings, None, Some(&facts));
    }
    let mut normalized = doc.clone();
    let mut losses = Vec::new();
    let mut kept = std::collections::HashMap::new();
    let mut offsets = std::collections::HashMap::new();
    coalesce_plain_text(&mut normalized, "", &mut kept, &mut offsets);
    let coalesced = Coalesced { kept, offsets };
    replace_attribute_lines(&mut normalized, "", &mut losses);
    let mut moved = settings.clone();
    moved.text_at = true;
    if let Some(layout) = &mut moved.layout {
        for entry in layout {
            entry.path = coalesced.forward(&entry.path);
            if let Some(wraps) = &mut entry.facts.wraps {
                for wrap in wraps {
                    wrap.offset = wrap
                        .offset
                        .saturating_add(coalesced.offsets.get(&wrap.path).copied().unwrap_or(0));
                    wrap.path = coalesced.forward(&wrap.path);
                }
            }
        }
    }
    let (source, mut written_losses) = write_view(V::Json(&normalized), &pool, &moved);
    let later_text_losses = joined_value_losses(doc, &coalesced, &written_losses);
    for entry in &mut written_losses {
        if let Some(path) = &entry.path {
            entry.path = Some(coalesced.remap(path));
        }
    }
    append_new_losses(&mut written_losses, later_text_losses);
    for entry in &mut losses {
        if let Some(path) = &entry.path {
            entry.path = Some(coalesced.remap(path));
        }
    }
    written_losses.extend(losses);
    (source, in_document_order(V::Json(doc), written_losses))
}

/// [`write_value_with`] of the importer's tree, read in place. A tree that one of the rewrites
/// before the write changes (text coalescing, attribute lines, trims) is written from its
/// `serde_json` copy.
pub(crate) fn write_imported(
    doc: &Imp,
    settings: &Settings,
    facts: JsonFacts,
) -> (String, Vec<Entry>) {
    if facts.attribute_lines
        || facts.adjacent_plain_text
        || (facts.spaced_text && trim::has_trim_target(doc))
    {
        return write_value_with(&doc.to_json(), settings, facts);
    }
    let pool = Pool::new();
    write_trimmed(V::Imp(doc), &pool, settings, None, Some(&facts))
}

/// [`write_value`] of a view; `pool` outlives the tree.
pub(crate) fn write_view<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
) -> (String, Vec<Entry>) {
    write_trimmed(doc, pool, settings, None, None)
}

/// [`write_view`] with the length of the source the tree was read from, which sizes the repair budget.
/// `facts` are those of `doc` where it is a JSON value.
fn write_trimmed<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>) {
    // A parse gives no such spaces, so only a supplied JSON tree is trimmed.
    let recorded = |at: &str| {
        settings
            .layout
            .iter()
            .flatten()
            .find(|entry| entry.path == at)
            .and_then(|entry| entry.facts.source_format.as_deref())
    };
    let delimited = |table: &Value, at: &str| table::writes_delimited(V::Json(table), recorded(at));
    if let V::Json(value) = doc
        && let Some(trimmed) = trim::trim_with(value, &delimited, facts.map(|f| f.spaced_text))
    {
        let pool = Pool::new();
        let moved;
        let settings = if let Some(layout) = &settings.layout {
            moved = Settings {
                layout: Some(trimmed.forward_layout(layout)),
                ..settings.clone()
            };
            &moved
        } else {
            settings
        };
        let (source, mut entries) =
            write_sized(V::Json(&trimmed.doc), &pool, settings, source_len, None);
        for entry in &mut entries {
            if let Some(path) = &entry.path {
                entry.path = Some(trimmed.remap(path));
            }
        }
        return (source, entries);
    }
    write_sized(doc, pool, settings, source_len, facts)
}

/// [`write_trimmed`] after the trim.
fn write_sized<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    source_len: Option<usize>,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>) {
    let estimate = || facts.map_or_else(|| written_estimate(doc), |f| f.estimate);
    let budget = repair_budget(source_len.unwrap_or_else(estimate));
    let Some(marks) = spans::add(doc, facts.map(|f| f.counts)) else {
        return write_tree(doc, pool, settings, budget, facts);
    };
    let (source, mut entries) = write_tree(V::Json(&marks.doc), pool, settings, budget, None);
    for entry in &mut entries {
        if let Some(path) = &entry.path {
            entry.path = Some(marks.remap(path));
        }
    }
    for at in &marks.unspelled {
        let path = format!("{at}/rowspan");
        if !entries
            .iter()
            .any(|e| e.path.as_deref() == Some(path.as_str()))
        {
            let message =
                "Carve source cannot spell field rowspan of a table_cell node here".to_string();
            entries.push(loss_entry("field-unspellable", message, path, None));
        }
    }
    if !marks.unspelled.is_empty() {
        entries = in_document_order(doc, entries);
    }
    (source, entries)
}

fn write_tree<'t>(
    doc: V<'t>,
    pool: &'t Pool,
    settings: &Settings,
    budget: usize,
    facts: Option<&JsonFacts>,
) -> (String, Vec<Entry>) {
    // A parse gives no such slot.
    let may_flatten = match facts {
        Some(facts) => facts.block_slots,
        None => !matches!(doc, V::Doc(_)),
    };
    let flat = may_flatten.then(|| flatten::flatten(doc, pool)).flatten();
    // The facts of `doc` are not those of its copy.
    let facts = facts.filter(|_| flat.is_none());
    let tree = (doc, flat.as_ref());
    let first = write_tree_once(
        tree,
        pool,
        settings,
        budget,
        facts,
        (true, false),
        usize::MAX,
    );
    let Written {
        source,
        entries,
        lost,
        verbatim,
        spent: first_spent,
    } = first;
    if !lost {
        return (source, entries);
    }
    // The fallback writes share a repair budget of twice the work the first one spent.
    let mut left = budget.min(first_spent.saturating_mul(FALLBACK_WORK_SHARE));
    // C2-W-088 (carve#6802): where those rounds keep a loss, rounds that report the constructs behind a stop may
    // give a form without one, and so may rounds that read the verbatim references, where `fmt` keeps that form.
    let mut modes = vec![(true, true)];
    if verbatim {
        modes.push((false, false));
    }
    for mode in modes {
        if left == 0 {
            break;
        }
        let again = write_tree_once(tree, pool, settings, budget, facts, mode, left);
        left = left.saturating_sub(again.spent);
        if !again.lost && formats_to_itself(&again.source, settings) {
            return (again.source, again.entries);
        }
    }
    (source, entries)
}

/// The fallback writes of [`write_tree`] spend at most this multiple of the first write's repair work.
const FALLBACK_WORK_SHARE: usize = 2;

thread_local! {
    static CHECKING_FIXED_POINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// C2-W-003: a form the fallback rounds give is kept only where `fmt` of it gives the same bytes, read in the
/// scope of the write. A write inside that check, and one with extensions the plain parse does not read, are not
/// checked again.
fn formats_to_itself(source: &str, settings: &Settings) -> bool {
    if !settings.extensions.is_empty() || CHECKING_FIXED_POINT.with(std::cell::Cell::get) {
        return true;
    }
    let parsed = match &settings.scope {
        Some(scope) => parse_in_scope(source, scope),
        None => parse_plain(source),
    };
    let Some(doc) = parsed else {
        return false;
    };
    let check = Settings {
        layout: None,
        source: Some(source.to_string()),
        ..settings.clone()
    };
    let (again, losses) = {
        let _checking = crate::scoped::set(&CHECKING_FIXED_POINT, true);
        format_tree(&doc, Some(source), &check)
    };
    !has_loss(&losses) && again == source
}

/// The result of one write.
struct Written {
    source: String,
    entries: Vec<Entry>,
    /// The write lost something besides the blocks that were flattened before it.
    lost: bool,
    /// The sidecar recorded a verbatim text.
    verbatim: bool,
    /// The repair work spent.
    spent: usize,
}

/// Reports the fields written for marker-owned nodes, whether any was lost. A parse gives no term,
/// description or caption fields of its own, and the facts tell where the tree holds none.
fn report_marker_fields(
    w: &mut Writer<'_>,
    supplied: V<'_>,
    settings: &Settings,
    facts: Option<&JsonFacts>,
) -> bool {
    if settings.parsed_source || facts.is_some_and(|f| !f.marker_nodes) {
        return false;
    }
    let before = w.sp.losses.len();
    markers::report(w, supplied);
    w.sp.losses.len() > before
}

/// One write of `supplied`, from its copy in `flat` where there is one. With `tree_refs` the rounds write each
/// reference from the tree and each group takes the verbatim texts after them; with `report` they report the
/// constructs behind a stop.
fn write_tree_once<'t>(
    (supplied, flat): (V<'t>, Option<&(flatten::Flat<'t>, V<'t>)>),
    pool: &'t Pool,
    settings: &Settings,
    budget: usize,
    facts: Option<&JsonFacts>,
    (tree_refs, report): (bool, bool),
    cap: usize,
) -> Written {
    let doc = flat.map_or(supplied, |(_, copy)| *copy);
    let mut w = Writer::new(pool, settings.align_tables);
    w.identity_v1 = supplied
        .get("extensions")
        .and_then(V::as_array)
        .is_some_and(|items| {
            items.iter().any(|entry| {
                entry.get("name").and_then(V::as_str) == Some("carve.identity")
                    && entry.get("version").and_then(V::as_str) == Some("1")
            })
        });
    w.work_limit = budget;
    w.work_cap = cap;
    w.no_mark_text = match facts {
        Some(f) => !f.mark_text,
        None => matches!(doc, V::Json(value) if !pairs::json_has_mark_text(value)),
    };
    if facts.is_some_and(|f| !f.caret_link) {
        w.caret_links = Some(false);
    }
    w.unmarked = facts.is_some_and(|f| !f.span_marks);
    w.extensions.clone_from(&settings.extensions);
    if settings.extensions.iter().any(|e| e == "carve.tabs") {
        w.matchers.push(state::Matcher {
            form: "div".into(),
            name: "tabs".into(),
        });
    }
    w.link_keys = match &settings.scope {
        Some(scope) => std::sync::Arc::clone(&scope.link_keys),
        None => std::sync::Arc::new(
            children(doc)
                .iter()
                .filter(|n| kind(n) == NodeKind::LinkReferenceDefinition)
                .filter_map(|n| node::s(n, "key"))
                .map(str::to_string)
                .collect(),
        ),
    };
    w.track_reference_hrefs = !settings.parsed_source;
    #[cfg(test)]
    WRITTEN_BLOCKS.with(|count| count.set(count.get() + children(doc).len()));
    if let Some((flat, copy)) = flat {
        flat.prepare(&mut w, *copy, supplied, settings.layout.as_deref());
    } else if let Some(entries) = &settings.layout {
        facts::read(&mut w, doc, entries);
    }
    w.abbreviations = match &settings.scope {
        Some(scope) if !scope.abbreviations.is_empty() => {
            std::sync::Arc::clone(&scope.abbreviations)
        }
        _ => read_abbreviations(doc),
    };
    let verbatim = w
        .facts
        .as_ref()
        .is_some_and(|f| f.values().any(|x| x.raw_ref.is_some()));
    w.tree_refs = tree_refs && verbatim;
    // C2-W-088, C2-W-127: the authored-block fallback reads the source under `normalize` too.
    w.authored = settings
        .fallback_source
        .as_ref()
        .or(settings.source.as_ref())
        .cloned();
    w.report_behind = report;
    let written = write_document(&mut w, doc);
    let source = controls::keep_above(&w, written, settings.source.as_deref());
    let outer_keys = settings.scope.as_ref().map(|scope| &*scope.link_keys);
    reference_href::report(&mut w, doc, &source, outer_keys);
    let mut lost = !w.sp.losses.is_empty();
    if let Some((flat, copy)) = flat {
        flat.restore(&mut w, *copy, supplied);
        captions::report(&mut w);
    }
    lost |= report_marker_fields(&mut w, supplied, settings, facts);
    let entries = located(supplied, &w, settings.text_at);
    Written {
        source,
        lost: if flat.is_some() {
            lost
        } else {
            has_loss(&entries)
        },
        entries,
        verbatim,
        spent: w.work_chars,
    }
}

/// Past this many references a group whose verbatim texts do not read back together keeps the rest from the tree.
const MAX_VERBATIM_TRIALS: usize = 32;

/// C2-W-075, C2-W-088 (carve-js `takeVerbatimReferences`): after the rounds, which wrote every reference from the
/// tree, the group's references take their verbatim text together where the group reads back with them, and
/// otherwise one by one in document order; the others keep their spelling from the tree.
fn take_verbatim_references<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) {
    if w.authored_counter_settled {
        return;
    }
    if !w.tree_refs || w.lines.is_empty() {
        return;
    }
    let references = verbatim_references(w, group);
    if references.is_empty() {
        return;
    }
    let tree = w.lines.clone();
    // With `known`, the lines of the rounds read back, so the same lines need no parse.
    let reads = |w: &mut Writer<'t>, known: bool| {
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        if known && w.lines == tree {
            return true;
        }
        let text = written_text(w, group, first);
        cache.read(w, text, |w, doc| reads_as(w, group, doc))
    };
    w.tree_refs = false;
    w.tree_ref_ids.clear();
    if w.sp.losses.len() != reported {
        // C2-W-075 (carve-js `settleLosses`): a loss of the rounds is provisional where the group written with
        // every verbatim text reads back.
        if reads(w, false) {
            w.sp.losses.truncate(reported);
        } else {
            w.lines = tree;
        }
    } else if !reads(w, true) {
        w.tree_ref_ids.extend(references.iter().map(|&n| id(n)));
        for &n in references.iter().take(MAX_VERBATIM_TRIALS) {
            if exhausted(w) {
                break;
            }
            w.tree_ref_ids.remove(&id(n));
            if !reads(w, true) {
                w.tree_ref_ids.insert(id(n));
            }
        }
        if w.tree_ref_ids.len() == references.len() {
            w.lines = tree;
        } else {
            reset_lines(w);
            blocks::write_blocks(w, group, "", 0, false);
        }
    }
    w.tree_ref_ids.clear();
    w.tree_refs = true;
}

/// C2-W-075: a kind round can stop at a missing tree-spelled reference without recording a loss. If the
/// verbatim reference form reads back, it needs no reported-opener pass. The final restoration still runs after
/// the C2-W-146 pair test.
fn take_authored_blocks<'t>(
    w: &mut Writer<'t>,
    group: Arr<'t>,
    (first, reported): (bool, usize),
    cache: GroupReads<'_>,
) {
    if w.sp.losses.len() == reported || w.authored.is_none() || w.lines.is_empty() {
        return;
    }
    let lost: HashSet<usize> =
        w.sp.losses
            .get(reported..)
            .unwrap_or_default()
            .iter()
            .filter_map(|l| l.node)
            .collect();
    let failing = authored_leaves(group, Some(&lost));
    if failing.is_empty() {
        return;
    }
    let failing_ids: HashSet<usize> = failing.iter().map(|&n| id(n)).collect();
    let rest: Vec<N<'t>> = authored_leaves(group, None)
        .into_iter()
        .filter(|&n| !failing_ids.contains(&id(n)))
        .collect();
    let lines = w.lines.clone();
    let losses = w.sp.losses.len();
    let mut tested = None;
    if authored_reads_back(w, (group, first), &failing, &mut tested, cache)
        || authored_reads_back(w, (group, first), &rest, &mut tested, cache)
    {
        w.sp.losses.truncate(reported);
    } else {
        w.sp.losses.truncate(losses);
        w.lines = lines;
    }
    w.authored_leaves.clear();
}

/// Writes `leaves` as authored one more at a time, keeping the earlier ones, and tells whether a state reads back;
/// the lines of that state stay written.
fn authored_reads_back<'t>(
    w: &mut Writer<'t>,
    (group, first): (Arr<'t>, bool),
    leaves: &[N<'t>],
    tested: &mut Option<Vec<String>>,
    cache: GroupReads<'_>,
) -> bool {
    let mut trials = 0;
    for &leaf in leaves {
        if trials >= MAX_VERBATIM_TRIALS {
            return false;
        }
        let Some(content) = authored_content(w, leaf) else {
            continue;
        };
        w.authored_leaves.insert(id(leaf), content);
        reset_lines(w);
        blocks::write_blocks(w, group, "", 0, false);
        // A block whose authored source is its spelling changes no byte, so the state is the one tested before.
        if tested.as_ref() == Some(&w.lines) {
            continue;
        }
        *tested = Some(w.lines.clone());
        trials += 1;
        let text = written_text(w, group, first);
        if cache.read(w, text, |w, doc| reads_as(w, group, doc)) {
            return true;
        }
    }
    false
}

/// The leaf blocks of `group` in document order that can be written as authored and hold a node of `lost` or stand
/// below one; every one for `None`.
fn authored_leaves<'t>(group: Arr<'t>, lost: Option<&HashSet<usize>>) -> Vec<N<'t>> {
    let mut found = Vec::new();
    let mut pending: Vec<(N<'t>, bool)> = group.iter().rev().map(|n| (n, false)).collect();
    while let Some((n, below)) = pending.pop() {
        let inside = below || lost.is_none_or(|l| l.contains(&id(n)));
        if matches!(
            kind(n),
            NodeKind::Paragraph
                | NodeKind::Heading
                | NodeKind::DefinitionTerm
                | NodeKind::CellParagraph
        ) {
            if inside || lost.is_some_and(|l| holds_lost(n, l)) {
                found.push(n);
            }
            continue;
        }
        let mut kids = Vec::new();
        node::for_each_slot(n, true, &mut |slot, _, _| kids.extend(slot.iter()));
        pending.extend(kids.into_iter().rev().map(|k| (k, inside)));
    }
    found
}

/// Whether `block` or a node below it is one of `lost`.
fn holds_lost(block: N<'_>, lost: &HashSet<usize>) -> bool {
    let mut pending = vec![block];
    while let Some(n) = pending.pop() {
        if lost.contains(&id(n)) {
            return true;
        }
        node::for_each_slot(n, false, &mut |slot, _, _| pending.extend(slot.iter()));
    }
    false
}

/// C2-W-088: the content of a leaf block as authored, from the source: the byte range of its inline nodes, each line
/// break without the spaces before it and the container prefix behind it, and each CR before an LF dropped (C2-B-010,
/// C2-W-016, C2-W-022, C2-W-079). `None` where it cannot be cut out, and where a lone CR would end a line.
fn authored_content(w: &Writer<'_>, leaf: N<'_>) -> Option<String> {
    let source = w.authored.as_deref()?;
    let kids = children(leaf);
    let from = span(kids.first()?)?.0;
    let to = span(kids.last()?)?.1;
    if to < from {
        return None;
    }
    let decode = |a: usize, b: usize| source.get(a..b).map(|t| t.replace("\r\n", "\n"));
    let breaks = line_breaks(kids);
    // A line break inside a node that holds no break node, as alternative text, loses the prefix of the break before.
    let mut prefix = breaks
        .first()
        .and_then(|&b| break_parts(b, &decode))
        .map(|(_, p, _, _)| p)
        .unwrap_or_default();
    let mut text = String::new();
    let mut at = from;
    for &b in &breaks {
        append_authored_break(b, to, &mut at, &mut prefix, &mut text, &decode)?;
    }
    text.push_str(&without_prefixes(&decode(at, to)?, &prefix));
    (!ends_line_in_lone_cr(&text)).then(|| trim_line_edges(&text))
}

/// C2-W-022, C2-W-024, C2-I-002: a line feed inside a node, as in a code span or a wrapped label, ends no line with
/// blanks and starts none with them; one blank stays behind an odd run of backslashes, the hard-break spelling.
fn trim_line_edges(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split('\n').peekable();
    let mut first = true;
    while let Some(mut line) = lines.next() {
        if !first {
            out.push('\n');
            line = line.trim_start_matches([' ', '\t']);
        }
        first = false;
        if lines.peek().is_none() {
            out.push_str(line);
            break;
        }
        let core = line.trim_end_matches([' ', '\t']);
        out.push_str(core);
        let slashes = core.len() - core.trim_end_matches('\\').len();
        if core.len() < line.len() && slashes % 2 == 1 {
            out.push(' ');
        }
    }
    out
}

/// Adds a line break's authored spelling, including a terminal hard break with no LF (C2-W-079).
fn append_authored_break(
    b: N<'_>,
    to: usize,
    at: &mut usize,
    prefix: &mut String,
    text: &mut String,
    decode: &impl Fn(usize, usize) -> Option<String>,
) -> Option<()> {
    let (start, end) = span(b)?;
    if start < *at {
        return None;
    }
    let spelled = decode(start, end)?;
    if !spelled.contains('\n') && end != to {
        return None;
    }
    text.push_str(&without_prefixes(&decode(*at, start)?, prefix));
    if let Some((head, next)) = spelled.split_once('\n') {
        text.push_str(head.trim_end_matches([' ', '\t', '\r']));
        text.push('\n');
        *prefix = next.to_string();
    } else {
        text.push_str(&spelled);
    }
    *at = end;
    Some(())
}

/// The soft and hard breaks below `nodes`, in document order.
fn line_breaks<'t>(nodes: Arr<'t>) -> Vec<N<'t>> {
    let mut breaks = Vec::new();
    let mut pending: Vec<N<'t>> = nodes.iter().rev().collect();
    while let Some(n) = pending.pop() {
        if matches!(kind(n), NodeKind::SoftBreak | NodeKind::HardBreak) {
            breaks.push(n);
        }
        let mut below = Vec::new();
        node::for_each_slot(n, true, &mut |slot, _, _| below.extend(slot.iter()));
        pending.extend(below.into_iter().rev());
    }
    breaks
}

/// The authored line break `n`: its line up to the line end without blanks, the container prefix behind it, and its
/// byte range.
fn break_parts(
    n: N<'_>,
    decode: &impl Fn(usize, usize) -> Option<String>,
) -> Option<(String, String, usize, usize)> {
    let (start, end) = span(n)?;
    let spelled = decode(start, end)?;
    let cut = spelled.find('\n')?;
    Some((
        spelled
            .get(..cut)?
            .trim_end_matches([' ', '\t', '\r'])
            .to_string(),
        spelled.get(cut + 1..)?.to_string(),
        start,
        end,
    ))
}

/// C2-W-016: a lone CR at the end of a written line has no spelling.
fn ends_line_in_lone_cr(text: &str) -> bool {
    text.match_indices('\r').any(|(i, _)| {
        text.get(i + 1..)
            .unwrap_or_default()
            .trim_start_matches([' ', '\t'])
            .chars()
            .next()
            .is_none_or(|c| c == '\n')
    })
}

/// `text` with `prefix` taken off each line after the first that holds it; a lazy line keeps its spelling.
fn without_prefixes(text: &str, prefix: &str) -> String {
    if prefix.is_empty() || !text.contains('\n') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    for (at, line) in text.split('\n').enumerate() {
        if at > 0 {
            out.push('\n');
            out.push_str(line.strip_prefix(prefix).unwrap_or(line));
        } else {
            out.push_str(line);
        }
    }
    out
}

/// The references of `group` whose sidecar records their verbatim text, in document order.
fn verbatim_references<'t>(w: &Writer<'t>, group: Arr<'t>) -> Vec<N<'t>> {
    let mut references = Vec::new();
    let mut pending: Vec<N<'t>> = group.iter().collect();
    while let Some(n) = pending.pop() {
        if has(n, "key") && w.fact(n).is_some_and(|f| f.raw_ref.is_some()) {
            references.push(n);
        }
        node::for_each_slot(n, false, &mut |kids, _, _| pending.extend(kids.iter()));
    }
    references.sort_by_key(|&n| span(n).map_or(usize::MAX, |(s, _)| s));
    references
}

/// C2-B-085: the first definition of a term wins.
fn read_abbreviations(doc: V<'_>) -> scope::Terms {
    let mut seen = HashSet::new();
    let mut terms = Vec::new();
    for c in children(doc) {
        if kind(c) != NodeKind::AbbreviationDef {
            continue;
        }
        let key = node::s(c, "key").unwrap_or("").to_string();
        if seen.insert(key.clone()) {
            terms.push((key, node::s(c, "expansion").unwrap_or("").to_string()));
        }
    }
    terms.sort_by(|a: &(String, String), b| a.0.cmp(&b.0));
    std::sync::Arc::new(terms)
}

const UNKNOWN_ALT: &str =
    "Carve source cannot spell an unknown alt text; the image is written with an empty one";
const UNKNOWN_SRC: &str = "Carve source cannot spell an image without a destination; the image is written with an empty one";

/// C2-W-158: the record in document order of its paths. Entries at one place keep the order they were found in.
fn located(doc: V<'_>, w: &Writer<'_>, text_at: bool) -> Vec<Entry> {
    let mut wanted: AddrSet<usize> = w.sp.losses.iter().filter_map(|l| l.node).collect();
    wanted.extend(w.unknown_alts.iter().copied());
    wanted.extend(w.unknown_srcs.iter().copied());
    let found = node::places(doc, &wanted);
    // C2-W-011: an image whose alt text is unknown, reported once at the image.
    let unknown = w.unknown_alts.iter().filter(|n| found.contains_key(n));
    let image_loss = |code, message: &str, n: usize| state::Loss {
        code,
        message: message.into(),
        node: Some(n),
        step: None,
        at: None,
    };
    let alt_losses: Vec<state::Loss> = unknown
        .map(|&n| image_loss("image-alt-unknown", UNKNOWN_ALT, n))
        .collect();
    let src_losses: Vec<state::Loss> = w
        .unknown_srcs
        .iter()
        .filter(|n| found.contains_key(n))
        .map(|&n| image_loss("image-src-unknown", UNKNOWN_SRC, n))
        .collect();
    let losses = w.sp.losses.iter().chain(&alt_losses).chain(&src_losses);
    let mut nodes: AddrMap<usize, V<'_>> = AddrMap::default();
    if !wanted.is_empty() {
        let mut all = vec![doc];
        node::descendants(doc, &mut all);
        for n in all {
            if wanted.contains(&id(n)) {
                nodes.insert(id(n), n);
            }
        }
    }
    let mut keys = Vec::new();
    let mut entries: Vec<Entry> = losses
        .map(|l| {
            let place = l.node.and_then(|n| found.get(&n));
            keys.push(place.map(|(_, rank)| (*rank, usize::from(l.step.is_some()))));
            let mut path =
                place.map(|(p, _)| p.clone()).unwrap_or_default() + l.step.as_deref().unwrap_or("");
            if let Some(at) = l.at.filter(|_| text_at) {
                path = format!("{path}{TEXT_AT}{at}");
            }
            let range = place
                .and(l.node)
                .and_then(|n| nodes.get(&n).copied())
                .and_then(span)
                .map(|(start_offset, end_offset)| Range {
                    start_offset,
                    end_offset,
                });
            loss_entry(l.code, l.message.clone(), path, range)
        })
        .collect();
    root_metadata_losses(doc, &mut entries);
    // The fields of the document stand before its blocks.
    keys.resize(entries.len(), Some((0, 1)));
    if entries.len() < 2 {
        return entries;
    }
    if keys.iter().all(Option::is_some) {
        let mut keyed: Vec<_> = keys.into_iter().zip(entries).collect();
        keyed.sort_by_key(|(key, _)| *key);
        return keyed.into_iter().map(|(_, e)| e).collect();
    }
    in_document_order(doc, entries)
}

/// C2-W-158 for entries that carry only their paths: each sorts on the node its path names. An entry
/// resumes from the deepest node its path shares with the entry before it.
fn in_document_order(doc: V<'_>, entries: Vec<Entry>) -> Vec<Entry> {
    if entries.len() < 2 {
        return entries;
    }
    // The nodes on the previous path, each with the byte length of its pointer.
    let mut stack = vec![(0, doc)];
    let mut previous = "";
    let mut places = Vec::with_capacity(entries.len());
    for e in &entries {
        let path = e.path.as_deref().unwrap_or("");
        let shared = previous
            .bytes()
            .zip(path.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        while stack.len() > 1
            && stack.last().is_some_and(|(end, _)| {
                *end > shared || !(*end == path.len() || path.as_bytes().get(*end) == Some(&b'/'))
            })
        {
            stack.pop();
        }
        let (mut at, mut n) = stack.last().copied().unwrap_or((0, doc));
        let rest: Vec<&str> = path.get(at..).unwrap_or("").split('/').skip(1).collect();
        let mut used = 0;
        while let Some((c, k)) = rest.get(used..).and_then(|s| node::descend(n, s)) {
            at += rest
                .iter()
                .skip(used)
                .take(k)
                .map(|s| s.len() + 1)
                .sum::<usize>();
            used += k;
            n = c;
            stack.push((at, n));
        }
        places.push((id(n), used < rest.len()));
        previous = path;
    }
    let wanted: AddrSet<usize> = places.iter().map(|(n, _)| *n).collect();
    let ranks = node::places(doc, &wanted);
    let mut keyed: Vec<_> = places
        .into_iter()
        .map(|(n, field)| (ranks.get(&n).map_or(0, |(_, rank)| *rank), field))
        .zip(entries)
        .collect();
    keyed.sort_by_key(|(key, _)| *key);
    keyed.into_iter().map(|(_, e)| e).collect()
}

fn loss_entry(code: &str, message: String, path: String, range: Option<Range>) -> Entry {
    Entry {
        code: code.into(),
        severity: "warning".into(),
        channel: "render-loss".into(),
        message,
        path: Some(path),
        range,
        file: None,
        foreign_type: None,
        assessment: None,
        included_by: Vec::new(),
    }
}

fn root_metadata_losses(doc: V<'_>, out: &mut Vec<Entry>) {
    let metadata = doc.get("metadata");
    for name in ["headers", "footers", "abstract", "keywords"] {
        if metadata.and_then(|m| m.get(name)).is_some() {
            out.push(loss_entry(
                "field-unspellable",
                format!("Carve source cannot spell root metadata.{name}"),
                format!("/metadata/{name}"),
                None,
            ));
        }
    }
    for name in ["lang", "dir"] {
        if doc.get(name).is_some() {
            out.push(loss_entry(
                "field-unspellable",
                format!("Carve source cannot spell the document {name}"),
                format!("/{name}"),
                None,
            ));
        }
    }
    if metadata.and_then(|m| m.get("fields")).is_some() {
        out.push(loss_entry(
            "field-unspellable",
            "Carve source cannot spell root metadata.fields".into(),
            "/metadata/fields".into(),
            None,
        ));
    }
}

fn last_block<'t>(nodes: Arr<'t>, from: usize, to: usize, list: Option<N<'t>>) -> Option<N<'t>> {
    nodes
        .slice(from, to)
        .and_then(|g| g.iter().rev().find(|n| kind(n) != NodeKind::Comment))
        .or(list)
}

fn write_document<'t>(w: &mut Writer<'t>, doc: N<'t>) -> String {
    let nodes = children(doc);
    w.leading_frontmatter = nodes
        .iter()
        .next()
        .filter(|n| kind(*n) == NodeKind::Frontmatter && !has(*n, "attrs"))
        .map(id);
    w.top_blocks = nodes.iter().map(id).collect();
    (w.below_list, w.indented) = blocks::below_list(w, nodes);
    let mut out: Vec<String> = Vec::new();
    let mut before: Option<N<'t>> = None;
    let mut list: Option<N<'t>> = None;
    let mut at = 0;
    while at < nodes.len() {
        // The passes of a group write the same texts again, and so do groups of the same content: the groups read
        // through one cache, and each group may add up to the bound to it.
        let kept = typed_arena::Arena::new();
        let kept_reads = Reads::default();
        let reads = GroupReads {
            kept: &kept,
            reads: &kept_reads,
        };
        while at < nodes.len() && kept_reads.chars.get() <= MAX_KEPT_READ_CHARS {
            at = write_group(w, doc, at, (&mut out, &mut before, &mut list), reads);
        }
    }
    if out.is_empty() {
        "\n".into()
    } else {
        out.join("\n") + "\n"
    }
}

/// Writes the group that starts at `from` onto `out`, and returns where the next group starts.
fn write_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    (out, before, list): (&mut Vec<String>, &mut Option<N<'t>>, &mut Option<N<'t>>),
    reads: GroupReads<'_>,
) -> usize {
    let nodes = children(doc);
    reads.reads.base.set(reads.reads.chars.get());
    let reported = w.sp.losses.len();
    let pending = (group_end(w, nodes, from) == from + 1)
        .then(|| memo::pending(w, nodes, from, out.is_empty()))
        .flatten();
    let memo = std::mem::take(&mut w.group_memo);
    let taken = pending.as_ref().is_some_and(|p| memo.take(w, p));
    w.group_memo = memo;
    let at = if taken {
        from + 1
    } else {
        let at = write_group_rounds(w, doc, from, out.is_empty(), reported, reads);
        if let Some(p) = pending {
            let mut memo = std::mem::take(&mut w.group_memo);
            memo.keep(w, p, at, from);
            w.group_memo = memo;
        }
        at
    };
    if w.lines.is_empty() {
        return at;
    }
    if out.is_empty() && w.blank_first {
        out.push(String::new());
    }
    let blanks = match (*before, nodes.get(from)) {
        (Some(b), Some(n)) => blocks::blank_lines_between(w, b, *list, n, false),
        _ => 0,
    };
    out.extend(std::iter::repeat_n(String::new(), blanks));
    w.written_chars += blanks + w.lines.iter().map(|l| l.len() + 1).sum::<usize>();
    out.append(&mut w.lines);
    *before = at.checked_sub(1).and_then(|i| nodes.get(i));
    *list = last_block(nodes, from, at, *list);
    at
}

/// The rounds of the group at `from`, the C2-W-146 pair rounds, the verbatim references and the authored blocks.
fn write_group_rounds<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    first: bool,
    reported: usize,
    reads: GroupReads<'_>,
) -> usize {
    let nodes = children(doc);
    let mut at = repair_group(w, doc, from, first, reads);
    // C2-W-146: test the written text with the five pair rules and `unattached-caption`, and reparse each escape round.
    for _ in 0..16 {
        if w.group_certificate == GroupCertificate::PlainRows {
            break;
        }
        #[cfg(test)]
        PAIR_SCANS.with(|count| count.set(count.get() + 1));
        let asked = pairs::asked(w, nodes.slice(from, at).unwrap_or_else(Arr::empty));
        if asked.is_empty() {
            break;
        }
        let saved_lines = w.lines.clone();
        // Only the group's entries: a copy of the whole map made a document of many groups quadratic.
        let saved_escapes = group_escapes(w, nodes.slice(from, at).unwrap_or_else(Arr::empty));
        let saved_losses = w.sp.losses.len();
        pairs::apply(w, &asked);
        let next = repair_group(w, doc, from, first, reads);
        if w.sp.losses.len() > saved_losses {
            let group = nodes.slice(from, at.max(next)).unwrap_or_else(Arr::empty);
            for n in &group_ids(w, group) {
                w.sp.escapes.remove(n);
            }
            w.sp.escapes.extend(saved_escapes);
            w.lines = saved_lines;
            w.sp.losses.truncate(saved_losses);
            break;
        }
        at = next;
    }
    let group = nodes.slice(from, at).unwrap_or_else(Arr::empty);
    take_verbatim_references(w, group, (first, reported), reads);
    take_authored_blocks(w, group, (first, reported), reads);
    at
}

/// Whether `node` is written into one group with the block `before` above it.
fn joins_group(w: &mut Writer<'_>, before: V<'_>, node: V<'_>) -> bool {
    if kind(node) == NodeKind::Paragraph {
        // C2-W-154: the paragraph below the container reads back only in its context, and one without a
        // spelling is reported alone.
        return w
            .below_list
            .get(&id(node))
            .map_or(kind(before) == NodeKind::DefinitionList, |b| {
                *b != state::Below::Unspellable
            });
    }
    kind(node) == NodeKind::Comment
        && blocks::blank_lines_between(w, before, None, node, false) == 0
}

/// `prior` is the last block of the group before `at` that is no comment, and `following` the block behind the
/// comment lines after `at`.
fn is_bridged<'a>(
    w: &Writer<'_>,
    nodes: Arr<'a>,
    prior: Option<V<'a>>,
    at: usize,
    following: Option<V<'a>>,
) -> bool {
    let Some(prior) = prior else {
        return false;
    };
    if !matches!(
        kind(prior),
        NodeKind::List | NodeKind::DefinitionList | NodeKind::Footnote
    ) {
        return false;
    }
    let node = nodes.get(at);
    let following = if node.is_some_and(|n| kind(n) == NodeKind::Comment) {
        following
    } else {
        node
    };
    !blocks::following_attributes(w, following).is_empty()
}

fn group_end(w: &mut Writer<'_>, nodes: Arr<'_>, from: usize) -> usize {
    let mut end = from + 1;
    // Kept as the group grows, so a run of comments is walked once rather than once per comment.
    let mut prior = nodes.get(from).filter(|n| kind(*n) != NodeKind::Comment);
    let mut after = 0;
    while let (Some(before), Some(node)) = (nodes.get(end - 1), nodes.get(end)) {
        if after <= end {
            after = blocks::comment_lines_end(nodes, end);
        }
        let bridged = is_bridged(w, nodes, prior, end, nodes.get(after));
        let hoisted = kind(node) == NodeKind::Comment && bridged;
        let belongs = kind(before) == NodeKind::Comment && bridged;
        if !hoisted && !belongs && !joins_group(w, before, node) {
            break;
        }
        if kind(node) != NodeKind::Comment {
            prior = Some(node);
        }
        end += 1;
    }
    end
}

fn reset_lines(w: &mut Writer<'_>) {
    // The glue depends on the form of the node before, so the next write decides it again (carve#6420).
    for n in w.glued.drain() {
        if w.forms.get(&n) == Some(&1) {
            w.forms.remove(&n);
        }
    }
    w.lines.clear();
    w.lead = None;
    w.lead_skip = 0;
    w.bare_dot_head = None;
    w.prewritten = None;
    w.clear_starts();
    w.raw_refs.clear();
}

/// C2-W-075: a pass settles the group where it reports no loss, or only the loss of a node with no spelling
/// whose content reads back (C2-A-175).
fn group_source(w: &Writer<'_>, first: bool) -> String {
    let mut src = String::with_capacity(w.lines.iter().map(|l| l.len() + 1).sum::<usize>() + 1);
    if !first {
        src.push('\n');
    }
    for line in &w.lines {
        src.push_str(line);
        src.push('\n');
    }
    src
}

fn repair_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    from: usize,
    first: bool,
    reads: GroupReads<'_>,
) -> usize {
    stage_b::repair_group(w, doc, from, first, reads)
}

fn group_ids(w: &Writer<'_>, group: Arr<'_>) -> Vec<usize> {
    let mut ids = Vec::new();
    for node in group {
        node_ids(node, &mut ids);
    }
    let stand_ins: Vec<usize> = ids
        .iter()
        .filter_map(|n| w.stand_ins.get(n))
        .flat_map(|roles| roles.values().map(|n| id(*n)))
        .collect();
    ids.extend(stand_ins);
    ids
}

fn group_escapes(w: &Writer<'_>, group: Arr<'_>) -> Vec<(usize, Vec<usize>)> {
    if w.sp.escapes.is_empty() {
        return Vec::new();
    }
    group_ids(w, group)
        .iter()
        .filter_map(|n| w.sp.escapes.get(n).map(|e| (*n, e.clone())))
        .collect()
}

/// The repair state of a group before its rounds, for the C2-W-088 fallback:
/// only the entries of the group's nodes and their stand-ins, so a document
/// of many groups stays linear.
struct SavedGroup<'t> {
    lines: Vec<String>,
    /// `None` where no entry or stand-in existed to save: `restore` reads the group itself.
    ids: Option<Vec<usize>>,
    escapes: Vec<(usize, Vec<usize>)>,
    attempts: Vec<(usize, state::Attempt<'t>)>,
    lost: Vec<usize>,
    lost_keys: Vec<(usize, Vec<String>)>,
    forms: Vec<(usize, u32)>,
    round_forms: Vec<usize>,
    glued: Vec<usize>,
    braced_anyway: Vec<usize>,
    blank_first: bool,
}

fn node_ids(v: V<'_>, out: &mut Vec<usize>) {
    if let V::Json(value) = v {
        json_node_ids(value, out);
    } else if let V::Imp(value) = v {
        json_node_ids(value, out);
    } else if let V::Pos(_) | V::Attrs(_) | V::Marker(_) | V::Task(_) = v {
        // Only scalars and arrays of strings below.
        out.push(id(v));
    } else if let Some(items) = v.as_array() {
        for item in items {
            node_ids(item, out);
        }
    } else if v.is_object() {
        out.push(id(v));
        v.each(&mut |_, value| node_ids(value, out));
    }
}

/// [`node_ids`] of a JSON value, walked without the view.
fn json_node_ids<J: crate::view::JsonTree>(value: &J, out: &mut Vec<usize>) {
    if let Some(items) = value.items() {
        for item in items {
            json_node_ids(item, out);
        }
    } else if let Some(entries) = value.entries() {
        out.push(id(value.view()));
        entries.for_each(|(_, item)| json_node_ids(item, out));
    }
}

/// The [`node_ids`] of `group`, kept for the last group: the tree does not change while a group is written.
fn group_node_ids(w: &Writer<'_>, group: Arr<'_>) -> std::rc::Rc<Vec<usize>> {
    let key = (
        group.first().map_or(0, id),
        group.last().map_or(0, id),
        group.len(),
    );
    let mut kept = w.group_ids.borrow_mut();
    if kept.0 != key {
        let mut ids = Vec::new();
        for node in group {
            node_ids(node, &mut ids);
        }
        *kept = (key, std::rc::Rc::new(ids));
    }
    std::rc::Rc::clone(&kept.1)
}

impl<'t> SavedGroup<'t> {
    fn new(w: &Writer<'t>, group: Arr<'_>) -> Self {
        let nothing_saved = w.stand_ins.is_empty()
            && w.sp.escapes.is_empty()
            && w.sp.attempts.is_empty()
            && w.sp.lost.is_empty()
            && w.sp.lost_keys.is_empty()
            && w.forms.is_empty()
            && w.round_forms.is_empty()
            && w.glued.is_empty()
            && w.braced_anyway.is_empty();
        let mut ids = if nothing_saved {
            Vec::new()
        } else {
            group_node_ids(w, group).to_vec()
        };
        let stand_ins: Vec<usize> = ids
            .iter()
            .filter_map(|n| w.stand_ins.get(n))
            .flat_map(|roles| roles.values().map(|n| id(*n)))
            .collect();
        ids.extend(stand_ins);
        let take = |n: &usize| *n;
        // An empty map holds no entry of the group: skip its lookups.
        let some = |empty: bool| if empty { &[][..] } else { ids.as_slice() };
        Self {
            lines: w.lines.clone(),
            escapes: some(w.sp.escapes.is_empty())
                .iter()
                .filter_map(|n| w.sp.escapes.get(n).map(|e| (take(n), e.clone())))
                .collect(),
            attempts: some(w.sp.attempts.is_empty())
                .iter()
                .filter_map(|n| w.sp.attempts.get(n).map(|a| (take(n), a.clone())))
                .collect(),
            lost: some(w.sp.lost.is_empty())
                .iter()
                .copied()
                .filter(|n| w.sp.lost.contains(n))
                .collect(),
            lost_keys: some(w.sp.lost_keys.is_empty())
                .iter()
                .filter_map(|n| w.sp.lost_keys.get(n).map(|k| (take(n), k.clone())))
                .collect(),
            forms: some(w.forms.is_empty())
                .iter()
                .filter_map(|n| w.forms.get(n).map(|f| (take(n), *f)))
                .collect(),
            round_forms: some(w.round_forms.is_empty())
                .iter()
                .copied()
                .filter(|n| w.round_forms.contains(n))
                .collect(),
            glued: some(w.glued.is_empty())
                .iter()
                .copied()
                .filter(|n| w.glued.contains(n))
                .collect(),
            braced_anyway: some(w.braced_anyway.is_empty())
                .iter()
                .copied()
                .filter(|n| w.braced_anyway.contains(n))
                .collect(),
            blank_first: w.blank_first,
            ids: (!nothing_saved).then_some(ids),
        }
    }

    fn restore(self, w: &mut Writer<'t>, losses: usize, group: Arr<'_>) {
        // Stand-ins made during the rounds belong to the group too.
        let fresh = group_node_ids(w, group);
        let mut ids = self.ids.unwrap_or_else(|| fresh.to_vec());
        let stand_ins: Vec<usize> = fresh
            .iter()
            .filter_map(|n| w.stand_ins.get(n))
            .flat_map(|roles| roles.values().map(|n| id(*n)))
            .collect();
        ids.extend(stand_ins);
        // An empty map holds no entry of the group: skip its lookups.
        for n in &ids {
            if !w.sp.escapes.is_empty() {
                w.sp.escapes.remove(n);
            }
            if !w.sp.attempts.is_empty() {
                w.sp.attempts.remove(n);
            }
            if !w.sp.lost.is_empty() {
                w.sp.lost.remove(n);
            }
            if !w.sp.lost_keys.is_empty() {
                w.sp.lost_keys.remove(n);
            }
            if !w.forms.is_empty() {
                w.forms.remove(n);
            }
            if !w.round_forms.is_empty() {
                w.round_forms.remove(n);
            }
            if !w.glued.is_empty() {
                w.glued.remove(n);
            }
            if !w.braced_anyway.is_empty() {
                w.braced_anyway.remove(n);
            }
        }
        w.sp.escapes.extend(self.escapes);
        w.sp.attempts.extend(self.attempts);
        w.sp.lost.extend(self.lost);
        w.sp.lost_keys.extend(self.lost_keys);
        w.forms.extend(self.forms);
        w.round_forms.extend(self.round_forms);
        w.glued.extend(self.glued);
        w.braced_anyway.extend(self.braced_anyway);
        w.lines = self.lines;
        w.sp.losses.truncate(losses);
        w.blank_first = self.blank_first;
    }
}

/// C2-W-133: one repair budget for the whole document, `len` the characters of the document as written.
fn repair_budget(len: usize) -> usize {
    WORK_FLOOR.max(len.saturating_mul(WORK_FACTOR))
}

/// The length of a supplied tree as written, over-estimated: every string twice, a few characters per value.
fn written_estimate(v: V<'_>) -> usize {
    if let V::Json(value) = v {
        return json_estimate(value);
    }
    if let Some(s) = v.as_str() {
        return s.len().saturating_mul(2).saturating_add(2);
    }
    let mut sum: usize = 2;
    if let Some(items) = v.as_array() {
        for item in items {
            sum = sum.saturating_add(written_estimate(item));
        }
    } else if v.is_object() {
        v.each(&mut |_, value| sum = sum.saturating_add(written_estimate(value)));
    }
    sum
}

/// [`written_estimate`] of a JSON value, walked without the view.
fn json_estimate(value: &Value) -> usize {
    match value {
        Value::String(s) => s.len().saturating_mul(2).saturating_add(2),
        Value::Array(items) => items.iter().fold(2, |sum: usize, item| {
            sum.saturating_add(json_estimate(item))
        }),
        Value::Object(map) => map.values().fold(2, |sum: usize, item| {
            sum.saturating_add(json_estimate(item))
        }),
        _ => 2,
    }
}

const WORK_FACTOR: usize = 1000;
const WORK_FLOOR: usize = 24_000_000;
fn refuse_repair(w: &mut Writer<'_>, node: V<'_>) {
    w.sp.losses.push(state::Loss {
        code: "writer-refused",
        message: "the writer could not complete its repair for this block".into(),
        node: Some(id(node)),
        step: None,
        at: None,
    });
}

#[derive(Clone, Copy)]
struct GroupReads<'s> {
    kept: &'s typed_arena::Arena<Chunk>,
    reads: &'s Reads<'s>,
}

impl GroupReads<'_> {
    /// `then` of the parse of `text`, read through the kept parses and counted as a parse.
    fn read<R>(
        self,
        w: &mut Writer<'_>,
        text: String,
        then: impl FnOnce(&mut Writer<'_>, V<'_>) -> R,
    ) -> R {
        let round = Round {
            chunks: self.kept,
            reads: self.reads,
            last: None,
            try_authored: false,
            source: None,
            equal: false,
        };
        round.read(w, text, |w, _, parsed| then(w, parsed))
    }
}

/// The parses of the rounds by their text: a write the rounds try again reads as before.
#[derive(Default)]
struct Reads<'k> {
    /// Searched in order while short; the map holds them all once it is not.
    list: std::cell::RefCell<Vec<(&'k str, V<'k>)>>,
    parsed: std::cell::RefCell<std::collections::HashMap<&'k str, V<'k>>>,
    /// The characters of the chunks held by the arena these parses live in.
    chars: std::cell::Cell<usize>,
    /// `chars` when the current group started.
    base: std::cell::Cell<usize>,
    /// Whether a parse reads back as the group, by the parse's source, the group's first node and length, and
    /// whether span marks are compared.
    equal: std::cell::RefCell<AddrMap<(usize, usize, usize, bool), bool>>,
}

const LISTED_READS: usize = 8;

impl<'k> Reads<'k> {
    /// The characters the current group added.
    fn added(&self) -> usize {
        self.chars.get() - self.base.get()
    }

    fn get(&self, text: &str) -> Option<(&'k str, V<'k>)> {
        let list = self.list.borrow();
        if list.len() <= LISTED_READS {
            return list.iter().find(|(source, _)| *source == text).copied();
        }
        let (&source, &parsed) = self.parsed.borrow().get_key_value(text)?;
        Some((source, parsed))
    }

    fn insert(&self, source: &'k str, parsed: V<'k>) {
        let mut list = self.list.borrow_mut();
        list.push((source, parsed));
        if list.len() > LISTED_READS {
            let mut map = self.parsed.borrow_mut();
            if map.is_empty() {
                map.extend(list.iter().copied());
            } else {
                map.insert(source, parsed);
            }
        }
    }
}

/// The characters of parses the rounds of one group add to those kept to read again; the rounds past it keep
/// theirs for one round only.
const MAX_KEPT_READ_CHARS: usize = 1 << 18;

/// The parses of one repair round: the last one is read by the loss report and the prune.
struct Round<'s> {
    chunks: &'s typed_arena::Arena<Chunk>,
    reads: &'s Reads<'s>,
    last: Option<V<'s>>,
    /// The first parse of this round can settle an authored paragraph.
    try_authored: bool,
    /// The source `last` was parsed from.
    source: Option<&'s str>,
    /// The last read-back parse was already proved equal to the group.
    equal: bool,
}

impl<'s> Round<'s> {
    fn known(&self, w: &mut Writer<'_>, text: &str) -> Option<(&'s str, V<'s>)> {
        let (source, parsed) = self.reads.get(text)?;
        count_read(w, source);
        Some((source, parsed))
    }

    fn keeps(&self, text: &str) -> bool {
        self.reads.added().saturating_add(text.len()) <= MAX_KEPT_READ_CHARS
    }

    fn alloc(&self, text: String) -> &'s Chunk {
        self.reads
            .chars
            .set(self.reads.chars.get().saturating_add(text.len()));
        self.chunks.alloc(Chunk::new(text))
    }

    /// The parse of `text`, counted toward the repair limit whether or not it was read before.
    fn parse(&self, w: &mut Writer<'_>, text: String) -> (&'s str, V<'s>) {
        if let Some(read) = self.known(w, &text) {
            return read;
        }
        let chunk = self.alloc(text);
        let parsed = chunk.parse(w);
        self.reads.insert(chunk.text(), parsed);
        (chunk.text(), parsed)
    }

    /// `then` of the parse of `text`; past the kept characters the parse is dropped behind it.
    fn read<R>(
        &self,
        w: &mut Writer<'_>,
        text: String,
        then: impl FnOnce(&mut Writer<'_>, &str, V<'_>) -> R,
    ) -> R {
        if let Some((source, parsed)) = self.known(w, &text) {
            return then(w, source, parsed);
        }
        if self.keeps(&text) {
            let (source, parsed) = self.parse(w, text);
            return then(w, source, parsed);
        }
        let chunk = Chunk::new(text);
        let parsed = chunk.parse(w);
        then(w, chunk.text(), parsed)
    }
}

/// A parse taken again, counted as the parse was.
fn count_read(w: &mut Writer<'_>, text: &str) {
    w.parses += 1;
    w.work_chars = w.work_chars.saturating_add(text.len());
}

fn compare_group<'t>(
    w: &mut Writer<'t>,
    doc: N<'t>,
    group: Arr<'t>,
    first: bool,
    round: &mut Round<'_>,
) -> Check<'t> {
    #[cfg(test)]
    REPAIR_PARSES.with(|count| count.set(count.get() + 1));
    let (source, parsed) = round.parse(w, group_source(w, first));
    round.last = Some(parsed);
    round.source = Some(source);
    let mut c = Check {
        procedure: check::RepairProcedure::StageB,
        source: Some(source.to_string()),
        identity_v1: w.identity_v1.then_some(()),
        ..Check::default()
    };
    let actual = children(parsed);
    let asked = (
        source.as_ptr() as usize,
        group.first().map_or(0, id),
        group.len(),
        w.unmarked,
    );
    let known = round.reads.equal.borrow().get(&asked).copied();
    round.equal = known.unwrap_or_else(|| {
        let equal = group.len() == actual.len()
            && group.iter().zip(actual).all(|(expected, read_back)| {
                if w.unmarked {
                    node::unmarked_trees_equal(expected, read_back)
                } else {
                    node::trees_equal(expected, read_back)
                }
            });
        round.reads.equal.borrow_mut().insert(asked, equal);
        equal
    });
    if !round.equal {
        check::count_open_above(w, group);
        compare_blocks(w, &mut c, group, actual, doc);
    }
    // With no reported construct or escape, the first spelling offers no
    // missing opener for the authored shortcut to recover.
    if !round.equal
        && round.try_authored
        && c.constructs.len() <= 1
        && (!c.constructs.is_empty() || !c.escapes.is_empty())
    {
        round.try_authored = false;
        if let Some(lines) = counter::authored_capped_paragraph(
            w,
            doc,
            group,
            parsed,
            first,
            GroupReads {
                kept: round.chunks,
                reads: round.reads,
            },
        ) {
            w.lines = lines;
            w.authored_counter_settled = true;
            round.equal = true;
            return Check::default();
        }
    }
    escape_openers(w, &mut c, parsed, if first { 1 } else { 2 });
    c
}
fn written_text<'t>(w: &mut Writer<'t>, group: Arr<'t>, first: bool) -> String {
    w.lines.clear();
    w.lead = None;
    w.lead_skip = 0;
    w.clear_starts();
    blocks::write_blocks(w, group, "", 0, false);
    group_source(w, first)
}

/// Whether the parse `doc` holds the blocks of `group`.
fn reads_as(w: &Writer<'_>, group: Arr<'_>, doc: V<'_>) -> bool {
    let parsed = children(doc);
    parsed.len() == group.len() && group.iter().zip(parsed).all(|(e, a)| writer_equal(w, e, a))
}

fn escape_kinds<'t>(w: &mut Writer<'t>, c: &mut Check<'t>, group: Arr<'t>) {
    let trials: HashSet<(usize, usize)> = c.trials.iter().map(|(n, at)| (id(n), *at)).collect();
    // CC-1568: a backslash of a C2-W-125 closer repair gives no kind.
    let reported: Vec<(N<'t>, usize)> = c
        .escapes
        .iter()
        .filter(|(n, at)| {
            let key = (id(n), *at);
            (!trials.contains(&key) || text(*n).as_bytes().get(*at) == Some(&b'`'))
                && !c.own_escapes.contains(&key)
                && (!c.closers.contains(&key) || {
                    w.closer_kinds_asked.set(true);
                    w.closer_kinds
                })
        })
        .copied()
        .collect();
    if reported.is_empty() {
        return;
    }
    let blocks = kinds::KindBlocks::new(w, group);
    // A comment closer may be reported while the same round repairs its
    // opener. Once the opening brace is escaped, the closer is ordinary text;
    // it does not report an independent `#` or `%` kind (C2-W-088).
    let comment_openers = reported_comment_openers(&blocks, &reported);
    let mut done = HashSet::new();
    let mut bracket_reported = false;
    for (node, at) in reported {
        let Some(block) = blocks.block_of(node) else {
            continue;
        };
        if reported_comment_closer(&comment_openers, block, node, at) {
            c.drop_escapes(id(node), at);
            continue;
        }
        let line = c.line_escapes.contains(&(id(node), at)) || blocks.starts_line_brace(node, at);
        let Some(key) = blocks.key(node, at, line) else {
            continue;
        };
        if !done.insert((block, key.clone())) {
            continue;
        }
        bracket_reported |= key == "[";
        let star = key == "*" && !blocks.has_reference(block);
        for (n, offset) in blocks.openers(block, &key) {
            w.reported_openers.insert((id(n), offset));
            if star {
                w.reported_stars.insert((id(n), offset));
            }
            escape_at(w, c, n, offset);
        }
    }
    w.bracket_kind_reported |= bracket_reported;
}

fn reported_comment_openers<'t>(
    blocks: &kinds::KindBlocks<'t>,
    reported: &[(N<'t>, usize)],
) -> HashSet<(usize, u8)> {
    reported
        .iter()
        .filter_map(|(node, at)| {
            let mark = match blocks.key(*node, *at, false)?.as_str() {
                "{#" => b'#',
                "{%" => b'%',
                _ => return None,
            };
            Some((blocks.block_of(*node)?, mark))
        })
        .collect()
}

fn reported_comment_closer(
    openers: &HashSet<(usize, u8)>,
    block: usize,
    node: N<'_>,
    at: usize,
) -> bool {
    let value = text(node).as_bytes();
    value.get(at).is_some_and(|&mark| {
        matches!(mark, b'#' | b'%')
            && value.get(at + 1) == Some(&b'}')
            && openers.contains(&(block, mark))
    })
}

#[cfg(test)]
mod comment_kind_test {
    use super::*;

    #[test]
    fn comment_opener_split_across_text_nodes_keeps_one_kind() {
        for mark in ["#", "%"] {
            let values = [
                serde_json::json!({"type": "text", "value": "{"}),
                serde_json::json!({"type": "text", "value": mark}),
                serde_json::json!({"type": "soft_break"}),
                serde_json::json!({"type": "text", "value": format!("{mark}}}")}),
            ];
            let nodes: Vec<_> = values.iter().map(V::Json).collect();
            let blocks = kinds::KindBlocks::content(&nodes);
            let [opener_value, _, _, closer_value] = &values;
            let opener = V::Json(opener_value);
            let closer = V::Json(closer_value);
            let reported = [(opener, 0), (closer, 0)];
            let openers = reported_comment_openers(&blocks, &reported);
            assert!(reported_comment_closer(&openers, 0, closer, 0));
        }
    }
}

fn writer_equal(w: &Writer<'_>, expected: V<'_>, actual: V<'_>) -> bool {
    if node::trees_equal(expected, actual)
        || extension::source_core_equivalent(w, expected, Some(actual))
    {
        return true;
    }
    // C2-I-036, C2-W-117: the writer leaves the attributes of a no-host atom out and reports them.
    if node::holds_atom_attributes(expected) {
        let bare = node::without_atom_attributes(expected);
        return writer_equal(w, (&bare).into(), actual);
    }
    if !node::holds_standard_data(expected, w.identity_v1) {
        return cores_equal(w, expected, actual);
    }
    let plain = node::without_standard_data(expected, w.identity_v1);
    node::trees_equal(&plain, actual) || cores_equal(w, (&plain).into(), actual)
}

fn cores_equal(w: &Writer<'_>, expected: V<'_>, actual: V<'_>) -> bool {
    extension::with_core_sources(w, expected).is_some_and(|e| node::trees_equal(&e, actual))
}

/// C2-W-011: a block that the rounds let pass and that reads back as another tree is reported.
/// `parsed` is the last read-back parse of the group.
fn report_unread(w: &mut Writer<'_>, group: Arr<'_>, parsed: Option<V<'_>>) {
    let parsed: Arr<'_> = parsed.map_or_else(Arr::empty, children);
    let unread = (0..group.len().max(parsed.len())).find(|&at| {
        !matches!((parsed.get(at), group.get(at)), (Some(block), Some(e)) if writer_equal(w, e, block))
    });
    let Some(at) = unread else { return };
    let Some(n) = group.get(at.min(group.len().saturating_sub(1))) else {
        return;
    };
    let n = parsed.get(at).map_or(n, |block| unread_node(w, n, block));
    lose(w, n, None);
}

/// The first child or title node of `expected` that does not read back as its place in `actual`, at any depth
/// (C2-W-124).
fn unread_node<'t>(w: &Writer<'_>, expected: V<'t>, actual: V<'_>) -> V<'t> {
    let (mut node, mut read) = (expected, Some(actual));
    while let Some(r) = read.filter(|r| kind(*r) == kind(node)) {
        let mut slots = Vec::new();
        node::for_each_slot(r, false, &mut |kids, step, _| {
            slots.push((step.to_string(), kids));
        });
        let mut next = None;
        node::for_each_slot(node, false, &mut |kids, step, _| {
            if next.is_some() {
                return;
            }
            let read_kids = slots.iter().find(|(s, _)| s == step).map(|(_, k)| *k);
            // Where the parse joined the slot into one text, no single child is the node that did not read back.
            let joined = read_kids.filter(|k| k.len() == 1).and_then(Arr::first);
            if kids.len() > 1 && joined.is_some_and(|t| kind(t) == NodeKind::Text) {
                next = Some(None);
                return;
            }
            next = kids.iter().enumerate().find_map(|(at, child)| {
                let candidate = read_kids.and_then(|k| k.get(at));
                (!candidate.is_some_and(|c| writer_equal(w, child, c)))
                    .then_some(Some((child, candidate)))
            });
        });
        let Some(Some((child, candidate))) = next else {
            break;
        };
        node = child;
        read = candidate;
    }
    node
}

#[cfg(test)]
mod authored_fallback_test {
    use super::*;

    #[test]
    fn format_plain_reads_its_body_for_the_authored_fallback() {
        let body = "[a *[a][]*[x]: /u\n".repeat(122);
        assert_eq!(format_plain(&body).as_deref(), Some(body.as_str()));
    }
}

#[cfg(test)]
mod repair_limit_test {
    use super::*;

    #[test]
    fn exhausted_repair_budget_reports_writer_refused() {
        let pool = typed_arena::Arena::new();
        let mut writer = Writer::new(&pool, false);
        writer.lines.push("x".into());
        let group = [
            serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "x"}]}),
        ];
        writer.work_limit = 0;
        writer.work_cap = 0;
        assert!(!stage_b::may_parse(&mut writer, Arr::Json(&group), true));
        assert_eq!(
            writer.sp.losses.first().map(|loss| loss.code),
            Some("writer-refused")
        );
    }

    #[test]
    fn budget_does_not_grow_with_the_written_length() {
        let pool = typed_arena::Arena::new();
        let mut writer = Writer::new(&pool, false);
        writer.work_limit = 3;
        writer.work_cap = 3;
        writer.written_chars = 40_000;
        writer.lines.push("xyz".into());
        let group = [
            serde_json::json!({"type": "paragraph", "children": [{"type": "text", "value": "xyz"}]}),
        ];
        assert!(!stage_b::may_parse(&mut writer, Arr::Json(&group), true));
        assert_eq!(writer.work_limit, 3);
    }
}

#[cfg(test)]
mod json_facts_tests {
    use super::{
        JsonFacts, has_adjacent_plain_text, has_attribute_lines, json_estimate, pairs, spans, trim,
    };
    use serde_json::{Value, json};

    fn trees() -> Vec<Value> {
        let text = include_str!("../../spec-conformance/clause-cases.json");
        let mut de = serde_json::Deserializer::from_str(text);
        de.disable_recursion_limit();
        let cases: Value = serde::Deserialize::deserialize(&mut de).unwrap_or_default();
        let mut out = vec![
            json!({"type": "document", "children": [{"type": "paragraph", "attrs":
                {"keyValues": [["k", "a\nb"]]}, "children": [{"type": "text", "value": "x *y "}]}]}),
            json!({"type": "table_cell", "colspan": 2, "children": []}),
            json!({"type": "paragraph", "children": [{"type": "text", "value": "a"},
                {"type": "text", "value": "b"}]}),
            json!({"type": "table_cell", "rowspan": "3", "data": {"type": "text", "value": "\t"}}),
        ];
        let opts = crate::api::Options::default();
        for case in cases
            .get("cases")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(input) = case.get("input").and_then(Value::as_str)
                && let Ok(tree) = crate::api::parse(input, &opts)
                && let Ok(value) = tree.value()
            {
                out.push(value);
            }
            if let Some(html) = case.pointer("/expected/html").and_then(Value::as_str)
                && let Ok(imported) = crate::import::import_html(html, false, true)
            {
                out.push(imported.tree.into_json());
            }
        }
        out
    }

    #[test]
    fn one_walk_reads_what_each_check_reads() {
        let trees = trees();
        assert!(trees.len() > 1000, "{}", trees.len());
        for tree in &trees {
            let facts = JsonFacts::of(tree);
            assert_eq!(facts.attribute_lines, has_attribute_lines(tree), "{tree}");
            assert_eq!(
                facts.adjacent_plain_text,
                has_adjacent_plain_text(tree),
                "{tree}"
            );
            assert_eq!(facts.spaced_text, trim::has_spaced_text(tree), "{tree}");
            assert_eq!(facts.mark_text, pairs::json_has_mark_text(tree), "{tree}");
            assert_eq!(facts.counts, spans::json_has_counts(tree), "{tree}");
            assert_eq!(facts.estimate, json_estimate(tree), "{tree}");
            let caret = super::check::holds_caret_link(crate::view::V::Json(tree));
            assert!(facts.caret_link || !caret, "{tree}");
            assert_eq!(facts.span_marks, marked_cell(tree), "{tree}");
            let fields = |f: JsonFacts| {
                (
                    f.attribute_lines,
                    f.adjacent_plain_text,
                    f.spaced_text,
                    f.mark_text,
                    f.counts,
                    f.caret_link,
                    f.span_marks,
                    f.estimate,
                )
            };
            let imported = crate::shared_value::Value::from(tree.clone());
            let checked = JsonFacts::checked(&imported, usize::MAX, |_| (false, false));
            assert_eq!(checked.map(fields), Some(fields(facts)), "{tree}");
        }
    }

    fn marked_cell(v: &Value) -> bool {
        match v {
            Value::Array(items) => items.iter().any(marked_cell),
            Value::Object(m) => {
                (m.get("type") == Some(&json!("table_cell")) && m.contains_key("span"))
                    || m.values().any(marked_cell)
            }
            _ => false,
        }
    }

    #[test]
    fn the_checked_walk_refuses_past_the_nesting_limit() {
        let nested = |depth: usize| {
            let mut v = json!({"type": "text", "value": "x"});
            for _ in 0..depth {
                v = json!({"type": "block_quote", "children": [v]});
            }
            v
        };
        let quotes = |kind: &str| (kind == "block_quote", false);
        let imported = |depth| crate::shared_value::Value::from(nested(depth));
        assert!(JsonFacts::checked(&imported(3), 3, quotes).is_some());
        assert!(JsonFacts::checked(&imported(4), 3, quotes).is_none());
    }
}

#[cfg(test)]
mod break_after_break_test {
    use super::{Settings, parse_plain, write_value};
    use serde_json::{Value, json};

    fn inlines(count: usize, first: &str) -> Value {
        let mut kids = vec![json!({"type":"text","value":"Note"})];
        kids.extend((0..count).map(|k| json!({"type": if k == 0 { first } else { "soft_break" }})));
        kids.push(json!({"type":"text","value":"A note."}));
        Value::Array(kids)
    }

    fn losses(doc: &Value) -> Vec<String> {
        write_value(doc, &Settings::default())
            .1
            .iter()
            .map(|e| format!("{} {}", e.code, e.path.as_deref().unwrap_or("")))
            .collect()
    }

    #[test]
    fn note_tree_reports_each_lost_soft_break() {
        let doc = json!({"type":"document","astVersion":"3.0","children":[{"type":"paragraph","children":inlines(3, "soft_break")}]});
        let (out, entries) = write_value(&doc, &Settings::default());
        assert_eq!(out, "Note\n\n\nA note.\n");
        let got: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    e.code.as_str(),
                    e.channel.as_str(),
                    e.severity.as_str(),
                    e.path.as_deref(),
                    e.message.as_str(),
                )
            })
            .collect();
        let message = "Carve source cannot spell a soft_break node here";
        assert_eq!(
            got,
            [
                (
                    "structure-unspellable",
                    "render-loss",
                    "warning",
                    Some("/children/0/children/2"),
                    message
                ),
                (
                    "structure-unspellable",
                    "render-loss",
                    "warning",
                    Some("/children/0/children/3"),
                    message
                ),
            ]
        );
    }

    #[test]
    fn one_entry_per_soft_break_behind_a_break() {
        for (src, at) in [
            ("Note\n", "/children/0"),
            ("- Note\n", "/children/0/children/0/children/0"),
            ("> Note\n", "/children/0/children/0"),
        ] {
            for first in ["soft_break", "hard_break"] {
                for count in 1..=6 {
                    let mut doc = parse_plain(src).unwrap_or_default();
                    if let Some(kids) = doc.pointer_mut(&format!("{at}/children")) {
                        *kids = inlines(count, first);
                    }
                    let expected: Vec<_> = (1..count)
                        .map(|k| format!("structure-unspellable {at}/children/{}", k + 1))
                        .collect();
                    assert_eq!(losses(&doc), expected, "{src:?} {first} {count}");
                }
            }
        }
    }

    #[test]
    fn inside_emphasis_the_loss_is_the_soft_break() {
        let mut doc = parse_plain("Note\n").unwrap_or_default();
        if let Some(kids) = doc.pointer_mut("/children/0/children") {
            *kids = json!([{"type":"text","value":"A "}, {"type":"emphasis","children":inlines(2, "soft_break")}]);
        }
        let (out, _) = write_value(&doc, &Settings::default());
        assert_eq!(out, "A /Note\n\nA note./\n");
        assert_eq!(
            losses(&doc),
            ["structure-unspellable /children/0/children/1/children/2"]
        );
    }
}
