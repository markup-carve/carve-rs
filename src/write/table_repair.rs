//! C2-W-067, C2-W-088, C2-W-117: the escape rounds judge a whole group, so a loss in one cell of a table hides a missing
//! escape in another one. The rows of a written table that do not read back as their cells can are written again on their
//! own, and content that is still gone is reported (carve-js `write-table-repair.ts`).

use super::independent_losses::node_key;
use super::node::{id, kind, places, trees_equal};
use super::stray_code::Written;
use super::{
    CodeReadback, Entry, JsonFacts, Pool, Settings, facts, in_document_order, table,
    without_live_text,
};
use crate::ast::NodeKind;
use crate::hash::{AddrMap, AddrSet};
use crate::view::V;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

mod cell_forms;
mod form_tables;
mod kept;
mod plain;
mod recorded;
mod reports;
mod row_lines;
mod written;
use cell_forms::{CellForms, Item, NodeLoss, is_blank, same_cell};
use form_tables::{
    FormRow, FormTable, Part, cell_table, cells_of, keys_of, loses_field, missing_content,
};
use kept::Kept;
pub(super) use plain::needs_repair;
use recorded::Recorded;
use reports::{FIELD, Named, STRUCTURE, Trees, entry_of, node_at};
use row_lines::RowLines;
use written::{placed_nodes, written_blocks, written_nodes};

/// The rows of the tables, by table and row index.
type Rows<T> = BTreeMap<(usize, usize), T>;

#[derive(Clone)]
struct NewRow<'t> {
    form: FormRow<'t>,
    lines: Vec<String>,
}

/// A cell as its own source reads, and that source without its pipes; `None` where it takes more than one line.
struct CellSource<'t> {
    items: Vec<Item<'t>>,
    line: Option<String>,
}

/// `source`, the written `doc`, with the table rows that now read back and a backslash at each text that a loss turned
/// into markup, and `entries` with what the tables still lose.
pub(super) fn repair_tables(
    doc: V<'_>,
    settings: &Settings,
    (source, entries): Written,
) -> Written {
    let pool = Pool::new();
    let tree = V::Json(pool.json(doc.to_value()));
    let trees = Trees::of(&pool, tree, settings.layout.as_deref());
    let mut repair = TableRepair::new(&pool, trees, settings, &entries);
    let Some(repaired) = repair.source(&source, &entries) else {
        return (without_live_text(doc, source, &entries), entries);
    };
    // The texts that the repair reports are escaped too, so this reads only the reports of the write.
    let source = if repaired.is_escaped {
        repaired.source
    } else {
        without_live_text(doc, repaired.source, &entries)
    };
    (source, repair.entries(entries, &repaired.settled))
}

/// A source after the repair.
struct Repaired {
    source: String,
    /// The nodes whose losses the new rows settle.
    settled: AddrSet<usize>,
    /// Whether [`without_live_text`] has read it.
    is_escaped: bool,
}

struct TableRepair<'t> {
    pool: &'t Pool,
    trees: Trees<'t>,
    settings: Settings,
    readback: CodeReadback,
    named: Named<'t>,
    recorded: Recorded,
    forms: CellForms<'t>,
    /// The forms of a source, whose losses are none of the tree.
    read_forms: CellForms<'t>,
    definitions: Vec<V<'t>>,
    wanted: Vec<FormTable<'t>>,
    /// The reported tables whose source has the same columns.
    same_columns: AddrSet<usize>,
    /// The cells of the repaired tables whose spans the source holds.
    held_spans: AddrSet<usize>,
    /// The losses that this pass found, in the order it found them.
    added: Vec<NodeLoss<'t>>,
}

impl<'t> TableRepair<'t> {
    fn new(pool: &'t Pool, trees: Trees<'t>, settings: &Settings, entries: &[Entry]) -> Self {
        let named = Named::of(&trees, entries);
        let forms = CellForms::new(pool, Some(&named));
        Self {
            pool,
            settings: Settings {
                layout: None,
                source: None,
                fallback_source: None,
                text_at: false,
                ..settings.clone()
            },
            readback: CodeReadback::new(
                settings.scope.clone().unwrap_or_default(),
                settings.extensions.clone(),
            ),
            named,
            recorded: Recorded::of(&trees, settings.layout.as_deref()),
            trees,
            forms,
            read_forms: CellForms::new(pool, None),
            definitions: Vec::new(),
            wanted: Vec::new(),
            same_columns: AddrSet::default(),
            held_spans: AddrSet::default(),
            added: Vec::new(),
        }
    }

