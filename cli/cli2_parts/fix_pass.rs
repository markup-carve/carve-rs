//! The fixes of `lint --fix` and `fix` (C2-T-049). A fix that adds a finding is left out, and so is one in the label of
//! a reference that would be lost or in text that the other fixes turn into code.
use super::fix_code::CodeText;
use super::fix_map::{EditMap, Span, line_spans, spans_of};
use super::fix_references::{KeptLabels, KeptText, LostUse, References, lost_uses};
use super::{api_fail, fence_options_fix, semantic_fix};
use crate::api::{self, Entry, LintOptions, LintResult, PreparedLint};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

const MAX_PASSES: usize = 10;
/// Attempts that each hold back one edit per added finding. After them the number doubles, which bounds the lint runs.
const MAX_SINGLE_EXCLUSIONS: u32 = 20;
/// Runs that each may keep the labels of more references. After them every label is kept.
const MAX_LABEL_ROUNDS: usize = 10;
/// Runs that each may hold back edits in code. After them every edit of the rules at fault is held back.
const MAX_CODE_ROUNDS: usize = 10;
const HEADING_IDS: &str = "snippet-in-heading-id";
const SEMANTIC_NAMES: &str = "deprecated-semantic-name-form";
const FENCE_TITLE: &str = "fence-title-syntax";
const PLUS_ATTACH: &str = "plus-attach";
const PLUS_BULLET: &str = "djot-plus-bullet";

pub(super) struct Fixed {
    pub(super) source: String,
    pub(super) counts: Counts,
    /// The lint record of `source`.
    pub(super) record: LintResult,
}

type Counts = Vec<(String, usize)>;

/// A line and a byte column, both from 0.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Site {
    line: usize,
    column: usize,
}

/// A fixable finding across the attempts: its rule, its line in the source of the run and its place among the findings of the rule there.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    rule: String,
    line: usize,
    ordinal: usize,
}

#[derive(Clone)]
struct Finding {
    key: Key,
    site: Site,
    /// The bytes that the edit replaces, in the source of its pass.
    edit: Range<usize>,
    /// The pass that made it, from 0.
    pass: usize,
}

struct Replacement {
    finding: Finding,
    text: String,
}

type Replacements = BTreeMap<(usize, usize), Vec<Replacement>>;

/// A source and its lint record.
struct Linted {
    source: String,
    prepared: PreparedLint,
    record: LintResult,
    line_starts: Vec<usize>,
}

impl Linted {
    fn new(source: String, options: &LintOptions) -> Result<Self, i32> {
        let prepared = api::prepare_lint(source.as_bytes(), options).map_err(api_fail)?;
        let record = prepared.lint();
        let line_starts = std::iter::once(0)
            .chain(memchr::memchr_iter(b'\n', source.as_bytes()).map(|at| at + 1))
            .collect();
        Ok(Self {
            source,
            prepared,
            record,
            line_starts,
        })
    }

