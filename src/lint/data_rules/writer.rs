//! C2-W-146 runs a fixed subset of the generated lint programs on a group
//! already parsed by the writer. Neither catalog switches nor controls apply.
use super::{Cache, Expr, Records, compiled, run_lines, run_text_runs};
use crate::diagnostic::Diagnostic;
use crate::lint::{Ranges, TreeNodes, data_model::TreeFacts, joined_rows, lines, walk::Walk};
use crate::source::Source;
use crate::view::V;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, hash_map::Entry};

fn writer_cache() -> Cache {
    let rules = compiled()
        .rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| crate::pair_marks::TEXT_START_RULES.contains(&rule.id));
    Cache::new(rules.map(|(at, _)| at).collect())
}

thread_local! {
    static WRITER: RefCell<Cache> = RefCell::new(writer_cache());
}

/// Only text runs, never the formed spans of emphasis-marker-before-attributes case two.
pub(crate) fn marks<'t>(
    source: &str,
    tree: V<'t>,
    arena: &'t crate::Arena,
    writable: &HashSet<usize>,
    batch: bool,
) -> HashMap<usize, usize> {
    let parsed = Source::original_text(source);
    let Walk {
        ranges,
        holders,
        values,
        ..
    } = Walk::new(tree, arena, source);
    let mut positions = Ranges {
        all: ranges,
        holders,
    };
    let model = lines::lines(source, &positions.all);
    let mut joined = Vec::new();
    joined_rows(source, tree, &mut positions, &values, &mut joined);
    let nodes = TreeNodes {
        values: &values,
        joined,
        made: RefCell::default(),
    };
    let records = Records::new(
        source,
        &parsed,
        &positions.all,
        &positions.holders,
        &nodes,
        &model,
        TreeFacts::default(),
        Vec::new(),
    );
    collect(&records, writable, batch, &model, &nodes)
}

fn collect(
    records: &Records<'_>,
    writable: &HashSet<usize>,
    batch: bool,
    model: &[lines::Line],
    nodes: &TreeNodes<'_, '_>,
) -> HashMap<usize, usize> {
    let mut out = Vec::new();
    WRITER.with_borrow_mut(|cache| {
        run_lines(records, cache, &mut out);
        run_text_runs(records, cache, &mut out);
    });
    out.retain(|d| {
        d.pos
            .is_some_and(|p| writable.contains(&(p.start_offset as usize)))
    });
    let mut marks = HashMap::new();
    for finding in &out {
        if let Some(pos) = finding.pos {
            marks.insert(pos.start_offset as usize, 1);
        }
    }
    if batch && !out.is_empty() && out.iter().all(chain_rule) {
        let mut chains = Chains {
            marks: &mut marks,
            writable,
        };
        chains.tags(records, &out);
        if out.iter().any(|d| d.code == "unclosed-inline-emphasis") {
            chains.delimiters(records, model, nodes);
        }
    }
    marks
}

fn chain_rule(d: &Diagnostic) -> bool {
    matches!(
        d.code,
        "bare-html-tag" | "unclosed-inline-emphasis" | "block-marker-as-text"
    )
}

struct Chains<'a> {
    marks: &'a mut HashMap<usize, usize>,
    writable: &'a HashSet<usize>,
}

impl Chains<'_> {
    // Lint reports one tag per line. Once its angle is masked the same
    // anchored pattern can start again after the tag, until a non-text hit.
    fn tags(&mut self, records: &Records<'_>, out: &[Diagnostic]) {
        let Some(rule) = compiled().rules.iter().find(|r| r.id == "bare-html-tag") else {
            return;
        };
        let Some(Expr::All(terms)) = &rule.when else {
            return;
        };
        let Some(Expr::Matches {
            pattern: Some(pattern),
            ..
        }) = terms.last()
        else {
            return;
        };
        for finding in out.iter().filter(|d| d.code == rule.id) {
            let Some(pos) = finding.pos else { continue };
            let line = &records.lines[records.positions().line_of(pos.start_offset as usize)];
            let text = line.text;
            let mut end = pos.end_offset as usize - line.start;
            let mut round = 1;
            while let Some(tail) = text.get(end..) {
                let Some(tag) = pattern.re.captures(tail).and_then(|c| c.name("tag")) else {
                    break;
                };
                let at = line.start + end + tag.start();
                if !self.writable.contains(&at) {
                    break;
                }
                round += 1;
                self.marks.insert(at, round);
                end += tag.end();
            }
        }
    }

    // Only the last delimiter in a raw text run can be unclosed. Ask the
    // same rule which runs qualify if later lines and runs no longer block
    // them. Its raw text, body start, URL and slash exclusions still apply.
    fn delimiters(
        &mut self,
        records: &Records<'_>,
        model: &[lines::Line],
        nodes: &TreeNodes<'_, '_>,
    ) {
        let masked: Vec<_> = model
            .iter()
            .map(|line| lines::Line {
                text: line
                    .escaped
                    .as_deref()
                    .unwrap_or(&line.text)
                    .replace(['*', '/'], "\0"),
                escaped: None,
                start: line.start,
                content: line.content,
            })
            .collect();
        let shadow = Records::new(
            records.source,
            records.positions(),
            records.ranges,
            records.holders,
            nodes,
            &masked,
            TreeFacts::default(),
            Vec::new(),
        );
        let mut possible = Vec::new();
        WRITER.with_borrow_mut(|cache| run_text_runs(&shadow, cache, &mut possible));
        let candidates: HashSet<_> = possible
            .iter()
            .filter(|d| d.code == "unclosed-inline-emphasis")
            .filter_map(|d| Some(d.pos?.start_offset as usize))
            .collect();
        self.earlier(records, &candidates);
    }

    fn earlier(&mut self, records: &Records<'_>, candidates: &HashSet<usize>) {
        let mut next = [0; 2];
        for (i, line) in records.lines.iter().enumerate().rev() {
            for (offset, b) in line.text.bytes().enumerate().rev() {
                if !matches!(b, b'*' | b'/') {
                    continue;
                }
                let at = line.start + offset;
                let depth = &mut next[usize::from(b == b'/')];
                if !self.writable.contains(&at) {
                    *depth = 0;
                    continue;
                }
                match self.marks.entry(at) {
                    Entry::Occupied(_) => *depth = 1,
                    Entry::Vacant(slot) if *depth > 0 && candidates.contains(&at) => {
                        *depth += 1;
                        slot.insert(*depth);
                    }
                    Entry::Vacant(_) => *depth = 0,
                }
            }
            if !records.prev_same_leaf(i) {
                next = [0; 2];
            }
        }
    }
}