    /// The source with the rows that now read back; `None` where every row of `source`, whose write reports `entries`,
    /// holds what it can.
    fn source(&mut self, source: &str, entries: &[Entry]) -> Option<Repaired> {
        let read = self.tables_of(source)?;
        self.read_kept(entries);
        self.read_wanted(&read);
        if read.len() != self.wanted.len() {
            return None;
        }
        let mut failed: Rows<FormRow<'t>> = Rows::new();
        for (at, (table, other)) in self.wanted.iter().zip(&read).enumerate() {
            if table.rows.len() == other.rows.len() {
                for index in table.lossy_rows(other) {
                    if let Some((row, read)) = table.rows.get(index).zip(other.rows.get(index)) {
                        self.recorded.keep_read(row, read);
                        failed.insert((at, index), row.clone());
                    }
                }
            }
        }
        if failed.is_empty() {
            self.read_columns(&read);
            return (!self.same_columns.is_empty()).then(|| Repaired {
                source: source.into(),
                settled: AddrSet::default(),
                is_escaped: false,
            });
        }
        let rows = if self.settings.align_tables {
            // The padding of a cell is that of its column.
            let tables: BTreeSet<_> = failed.keys().map(|(at, _)| *at).collect();
            let rows = tables.into_iter().flat_map(|at| {
                let rows = self.wanted.get(at).map_or(&[][..], |table| &table.rows);
                let rows = rows.iter().cloned().enumerate();
                rows.map(move |(index, row)| ((at, index), row))
            });
            self.rewritten_once(&rows.collect())
        } else {
            self.rewritten_once(&failed)
        };
        let rows = self.better(rows, &read);
        let (source, now, kept) = self
            .placed(source, &read, rows)
            .unwrap_or_else(|| (source.to_string(), read, Rows::new()));
        let (source, now, is_escaped) = self.escaped(source, now, &failed, entries);
        let settled = self.settled(&failed, &kept, &now);
        self.read_columns(&now);
        self.report(&failed, &now);
        Some(Repaired {
            source,
            settled,
            is_escaped,
        })
    }

    /// `source`, which reads as `now`, as the write ends: where one of the rows `failed` still does not read back, the
    /// texts behind it are escaped before a report names them.
    fn escaped(
        &mut self,
        source: String,
        now: Vec<FormTable<'t>>,
        failed: &Rows<FormRow<'t>>,
        entries: &[Entry],
    ) -> (String, Vec<FormTable<'t>>, bool) {
        let is_open = failed.iter().any(|((at, index), row)| {
            let back = now.get(*at).and_then(|table| table.rows.get(*index));
            back.is_none_or(|back| !row.is_same(back))
        });
        if !is_open {
            return (source, now, false);
        }
        let escaped = without_live_text(self.trees.supplied, source.clone(), entries);
        if escaped == source {
            return (source, now, true);
        }
        match self.tables_of(&escaped) {
            Some(tables) if tables.len() == now.len() => (escaped, tables, true),
            _ => (source, now, false),
        }
    }