    /// The findings of the source itself: the range of an included one is local to its file.
    fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.record
            .diagnostics
            .iter()
            .filter(|entry| entry.file.is_none())
    }

    fn has(&self, rule: &str) -> bool {
        self.entries().any(|entry| entry.code.as_str() == rule)
    }

    /// Whether a finding of the rule stands outside the text that no fix may touch.
    fn has_outside(&self, rule: &str, kept: &KeptText) -> bool {
        self.entries().any(|entry| {
            entry.code.as_str() == rule
                && entry
                    .range
                    .is_none_or(|range| !kept.meets(rule, range.start_offset, range.end_offset))
        })
    }

    fn references(&self) -> References {
        References::read(self.prepared.document().document(), &self.source)
    }

    fn counts(&self) -> HashMap<&str, usize> {
        let mut counts = HashMap::new();
        for entry in self.entries() {
            *counts.entry(entry.code.as_str()).or_default() += 1;
        }
        counts
    }

    fn site(&self, offset: usize) -> Site {
        let line = self.line_starts.partition_point(|start| *start <= offset) - 1;
        Site {
            line,
            column: offset - self.line_starts[line],
        }
    }

    /// The line of the first source that each line comes from, given those of the source before the last pass. An
    /// inserted line counts as the one above it, or as the one it was split from.
    fn origins(&self, before: &Self, origins: &[usize], pass: &EditMap) -> Vec<usize> {
        let mut found = vec![None; self.line_starts.len()];
        for (start, origin) in before.line_starts.iter().zip(origins) {
            let line = self.site(pass.before(*start)).line;
            found[line].get_or_insert(*origin);
        }
        let mut last = 0;
        found
            .into_iter()
            .map(|origin| {
                last = origin.unwrap_or(last);
                last
            })
            .collect()
    }

    fn by_line(&self, codes: &HashSet<&str>) -> HashMap<(&str, usize), Vec<Site>> {
        let mut sites: HashMap<_, Vec<Site>> = HashMap::new();
        for entry in self.entries() {
            let code = entry.code.as_str();
            if let Some(range) = entry.range.filter(|_| codes.contains(code)) {
                let site = self.site(range.start_offset);
                sites.entry((code, site.line)).or_default().push(site);
            }
        }
        sites
    }

    /// The sites of the findings a fix of `before` added, or `None` where it added none.
    fn added_sites(&self, before: &Self, plus_refused_allowed: bool) -> Option<BTreeSet<Site>> {
        let was = before.counts();
        let added: HashSet<&str> = self
            .counts()
            .into_iter()
            .filter(|(code, count)| *count > was.get(code).copied().unwrap_or(0))
            .map(|(code, _)| code)
            .filter(|code| !(plus_refused_allowed && *code == "plus-refused"))
            .filter(|code| !crate::lint::is_migration_notice(code))
            .collect();
        if added.is_empty() {
            return None;
        }
        let lines = before.by_line(&added);
        Some(
            self.by_line(&added)
                .into_iter()
                .filter(|(key, sites)| sites.len() > lines.get(key).map_or(0, Vec::len))
                .flat_map(|(_, sites)| sites)
                .collect(),
        )
    }
}

/// What one pass can change, by the way the change is made.
#[derive(Default)]
struct Plan {
    replacements: Replacements,
    /// The rules of `replacements` in the order of their first finding.
    order: Vec<String>,
    headings: BTreeMap<usize, Finding>,
    semantic: BTreeMap<(usize, usize), Finding>,
}

/// The passes of one attempt.
struct Run {
    /// The source they leave, or `None` where they changed nothing.
    linted: Option<Linted>,
    applied: Vec<Finding>,
    counts: Counts,
    maps: Vec<EditMap>,
    /// `maps`, but with a place for each line of a rewritten block.
    places: Vec<EditMap>,
    /// The text no fix may touch, at its place in the fixed source. `None` where a pass rewrote a block around it,
    /// which ends the run.
    kept: Option<KeptText>,
}

/// What one pass leaves.
struct Pass {
    source: String,
    applied: Vec<Finding>,
    counts: Counts,
    spans: Vec<Span>,
    /// The parts of the lines that a rewritten block changes, or `None` without such a block.
    line_spans: Option<Vec<Span>>,
}

struct Fixer<'o> {
    options: &'o LintOptions,
    /// The findings this attempt leaves alone.
    excluded: HashSet<Key>,
    /// The findings this attempt leaves alone because its other edits turn them into code.
    in_code: HashMap<Key, Finding>,
    /// How often this run forgot `in_code`.
    rechecks: usize,
    /// The attaching pluses that the fixes of the bullets turn into code.
    code_pluses: KeptText,
    /// The labels this attempt leaves alone.
    kept: KeptText,
    /// The one rule this attempt applies.
    only: Option<&'static str>,
}

pub(super) fn fix(bytes: &[u8], options: &LintOptions) -> Result<Fixed, i32> {
    let mut linted = Linted::new(String::from_utf8_lossy(bytes).into_owned(), options)?;
    let mut fixer = Fixer {
        options,
        excluded: HashSet::new(),
        in_code: HashMap::new(),
        rechecks: 0,
        code_pluses: KeptText::default(),
        kept: KeptText::default(),
        only: None,
    };
    let mut counts = Counts::new();
    if linted.has(PLUS_ATTACH) && linted.has(PLUS_BULLET) {
        fixer.code_pluses = fixer.pluses_in_code(&linted)?;
    }
    // A plus fix rewrites a whole block, so it runs before the fixes that must keep the labels in it.
    let mut made = Vec::new();
    let first = linted.has(PLUS_ATTACH).then_some(Some(PLUS_ATTACH));
    for only in first.into_iter().chain([None; MAX_PASSES]) {
        fixer.only = only;
        let run = fixer.quiet_run(&linted)?;
        fixer.code_pluses = KeptText::default();
        let withheld = fixer.withheld(&run);
        let Some(next) = run.linted.filter(|next| next.source != linted.source) else {
            if only.is_some() {
                continue;
            }
            break;
        };
        if !keeps_from_code(&mut made, &run.applied, &run.places, &next) {
            break;
        }
        linted = next;
        for (rule, count) in run.counts {
            add_count(&mut counts, &rule, count);
        }
        if only.is_none() && !withheld {
            break;
        }
    }
    Ok(Fixed {
        source: linted.source,
        counts,
        record: linted.record,
    })
}

/// Adds the edits of a run to those made before it, at their places in the fixed source. `false` where the run turns an
/// earlier one into code: it is too late to hold that one back, so the run is dropped.
fn keeps_from_code(
    made: &mut Vec<Range<usize>>,
    applied: &[Finding],
    places: &[EditMap],
    fixed: &Linted,
) -> bool {
    for edit in made.iter_mut() {
        *edit = moved(edit.clone(), places);
    }
    if !made.is_empty() {
        let code = CodeText::read(fixed.prepared.document().document(), &fixed.source);
        if made.iter().any(|edit| code.meets(edit)) {
            return false;
        }
    }
    let edits = applied
        .iter()
        .filter(|finding| finding.key.rule != PLUS_ATTACH);
    made.extend(edits.map(|finding| final_range(finding, places)));
    true
}