    /// Notes the reported tables whose source, which reads as `now`, has the same columns.
    fn read_columns(&mut self, now: &[FormTable<'t>]) {
        let mut empty = Vec::new();
        for (table, now) in self.wanted.iter().zip(now) {
            let columns = cell_forms::list_of(table.table, "columns");
            let read = cell_forms::list_of(now.table, "columns");
            let mut pairs = columns.iter().zip(read);
            if self.named.any.contains(&id(table.table))
                && columns.len() == read.len()
                && pairs.all(|(a, b)| trees_equal(a, b))
            {
                self.same_columns.insert(id(table.table));
                // The write reports an empty group that its source does not hold as a loss of the columns.
                let is_named =
                    self.named.loses(table.table, "columns") && !table.has_groups_of(now);
                let groups = cell_forms::list_of(table.table, "children").iter();
                let groups = groups.filter(|_| is_named);
                empty.extend(groups.filter(|group| {
                    kind(*group) != NodeKind::Comment
                        && cell_forms::list_of(*group, "children").is_empty()
                }));
            }
        }
        for node in empty {
            self.lose(NodeLoss { node, field: None });
        }
    }

    /// Reads what a source holds of the lost fields and of the copied extensions.
    fn read_kept(&mut self, entries: &[Entry]) {
        let samples = kept::samples(self.pool, &self.trees, entries, &self.named.whole);
        if samples.is_empty() {
            return;
        }
        let tables: Vec<_> = samples.iter().map(|sample| sample.table).collect();
        let source = self.alone(&tables, Vec::new());
        if let Some(doc) = self.readback.read(&source, self.pool) {
            self.named.kept = Kept::of(&samples, doc);
            self.forms.kept = self.named.kept.clone();
        }
    }

    /// Reads the tables of the document in their order, which its source reads as `read`, and the definitions that their
    /// cells may use.
    fn read_wanted(&mut self, read: &[FormTable<'t>]) {
        for node in written_blocks(self.trees.written, &self.named.whole) {
            match kind(node) {
                NodeKind::Table => {
                    let recorded = self.recorded.is_delimited(node).then_some("csv");
                    let table = if table::writes_delimited(node, recorded) {
                        FormTable {
                            table: node,
                            rows: Vec::new(),
                        }
                    } else {
                        FormTable::of(&mut self.forms, node, read.get(self.wanted.len()))
                    };
                    self.wanted.push(table);
                }
                NodeKind::LinkReferenceDefinition
                | NodeKind::Footnote
                | NodeKind::AbbreviationDef
                | NodeKind::CitationDefinition
                | NodeKind::SnippetDefinition => self.definitions.push(node),
                _ => {}
            }
        }
    }

    /// The tables that `source` reads as.
    fn tables_of(&mut self, source: &str) -> Option<Vec<FormTable<'t>>> {
        let doc = self.readback.read(source, self.pool)?;
        let nodes = written_blocks(doc, &AddrSet::default()).into_iter();
        let tables = nodes.filter(|node| kind(*node) == NodeKind::Table);
        let forms = &mut self.read_forms;
        let found = tables
            .map(|table| FormTable::of(forms, table, None))
            .collect();
        forms.losses.clear();
        Some(found)
    }

    /// The source of `blocks` with the recorded lines `layout` and the definitions as a document of their own.
    fn alone(&self, blocks: &[V<'t>], layout: Vec<facts::Entry>) -> String {
        let blocks = blocks.iter().chain(&self.definitions);
        let children: Vec<_> = blocks.map(|block| block.to_value()).collect();
        let mut doc = json!({"type": "document", "astVersion": "3.0", "children": children});
        if let Some(extensions) = self.trees.written.get("extensions")
            && let Some(fields) = doc.as_object_mut()
        {
            fields.insert("extensions".into(), extensions.to_value());
        }
        let settings = Settings {
            layout: (!layout.is_empty()).then_some(layout),
            ..self.settings.clone()
        };
        super::entry::write_value_with(&doc, &settings, JsonFacts::of(&doc)).0
    }

    /// The source of `tables`, written on their own, and the tables it reads as.
    fn written_alone(
        &mut self,
        tables: &[V<'t>],
        layout: Vec<facts::Entry>,
    ) -> Option<(String, Vec<FormTable<'t>>)> {
        if tables.is_empty() {
            return None;
        }
        let source = self.alone(tables, layout);
        let mut read = self.tables_of(&source)?;
        read.truncate(tables.len());
        (read.len() == tables.len()).then_some((source, read))
    }

    /// [`Self::rewritten`], where equal rows that are written on their own share one write.
    fn rewritten_once(&mut self, open: &Rows<FormRow<'t>>) -> Rows<NewRow<'t>> {
        let mut first: HashMap<String, (usize, usize)> = HashMap::new();
        let mut places = Rows::new();
        let mut own_rows: AddrMap<usize, bool> = AddrMap::default();
        for (&place, form) in open {
            let is_shared = *own_rows.entry(place.0).or_insert_with(|| {
                let table = self.wanted.get(place.0);
                !self.settings.align_tables && table.is_some_and(|table| !table.crosses_rows())
            });
            let same = if is_shared && !self.recorded.holds(form.row) {
                let key = node_key(form.row, false);
                *first.entry(key).or_insert(place)
            } else {
                place
            };
            places.insert(place, same);
        }
        let mut distinct = open.clone();
        distinct.retain(|place, _| places.get(place) == Some(place));
        let written = self.rewritten(&distinct);
        let mut rows = Rows::new();
        for (place, same) in places {
            if let Some(new) = written.get(&same)
                && let Some(own) = open.get(&place)
            {
                let mut new = new.clone();
                new.form.row = own.row;
                rows.insert(place, new);
            }
        }
        rows
    }

    /// New lines for the rows `open`, with what they read as: the row written alone; the sources of its cells, each written
    /// alone, side by side; the row with each cell as its own source reads; or the row as its own source reads. The first
    /// that reads back is taken, and side by side where none does.
    fn rewritten(&mut self, open: &Rows<FormRow<'t>>) -> Rows<NewRow<'t>> {
        let mut done = Rows::new();
        let alone = self.write(open, &mut done);
        let mut forms = open.clone();
        forms.retain(|place, _| !done.contains_key(place));
        if forms.is_empty() {
            return done;
        }
        let cells = self.cell_sources(&forms);
        let mut joined = self.joined(&forms, &cells);
        for items in forms.values_mut().flat_map(|row| &mut row.cells) {
            if let Some(cell) = cells.get(&keys_of(items)) {
                items.clone_from(&cell.items);
            }
        }
        forms.retain(|place, form| {
            let row = joined.get(place).filter(|row| form.is_same(&row.form));
            if row.is_some() {
                done.extend(joined.remove_entry(place));
            }
            !done.contains_key(place)
        });
        let mut untried = forms.clone();
        untried.retain(|place, form| open.get(place).is_none_or(|own| !own.is_same(form)));
        let read = self.write(&untried, &mut done);
        let mut rest = Rows::new();
        for (place, form) in forms {
            if done.contains_key(&place) {
                continue;
            }
            if let Some(row) = joined.remove(&place) {
                done.insert(place, row);
            } else if let Some(form) = read
                .get(&place)
                .or_else(|| alone.get(&place))
                .and_then(|read| form.as_read(read))
            {
                rest.insert(place, form);
            }
        }
        self.write(&rest, &mut done);
        done
    }

    /// Writes the rows `forms`, adds those that read back to `done` and returns what the source of each reads as.
    fn write(
        &mut self,
        forms: &Rows<FormRow<'t>>,
        done: &mut Rows<NewRow<'t>>,
    ) -> Rows<FormRow<'t>> {
        let mut parts: Vec<(usize, Part<'t>)> = Vec::new();
        let mut by_table: BTreeMap<usize, BTreeMap<usize, &FormRow<'t>>> = BTreeMap::new();
        for (&(at, index), form) in forms {
            by_table.entry(at).or_default().insert(index, form);
        }
        for (at, rows) in &by_table {
            if let Some(table) = self.wanted.get(*at) {
                parts.extend(
                    table
                        .parts(
                            self.pool,
                            rows,
                            self.settings.align_tables,
                            &self.named,
                            &self.recorded,
                        )
                        .into_iter()
                        .map(|part| (*at, part)),
                );
            }
        }
        let tables: Vec<_> = parts.iter().map(|(_, part)| part.table).collect();
        let layouts = parts.iter_mut().enumerate().flat_map(|(at, (_, part))| {
            let below = std::mem::take(&mut part.layout);
            super::trim::moved_layout(&below, |path| Some(format!("/children/{at}{path}")))
        });
        let layout = layouts.collect();
        let mut read = Rows::new();
        let Some((source, tables)) = self.written_alone(&tables, layout) else {
            return read;
        };
        let source = RowLines::of(&source);
        for ((at, part), table) in parts.iter().zip(tables) {
            if table.rows.len() != part.indexes.len() {
                continue;
            }
            let mut lines = source.rows(&table).into_iter();
            for (index, back) in part.indexes.iter().zip(table.rows) {
                let place = (*at, *index);
                let written = lines.next();
                let Some(form) = forms.get(&place) else {
                    continue;
                };
                if let Some(lines) = written
                    && form.is_same(&back)
                    && form.has_fields_of(&back, &self.named)
                {
                    let form = form.clone();
                    done.insert(place, NewRow { form, lines });
                }
                read.insert(place, back);
            }
        }
        read
    }

    /// Each distinct cell of `rows` as its own source reads.
    fn cell_sources(&mut self, rows: &Rows<FormRow<'t>>) -> HashMap<String, CellSource<'t>> {
        let mut keys = Vec::new();
        let mut tables = Vec::new();
        let mut cells = HashMap::new();
        let empty = CellSource {
            items: Vec::new(),
            line: Some(String::new()),
        };
        cells.insert(String::new(), empty);
        let mut seen = HashSet::new();
        for items in rows.values().flat_map(|row| &row.cells) {
            let key = keys_of(items);
            if !key.is_empty() && seen.insert(key.clone()) {
                keys.push(key);
                tables.push(cell_table(self.pool, items));
            }
        }
        let Some((source, read)) = self.written_alone(&tables, Vec::new()) else {
            return cells;
        };
        let source = RowLines::of(&source);
        for (key, mut table) in keys.into_iter().zip(read) {
            let lines = source.rows(&table).into_iter().next();
            let line = match lines.as_deref() {
                Some([line]) => line
                    .strip_prefix('|')
                    .and_then(|line| line.strip_suffix('|'))
                    .map(|line| line.trim_matches(is_blank).to_string()),
                _ => None,
            };
            if let [row] = table.rows.as_mut_slice()
                && let [items] = row.cells.as_mut_slice()
            {
                let items = std::mem::take(items);
                cells.insert(key, CellSource { items, line });
            }
        }
        cells
    }

    /// The rows of `rows` without fields or spans that the sources `cells`, side by side, read as.
    fn joined(
        &mut self,
        rows: &Rows<FormRow<'t>>,
        cells: &HashMap<String, CellSource<'t>>,
    ) -> Rows<NewRow<'t>> {
        let mut found = Rows::new();
        let mut lines = Vec::new();
        for (place, form) in rows {
            let sources = form.cells.iter().map(|items| {
                let cell = cells.get(&keys_of(items))?;
                cell.line.as_deref()
            });
            if !self.settings.align_tables
                && form.is_bare()
                && let Some(sources) = sources.collect::<Option<Vec<_>>>()
            {
                lines.push((place, form, format!("| {} |", sources.join(" | "))));
            }
        }
        if lines.is_empty() {
            return found;
        }
        let mut source = String::new();
        for (_, _, line) in &lines {
            source.push_str(line);
            source.push_str("\n\n");
        }
        if !self.definitions.is_empty() {
            source.push_str(&self.alone(&[], Vec::new()));
        }
        let read = self.tables_of(&source).unwrap_or_default();
        if read.len() < lines.len() {
            return found;
        }
        for ((place, form, line), table) in lines.into_iter().zip(read) {
            if let [row] = table.rows.as_slice()
                && let Some(form) = form.as_read(row)
            {
                let lines = vec![line];
                found.insert(*place, NewRow { form, lines });
            }
        }
        found
    }

    /// Those of `rows` that give back more than `read` does. An aligned table takes all or none, to keep its padding.
    fn better(&mut self, rows: Rows<NewRow<'t>>, read: &[FormTable<'t>]) -> Rows<NewRow<'t>> {
        let mut kept = Rows::new();
        let mut split = HashSet::new();
        for ((at, index), row) in rows {
            let wanted = self.wanted.get(at).and_then(|table| table.rows.get(index));
            let before = read.get(at).and_then(|table| table.rows.get(index));
            let (Some(wanted), Some(before)) = (wanted.cloned(), before) else {
                continue;
            };
            if wanted.is_same(&row.form)
                || self.missing(&wanted, &row.form) < self.missing(&wanted, before)
            {
                kept.insert((at, index), row);
            } else if self.settings.align_tables {
                split.insert(at);
            }
        }
        kept.retain(|(at, _), _| !split.contains(at));
        kept
    }

    /// How many nodes of `wanted` the row `read` does not hold.
    fn missing(&mut self, wanted: &FormRow<'t>, read: &FormRow<'t>) -> usize {
        let cells = wanted.cells.iter().enumerate();
        cells
            .map(|(at, items)| {
                let back = read.cells.get(at).map_or(&[][..], Vec::as_slice);
                missing_content(&mut self.read_forms, items, back, &self.named).len()
            })
            .sum()
    }

    /// The source with the lines of `rows`, without those of a table that then does not read back as before or as wanted.
    fn placed(
        &mut self,
        source: &str,
        read: &[FormTable<'t>],
        mut rows: Rows<NewRow<'t>>,
    ) -> Option<(String, Vec<FormTable<'t>>, Rows<NewRow<'t>>)> {
        let lines = RowLines::of(source);
        let last_rows: BTreeMap<_, _> = rows.keys().copied().collect();
        let unplaced: HashSet<_> = last_rows
            .into_iter()
            .filter(|(at, last)| {
                read.get(*at)
                    .is_none_or(|table| *last >= lines.count(table))
            })
            .map(|(at, _)| at)
            .collect();
        rows.retain(|(at, _), _| !unplaced.contains(at));
        for _ in 0..2 {
            if rows.is_empty() {
                return None;
            }
            let written = rows
                .iter()
                .map(|(place, row)| (*place, row.lines.as_slice()));
            let next = lines.with(read, &written.collect());
            let now = self.tables_of(&next)?;
            if now.len() != read.len() {
                return None;
            }
            let tables: BTreeSet<_> = rows.keys().map(|(at, _)| *at).collect();
            let broken: HashSet<_> = tables
                .into_iter()
                .filter(|at| {
                    let tables = read.get(*at).zip(now.get(*at));
                    tables.is_none_or(|(before, now)| !self.holds_rows(before, now, *at, &rows))
                })
                .collect();
            if broken.is_empty() {
                return Some((next, now, rows));
            }
            rows.retain(|(at, _), _| !broken.contains(at));
        }
        None
    }

    /// The nodes that the rows `failed` and the new rows `kept` hold in the source, which reads as `now`.
    fn settled(
        &mut self,
        failed: &Rows<FormRow<'t>>,
        kept: &Rows<NewRow<'t>>,
        now: &[FormTable<'t>],
    ) -> AddrSet<usize> {
        let mut settled = AddrSet::default();
        let places: BTreeSet<_> = failed.keys().chain(kept.keys()).collect();
        for &&(at, index) in &places {
            let wanted = self.wanted.get(at).and_then(|table| table.rows.get(index));
            let back = now.get(at).and_then(|table| table.rows.get(index));
            let Some((wanted, back)) = wanted.zip(back) else {
                continue;
            };
            if wanted.is_same(back) {
                settled.insert(id(wanted.row));
            }
            let cells = wanted.cells.iter().zip(&back.cells);
            for (cell, (own, back)) in cells_of(wanted.row).zip(cells) {
                if same_cell(own, back) {
                    settled.extend(written_nodes(cell, &self.named.whole).into_iter().map(id));
                }
            }
        }
        for at in kept.keys().map(|(at, _)| *at).collect::<HashSet<_>>() {
            if let Some((table, now)) = self.wanted.get(at).zip(now.get(at))
                && table.differing_rows(now).is_empty()
                && table.has_groups_of(now)
            {
                settled.insert(id(table.table));
                self.held_spans.extend(table.held_spans(now));
                let groups = cell_forms::list_of(table.table, "children").iter();
                let read = cell_forms::list_of(now.table, "children");
                let held = groups.zip(read).filter(|(group, read)| {
                    kind(*group) != NodeKind::Comment
                        || trees_equal(group.at("value"), read.at("value"))
                });
                settled.extend(held.map(|(group, _)| id(group)));
            }
        }
        for loss in &self.forms.losses {
            settled.remove(&id(loss.node));
        }
        for text in &self.forms.trimmed {
            settled.remove(text);
        }
        settled
    }

    /// Adds what the rows `failed` of the first write lose in the source, which reads as `now`.
    fn report(&mut self, failed: &Rows<FormRow<'t>>, now: &[FormTable<'t>]) {
        let mut known: AddrMap<usize, Vec<NodeLoss<'t>>> = AddrMap::default();
        for loss in &self.forms.losses {
            known.entry(id(loss.node)).or_default().push(*loss);
        }
        for (&(at, index), wanted) in failed {
            let mut above = AddrMap::default();
            for node in placed_nodes(wanted.row, &self.named.whole, &mut above) {
                for loss in known.get(&id(node)).into_iter().flatten() {
                    self.lose(*loss);
                }
            }
            let back = now.get(at).and_then(|table| table.rows.get(index));
            let Some(back) = back.filter(|_| !self.named.holds(wanted.row, &above)) else {
                continue;
            };
            for (at, cell) in cells_of(wanted.row).enumerate() {
                let items = wanted.cells.get(at).map_or(&[][..], Vec::as_slice);
                let read = back.cells.get(at).map_or(&[][..], Vec::as_slice);
                if same_cell(items, read) {
                    continue;
                }
                let mut missing = missing_content(&mut self.read_forms, items, read, &self.named);
                let mut nodes = items.iter().flat_map(|item| &item.from);
                if missing.is_empty() && !nodes.any(|node| loses_field(*node, &self.named)) {
                    // A cell that takes in more than its content does not read back itself.
                    let node = cell.lookup("/children/0").unwrap_or(cell);
                    missing.push(NodeLoss { node, field: None });
                }
                for loss in missing {
                    if !self.named.holds(loss.node, &above) {
                        self.lose(loss);
                    }
                }
            }
        }
    }

    fn lose(&mut self, loss: NodeLoss<'t>) {
        if loss.field.is_some() && self.named.whole.contains(&id(loss.node)) {
            return;
        }
        self.named.add(&loss);
        self.added.push(loss);
    }

    /// `entries` without those of the nodes `settled`, and with the added losses.
    fn entries(&self, mut entries: Vec<Entry>, settled: &AddrSet<usize>) -> Vec<Entry> {
        entries.retain(|entry| {
            let path = entry.path.as_deref().unwrap_or("");
            let is_loss = entry.code == STRUCTURE || entry.code == FIELD;
            let named = node_at(self.trees.supplied, path).filter(|_| is_loss);
            let Some((node, step)) = named else {
                return true;
            };
            let settled = match step {
                "" | "/value" | "/href" | "/src" => settled,
                "/columns" => &self.same_columns,
                "/span" => &self.held_spans,
                _ => return true,
            };
            let nodes = self.trees.written_as(node);
            nodes.is_empty() || !nodes.iter().all(|node| settled.contains(node))
        });
        let added = self.added.iter();
        let added: Vec<_> = added
            .filter_map(|loss| self.trees.supplied_loss(loss))
            .collect();
        let wanted: AddrSet<_> = added.iter().map(|loss| id(loss.node)).collect();
        let supplied = self.trees.supplied;
        let found = places(supplied, &wanted);
        let mut held: HashSet<_> = entries.iter().filter_map(|e| e.path.clone()).collect();
        for loss in &added {
            let Some((path, _)) = found.get(&id(loss.node)) else {
                continue;
            };
            let entry = entry_of(loss, path);
            if entry.path.clone().is_some_and(|path| held.insert(path)) {
                entries.push(entry);
            }
        }
        in_document_order(supplied, entries)
    }

    /// Whether the table `now` holds the new rows of the table `at`, and each other row as `before` or the tree does. A
    /// live text can take the cell that a mark of the row below it stands for.
    fn holds_rows(
        &self,
        before: &FormTable<'t>,
        now: &FormTable<'t>,
        at: usize,
        rows: &Rows<NewRow<'t>>,
    ) -> bool {
        let table = self.wanted.get(at);
        let is_wanted = |index: usize, next: &FormRow<'t>| {
            let row = table.and_then(|table| table.rows.get(index));
            row.is_some_and(|row| row.is_same(next))
        };
        before.rows.len() == now.rows.len()
            && before
                .rows
                .iter()
                .zip(&now.rows)
                .enumerate()
                .all(|(index, (row, next))| {
                    rows.get(&(at, index)).map_or_else(
                        || row.is_same(next) || is_wanted(index, next),
                        |new| new.form.is_same(next) && new.form.has_fields_of(next, &self.named),
                    )
                })
    }
}