impl Fixer<'_> {
    /// Whether another attempt from the fixed source can find more.
    fn withheld(&self, run: &Run) -> bool {
        self.holds_back()
            || run.kept.as_ref().is_none_or(|kept| {
                !kept.is_empty()
                    && run
                        .applied
                        .iter()
                        .any(|finding| finding.key.rule == PLUS_ATTACH)
            })
    }

    /// The attaching pluses that are code once the bullets are fixed.
    fn pluses_in_code(&mut self, original: &Linted) -> Result<KeptText, i32> {
        self.only = Some(PLUS_BULLET);
        self.excluded.clear();
        self.in_code.clear();
        self.kept = KeptText::default();
        let run = self.run(original)?;
        let Some(fixed) = &run.linted else {
            return Ok(KeptText::default());
        };
        let code = CodeText::read(fixed.prepared.document().document(), &fixed.source);
        let pluses = original
            .entries()
            .filter(|entry| entry.code.as_str() == PLUS_ATTACH)
            .filter_map(|entry| entry.range.map(|range| range.start_offset))
            .filter(|start| {
                let at = run.places.iter().fold(*start, |at, map| map.before(at));
                code.meets(&(at..at))
            })
            .map(|start| start..start + 1);
        Ok(KeptText::new(pluses.collect()))
    }

    /// The fixes that add no finding and keep each reference. One in the label of a reference that would be lost is
    /// held back, and so is one that adds a finding, with every other edit of a rule that then still reports.
    fn quiet_run(&mut self, original: &Linted) -> Result<Run, i32> {
        self.excluded.clear();
        self.in_code.clear();
        self.rechecks = 0;
        self.kept = self.code_pluses.clone();
        let mut references = None;
        let mut labels = None;
        let mut rounds = 0;
        let mut attempt: u32 = 0;
        let mut code_rounds = 0;
        loop {
            let run = self.run(original)?;
            let Some(fixed) = &run.linted else {
                return Ok(run);
            };
            if self.exclude_code(fixed, &run, code_rounds >= MAX_CODE_ROUNDS) {
                code_rounds += 1;
                continue;
            }
            let references = &*references.get_or_insert_with(|| Rc::new(original.references()));
            let lost = lost(references, fixed, &run.maps);
            if !lost.is_empty() {
                let labels = labels.get_or_insert_with(|| KeptLabels::new(Rc::clone(references)));
                rounds += 1;
                let more = if rounds > MAX_LABEL_ROUNDS {
                    labels.add_all()
                } else {
                    labels.add(&lost)
                };
                if more {
                    self.kept = labels.text(&original.source).with(&self.code_pluses);
                    self.recheck_code(&run, &mut code_rounds);
                    continue;
                }
            }
            let added = fixed.added_sites(
                original,
                plus_refused_allowed(original, fixed, &run.applied),
            );
            // A run that ends at the limit may repeat one edit that leaves its own finding, as in `~{~`.
            let ended = run.maps.len() < MAX_PASSES;
            if added.is_none() && lost.is_empty() && !self.holds_back() && ended {
                return Ok(run);
            }
            if self.exclude_incomplete(fixed, &run) {
                self.recheck_code(&run, &mut code_rounds);
                continue;
            }
            if added.is_none() && lost.is_empty() {
                return Ok(run);
            }
            let mut sites = added.unwrap_or_default();
            sites.extend(
                lost.iter()
                    .map(|own| fixed.site(own.at.unwrap_or(fixed.source.len()))),
            );
            let count = 1usize
                .checked_shl(attempt.saturating_sub(MAX_SINGLE_EXCLUSIONS))
                .unwrap_or(usize::MAX);
            if !self.exclude_cause(&sites, &run.applied, count) {
                return Ok(Run {
                    linted: None,
                    applied: Vec::new(),
                    counts: Counts::new(),
                    maps: Vec::new(),
                    places: Vec::new(),
                    kept: Some(self.kept.clone()),
                });
            }
            self.recheck_code(&run, &mut code_rounds);
            attempt += 1;
        }
    }

    /// Forgets which text is code, up to `MAX_CODE_ROUNDS` times. It is code again only if another run finds it so, where a bullet that this run fixed is held back now.
    fn recheck_code(&mut self, run: &Run, rounds: &mut usize) {
        if self.rechecks < MAX_CODE_ROUNDS && self.drops_bullet(run) {
            self.rechecks += 1;
            self.in_code.clear();
            *rounds = 0;
        }
    }

    fn drops_bullet(&self, run: &Run) -> bool {
        let mut bullets = run
            .applied
            .iter()
            .filter(|finding| finding.key.rule == PLUS_BULLET);
        bullets.any(|finding| {
            let edit = &finding.edit;
            self.excluded.contains(&finding.key)
                || (!self.kept.is_empty()
                    && (finding.pass > 0 || self.kept.meets(PLUS_BULLET, edit.start, edit.end)))
        })
    }

    fn holds_back(&self) -> bool {
        !self.excluded.is_empty() || !self.in_code.is_empty()
    }

    fn run(&self, original: &Linted) -> Result<Run, i32> {
        let mut run = Run {
            linted: None,
            applied: Vec::new(),
            counts: Counts::new(),
            maps: Vec::new(),
            places: Vec::new(),
            kept: Some(self.kept.clone()),
        };
        let mut seen = HashSet::from([original.source.clone()]);
        let mut origins: Vec<usize> = (0..original.line_starts.len()).collect();
        for _ in 0..MAX_PASSES {
            let current = run.linted.as_ref().unwrap_or(original);
            let Some(pass) = run
                .kept
                .as_ref()
                .and_then(|kept| self.pass(current, kept, &origins))
            else {
                break;
            };
            let made = run.maps.len();
            run.applied
                .extend(pass.applied.into_iter().map(|finding| Finding {
                    pass: made,
                    ..finding
                }));
            for (rule, count) in pass.counts {
                add_count(&mut run.counts, &rule, count);
            }
            let places = pass.line_spans.unwrap_or_else(|| pass.spans.clone());
            let places = EditMap::new(places);
            let map = EditMap::new(pass.spans);
            run.kept = run.kept.and_then(|kept| kept.moved(&map));
            run.maps.push(map);
            let repeated = !seen.insert(pass.source.clone());
            let next = Linted::new(pass.source, self.options)?;
            origins = next.origins(current, &origins, &places);
            run.places.push(places);
            run.linted = Some(next);
            if repeated {
                break;
            }
        }
        Ok(run)
    }

    /// The source after one pass, or `None` where it has nothing to fix.
    fn pass(&self, linted: &Linted, kept: &KeptText, origins: &[usize]) -> Option<Pass> {
        let source = &linted.source;
        let plan = self.plan(linted, kept, origins);
        let mut counts = Counts::new();
        let semantic: Vec<_> = plan.semantic.keys().copied().collect();
        if let Some(fixed) = semantic_fix::apply(source, &semantic) {
            add_count(&mut counts, SEMANTIC_NAMES, fixed.count);
            return Some(Pass {
                source: fixed.source,
                applied: plan.semantic.into_values().collect(),
                counts,
                spans: fixed.spans,
                line_spans: None,
            });
        }
        if let Some((fixed, findings, spans, line_spans)) = replaced(source, plan.replacements) {
            for rule in &plan.order {
                let count = findings
                    .iter()
                    .filter(|finding| finding.key.rule == *rule)
                    .count();
                add_count(&mut counts, rule, count);
            }
            return Some(Pass {
                source: fixed,
                applied: findings,
                counts,
                spans,
                line_spans,
            });
        }
        // The edits of a heading hold only together, so they wait for a pass without other edits.
        let headings = plan.headings.keys().copied().collect();
        let (fixed, applied) = crate::lint::fix_heading_ids(source, Some(self.options), &headings)?;
        add_count(&mut counts, HEADING_IDS, applied.count);
        Some(Pass {
            source: fixed,
            applied: plan.headings.into_values().collect(),
            counts,
            spans: applied.spans,
            line_spans: None,
        })
    }

    /// An id line above a heading changes no label.
    fn may_fix(&self, rule: &str, range: (usize, usize), kept: &KeptText) -> bool {
        self.only.is_none_or(|only| only == rule)
            && (rule == HEADING_IDS || !kept.meets(rule, range.0, range.1))
    }

    fn plan(&self, linted: &Linted, kept: &KeptText, origins: &[usize]) -> Plan {
        let source = linted.source.as_str();
        let mut plan = Plan::default();
        let mut ordinals = HashMap::<(&str, usize), usize>::new();
        let fences = std::cell::OnceCell::new();
        let plus = std::cell::OnceCell::new();
        for entry in linted.entries() {
            let Some(range) = entry.range else { continue };
            let (start, end) = (range.start_offset, range.end_offset);
            let rule = entry.code.as_str();
            let replacement = match rule {
                HEADING_IDS | SEMANTIC_NAMES => None,
                FENCE_TITLE => {
                    let document = || linted.prepared.document().document();
                    let blocks =
                        fences.get_or_init(|| fence_options_fix::Fences::collect(document()));
                    fence_options_fix::candidate(source, blocks, start, end)
                }
                PLUS_ATTACH => {
                    plus_replacement(plus.get_or_init(|| crate::lint::plus_fixes(source)), start)
                }
                _ => fragment_candidate(source, rule, start, end),
            };
            if replacement.is_none() && !matches!(rule, HEADING_IDS | SEMANTIC_NAMES) {
                continue;
            }
            let site = linted.site(start);
            let line = origins.get(site.line).copied().unwrap_or(site.line);
            let ordinal = ordinals.entry((rule, line)).or_default();
            let key = Key {
                rule: rule.to_string(),
                line,
                ordinal: *ordinal,
            };
            *ordinal += 1;
            let held = self.excluded.contains(&key) || self.in_code.contains_key(&key);
            if !held && self.may_fix(rule, (start, end), kept) {
                let finding = Finding {
                    edit: edited_range(rule, start, end),
                    key,
                    site,
                    pass: 0,
                };
                plan.add((start, end), finding, replacement);
            }
        }
        plan
    }

    /// Holds back each edit in text that is code in the fixed source, or with `all` every edit of its rule. The fix of a
    /// plus keeps the tree, so only that of a bullet before it, in its pass or a later one, can make code of it.
    fn exclude_code(&mut self, fixed: &Linted, run: &Run, all: bool) -> bool {
        let code = CodeText::read(fixed.prepared.document().document(), &fixed.source);
        if code.is_empty() {
            return false;
        }
        let before = self.excluded.len() + self.in_code.len();
        let bullets: Vec<(usize, usize)> = run
            .applied
            .iter()
            .filter(|finding| finding.key.rule == PLUS_BULLET)
            .map(|finding| (finding.pass, final_range(finding, &run.places).start))
            .collect();
        // Where the first bullet stands that each pass or a later one fixed.
        let first_bullets: Vec<Option<usize>> = (0..run.places.len())
            .map(|pass| {
                let later = bullets.iter().filter(|(own, _)| *own >= pass);
                later.map(|(_, at)| *at).min()
            })
            .collect();
        for finding in &run.applied {
            let edit = final_range(finding, &run.places);
            let bullet = first_bullets.get(finding.pass).copied().flatten();
            if finding.key.rule == PLUS_ATTACH && bullet.is_none_or(|at| at > edit.start) {
                continue;
            }
            if !code.meets(&edit) {
                continue;
            }
            if all {
                self.exclude_rule(&finding.key.rule, &run.applied);
            } else {
                self.in_code.insert(finding.key.clone(), finding.clone());
            }
        }
        self.excluded.len() + self.in_code.len() > before
    }

    /// Holds back all edits of a rule that still reports a finding. The edits of the three rules named here do not
    /// depend on each other.
    fn exclude_incomplete(&mut self, fixed: &Linted, run: &Run) -> bool {
        let before = self.excluded.len();
        let nothing = KeptText::default();
        let kept = run.kept.as_ref().unwrap_or(&nothing);
        let rules: BTreeSet<&str> = run
            .applied
            .iter()
            .map(|finding| finding.key.rule.as_str())
            .collect();
        // Without the bullets, the text that they make code of may take its fixes.
        if rules.contains(PLUS_BULLET) && fixed.has_outside(PLUS_BULLET, kept) {
            self.exclude_rule(PLUS_BULLET, &run.applied);
            if self.excluded.len() > before {
                return true;
            }
        }
        for rule in rules {
            if !matches!(rule, HEADING_IDS | SEMANTIC_NAMES | FENCE_TITLE)
                && fixed.has_outside(rule, kept)
            {
                self.exclude_rule(rule, &run.applied);
            }
        }
        self.excluded.len() > before
    }

    /// Holds back the last `count` edits at or before each site. One held back as code takes its place among them, or
    /// the blame would fall on an edit far away. Where that leaves none, only the edits before the last site are held back.
    fn exclude_cause(&mut self, added: &BTreeSet<Site>, applied: &[Finding], count: usize) -> bool {
        if self.in_code.is_empty() {
            return self.exclude_last(added, applied, &[], count);
        }
        let in_code: Vec<Finding> = self.in_code.values().cloned().collect();
        self.exclude_last(added, applied, &in_code, count)
            || added.last().is_some_and(|site| {
                self.exclude_last(&BTreeSet::from([*site]), applied, &[], count)
            })
    }

    fn exclude_last(
        &mut self,
        added: &BTreeSet<Site>,
        applied: &[Finding],
        in_code: &[Finding],
        count: usize,
    ) -> bool {
        let before = self.excluded.len();
        let mut findings: Vec<&Finding> = applied
            .iter()
            .chain(in_code)
            .filter(|finding| !self.excluded.contains(&finding.key))
            .collect();
        findings.sort_by_key(|finding| Reverse(finding.site));
        let mut findings = findings.into_iter().peekable();
        for site in added.iter().rev() {
            while findings.next_if(|finding| finding.site > *site).is_some() {}
            let held: Vec<_> = findings.by_ref().take(count).collect();
            self.excluded.extend(
                held.into_iter()
                    .filter(|finding| !self.in_code.contains_key(&finding.key))
                    .map(|finding| finding.key.clone()),
            );
        }
        self.excluded.len() > before
    }

    fn exclude_rule(&mut self, rule: &str, applied: &[Finding]) {
        let of_rule = applied.iter().filter(|finding| finding.key.rule == rule);
        self.excluded
            .extend(of_rule.map(|finding| finding.key.clone()));
    }
}

/// The bytes to look up in the fixed source. A bullet is only its marker, though the finding holds the whole item, and
/// an edit that adds a line or rewrites a block only has a place.
fn edited_range(rule: &str, start: usize, end: usize) -> Range<usize> {
    match rule {
        PLUS_BULLET => start..start + 1,
        HEADING_IDS | FENCE_TITLE | PLUS_ATTACH => start..start,
        _ => start..end,
    }
}

/// Where an edit stands in the fixed source.
fn final_range(finding: &Finding, places: &[EditMap]) -> Range<usize> {
    moved(
        finding.edit.clone(),
        places.get(finding.pass..).unwrap_or_default(),
    )
}

fn moved(edit: Range<usize>, places: &[EditMap]) -> Range<usize> {
    places.iter().fold(edit, |edit, map| {
        map.before(edit.start)..map.before(edit.end)
    })
}

impl Plan {
    fn add(
        &mut self,
        range: (usize, usize),
        finding: Finding,
        replacement: Option<((usize, usize), String)>,
    ) {
        let Some((edited, text)) = replacement else {
            if finding.key.rule == HEADING_IDS {
                self.headings.insert(range.0, finding);
            } else {
                self.semantic.insert(range, finding);
            }
            return;
        };
        if !self.order.contains(&finding.key.rule) {
            self.order.push(finding.key.rule.clone());
        }
        self.replacements
            .entry(edited)
            .or_default()
            .push(Replacement { finding, text });
    }
}

type Replaced = (String, Vec<Finding>, Vec<Span>, Option<Vec<Span>>);

/// The source with every replacement that meets no other, or `None` without one. Of two nested ones the outer goes first.
/// Two rules that report one range with different replacements leave it to the author.
fn replaced(source: &str, replacements: Replacements) -> Option<Replaced> {
    let mut changes: Vec<_> = replacements
        .into_iter()
        .filter(|(_, found)| found.iter().all(|other| other.text == found[0].text))
        .collect();
    changes.sort_by_key(|((start, end), _)| (*start, Reverse(*end)));
    let mut fixed = String::with_capacity(source.len());
    let mut at = 0;
    let mut findings = Vec::new();
    let (mut spans, mut lines) = (Vec::new(), Vec::new());
    let mut rewritten = false;
    for ((start, end), found) in changes {
        let (Some(before), Some(own)) = (source.get(at..start), source.get(start..end)) else {
            continue;
        };
        let Some(replacement) = found.into_iter().next() else {
            continue;
        };
        let own_spans = spans_of(start, own, &replacement.text);
        if replacement.finding.key.rule == PLUS_ATTACH {
            rewritten = true;
            lines.extend(line_spans(start, own, &replacement.text));
        } else {
            lines.extend(own_spans.iter().copied());
        }
        spans.extend(own_spans);
        fixed.push_str(before);
        fixed.push_str(&replacement.text);
        findings.push(replacement.finding);
        at = end;
    }
    fixed.push_str(source.get(at..).unwrap_or_default());
    (!findings.is_empty()).then_some((fixed, findings, spans, rewritten.then_some(lines)))
}

fn lost(references: &References, fixed: &Linted, maps: &[EditMap]) -> Vec<LostUse> {
    if references.is_empty() {
        return Vec::new();
    }
    lost_uses(references, &fixed.references(), maps)
}

/// A plus-free rewrite may turn a literal plus into a new hint while the tree stays the same.
fn plus_refused_allowed(original: &Linted, fixed: &Linted, applied: &[Finding]) -> bool {
    fixed.has("plus-refused")
        && applied
            .iter()
            .all(|finding| finding.key.rule == PLUS_ATTACH)
        && tree_without_length(&original.source) == tree_without_length(&fixed.source)
}

fn tree_without_length(source: &str) -> Option<Value> {
    let tree = api::parse(source.as_bytes(), &api::ParseOptions::default()).ok()?;
    let json = api::encode_tree_with(&tree, api::EncodeOptions { positions: false });
    let mut value = api::deep_json(&json).ok()?;
    value.as_object_mut()?.remove("srcByteLength");
    Some(value)
}

fn add_count(counts: &mut Counts, rule: &str, count: usize) {
    if count == 0 {
        return;
    }
    if let Some((_, total)) = counts.iter_mut().find(|(existing, _)| existing == rule) {
        *total += count;
    } else {
        counts.push((rule.to_string(), count));
    }
}

/// C2-W-162: the fix range of a plus is wider than its finding.
fn plus_replacement(
    plus: &[(usize, usize, String)],
    at: usize,
) -> Option<((usize, usize), String)> {
    let (start, end, text) = plus.iter().find(|fix| fix.0 == at)?;
    Some(((*start, *end), text.clone()))
}

fn fragment_candidate(
    source: &str,
    code: &str,
    start: usize,
    end: usize,
) -> Option<((usize, usize), String)> {
    let slice = source.get(start..end)?;
    let replacement = fix_fragment(code, slice)?;
    if replacement == slice {
        return None;
    }
    let start =
        if code == "heading-closing-hashes" && start > 0 && source.as_bytes()[start - 1] == b' ' {
            start - 1
        } else {
            start
        };
    Some(((start, end), replacement))
}

fn fix_fragment(code: &str, text: &str) -> Option<String> {
    let paired = |open: &str, close: &str, left: &str, right: &str| {
        let start = text.find(open)?;
        let end = text.rfind(close)?;
        (end >= start + open.len()).then(|| {
            format!(
                "{}{}{}{}{}",
                &text[..start],
                left,
                &text[start + open.len()..end],
                right,
                &text[end + close.len()..]
            )
        })
    };
    match code {
        "markdown-strong-double-star" => paired("**", "**", "*", "*"),
        "markdown-strikethrough-double-tilde" => paired("~~", "~~", "{~", "~}"),
        "deprecated-bare-strike" => paired("~", "~", "{~", "~}"),
        "djot-subscript-tilde" => paired("~", "~", "{,", ",}"),
        "deprecated-bare-highlight" => paired("=", "=", "{=", "=}"),
        "djot-emphasis-underscore" => paired("_", "_", "/", "/"),
        "djot-intraword-underscore" => paired("_", "_", "{/", "/}"),
        // C2-T-049 permits the edit only if its replacement parses as the
        // construct it promises. Braces inside a pair need this check.
        "djot-superscript-caret" => paired("^", "^", "{^", "^}").filter(|replacement| {
            let tree = crate::tree_json(replacement, &crate::RenderOptions::default());
            serde_json::from_str::<Value>(&tree)
                .ok()
                .is_some_and(|tree| tree["children"][0]["children"][0]["type"] == "superscript")
        }),
        "heading-closing-hashes" => Some(String::new()),
        "thematic-break-spelling" => Some("***".into()),
        PLUS_BULLET => text
            .find('+')
            .map(|at| format!("{}-{}", &text[..at], &text[at + 1..])),
        _ => None,
    }
}
