//! The fixes of `lint --fix` and `fix` (C2-T-049). A fix that adds a finding is left out: a label that no longer
//! matches its definition would lose its link.
use super::{api_fail, fence_options_fix, semantic_fix};
use crate::api::{self, Entry, LintOptions, LintResult, PreparedLint};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_PASSES: usize = 10;
/// Attempts that each hold back one edit per added finding. After them every edit of the blamed rule is held back, the
/// harmless ones too, which bounds the lint runs on a document with many such edits.
const MAX_SINGLE_EXCLUSIONS: usize = 20;
const HEADING_IDS: &str = "snippet-in-heading-id";
const SEMANTIC_NAMES: &str = "deprecated-semantic-name-form";
const FENCE_TITLE: &str = "fence-title-syntax";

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

/// A fixable finding across the attempts: its rule, its line and its place among the findings of the rule there.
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
}

struct Fixer<'o> {
    options: &'o LintOptions,
    /// The findings this attempt leaves alone.
    excluded: HashSet<Key>,
}

pub(super) fn fix(bytes: &[u8], options: &LintOptions) -> Result<Fixed, i32> {
    let mut linted = Linted::new(String::from_utf8_lossy(bytes).into_owned(), options)?;
    let mut fixer = Fixer {
        options,
        excluded: HashSet::new(),
    };
    let mut counts = Counts::new();
    for _ in 0..MAX_PASSES {
        let run = fixer.quiet_run(&linted)?;
        let Some(next) = run.linted.filter(|next| next.source != linted.source) else {
            break;
        };
        linted = next;
        for (rule, count) in run.counts {
            add_count(&mut counts, &rule, count);
        }
        if fixer.excluded.is_empty() {
            break;
        }
    }
    Ok(Fixed {
        source: linted.source,
        counts,
        record: linted.record,
    })
}

impl Fixer<'_> {
    /// The fixes that add no finding. One that adds a finding is held back, and with it every other edit of a rule
    /// that then still reports, since a label can stand in several places.
    fn quiet_run(&mut self, original: &Linted) -> Result<Run, i32> {
        self.excluded.clear();
        let mut attempt = 0;
        loop {
            let run = self.run(original)?;
            let Some(fixed) = &run.linted else {
                return Ok(run);
            };
            let added = fixed.added_sites(
                original,
                plus_refused_allowed(original, fixed, &run.applied),
            );
            if added.is_none() && self.excluded.is_empty() {
                return Ok(run);
            }
            if self.exclude_incomplete(fixed, &run.applied) {
                continue;
            }
            let Some(added) = added else {
                return Ok(run);
            };
            if !self.exclude_cause(&added, &run.applied, attempt >= MAX_SINGLE_EXCLUSIONS) {
                return Ok(Run {
                    linted: None,
                    applied: Vec::new(),
                    counts: Counts::new(),
                });
            }
            attempt += 1;
        }
    }

    fn run(&self, original: &Linted) -> Result<Run, i32> {
        let mut run = Run {
            linted: None,
            applied: Vec::new(),
            counts: Counts::new(),
        };
        let mut seen = HashSet::from([original.source.clone()]);
        for _ in 0..MAX_PASSES {
            let current = run.linted.as_ref().unwrap_or(original);
            let Some(source) = self.pass(current, &mut run.applied, &mut run.counts) else {
                break;
            };
            let repeated = !seen.insert(source.clone());
            run.linted = Some(Linted::new(source, self.options)?);
            if repeated {
                break;
            }
        }
        Ok(run)
    }

    /// The source after one pass, or `None` where it has nothing to fix.
    fn pass(
        &self,
        linted: &Linted,
        applied: &mut Vec<Finding>,
        counts: &mut Counts,
    ) -> Option<String> {
        let source = &linted.source;
        let plan = self.plan(linted);
        let semantic: Vec<_> = plan.semantic.keys().copied().collect();
        if let Some((fixed, count)) = semantic_fix::apply(source, &semantic) {
            applied.extend(plan.semantic.into_values());
            add_count(counts, SEMANTIC_NAMES, count);
            return Some(fixed);
        }
        if let Some((fixed, findings)) = replaced(source, plan.replacements) {
            for rule in &plan.order {
                let count = findings
                    .iter()
                    .filter(|finding| finding.key.rule == *rule)
                    .count();
                add_count(counts, rule, count);
            }
            applied.extend(findings);
            return Some(fixed);
        }
        // The edits of a heading hold only together, so they wait for a pass without other edits.
        let headings = plan.headings.keys().copied().collect();
        let (fixed, count) = crate::lint::fix_heading_ids(source, Some(self.options), &headings)?;
        applied.extend(plan.headings.into_values());
        add_count(counts, HEADING_IDS, count);
        Some(fixed)
    }

    fn plan(&self, linted: &Linted) -> Plan {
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
                "plus-attach" => {
                    plus_replacement(plus.get_or_init(|| crate::lint::plus_fixes(source)), start)
                }
                _ => fragment_candidate(source, rule, start, end),
            };
            if replacement.is_none() && !matches!(rule, HEADING_IDS | SEMANTIC_NAMES) {
                continue;
            }
            let site = linted.site(start);
            let ordinal = ordinals.entry((rule, site.line)).or_default();
            let key = Key {
                rule: rule.to_string(),
                line: site.line,
                ordinal: *ordinal,
            };
            *ordinal += 1;
            if !self.excluded.contains(&key) {
                plan.add((start, end), Finding { key, site }, replacement);
            }
        }
        plan
    }

    /// Holds back all edits of a rule that still reports a finding. The edits of the three rules named here do not
    /// depend on each other.
    fn exclude_incomplete(&mut self, fixed: &Linted, applied: &[Finding]) -> bool {
        let before = self.excluded.len();
        let rules: BTreeSet<&str> = applied
            .iter()
            .map(|finding| finding.key.rule.as_str())
            .collect();
        for rule in rules {
            if !matches!(rule, HEADING_IDS | SEMANTIC_NAMES | FENCE_TITLE) && fixed.has(rule) {
                self.exclude_rule(rule, applied);
            }
        }
        self.excluded.len() > before
    }

    /// Holds back the last edit at or before each added finding, or every edit of its rule.
    fn exclude_cause(
        &mut self,
        added: &BTreeSet<Site>,
        applied: &[Finding],
        whole_rule: bool,
    ) -> bool {
        let before = self.excluded.len();
        let mut findings: Vec<&Finding> = applied.iter().collect();
        findings.sort_by_key(|finding| Reverse(finding.site));
        let mut findings = findings.into_iter().peekable();
        let mut rules = BTreeSet::new();
        for site in added.iter().rev() {
            while findings
                .next_if(|finding| finding.site > *site || self.excluded.contains(&finding.key))
                .is_some()
            {}
            let Some(finding) = findings.next() else {
                break;
            };
            self.excluded.insert(finding.key.clone());
            rules.insert(finding.key.rule.as_str());
        }
        if whole_rule {
            for rule in rules {
                self.exclude_rule(rule, applied);
            }
        }
        self.excluded.len() > before
    }

    fn exclude_rule(&mut self, rule: &str, applied: &[Finding]) {
        let of_rule = applied.iter().filter(|finding| finding.key.rule == rule);
        self.excluded
            .extend(of_rule.map(|finding| finding.key.clone()));
    }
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

/// The source with every replacement that meets no other, or `None` without one. Two rules that report one range with
/// different replacements leave it to the author.
fn replaced(source: &str, replacements: Replacements) -> Option<(String, Vec<Finding>)> {
    let mut changes: Vec<_> = replacements
        .into_iter()
        .filter(|(_, found)| found.iter().all(|other| other.text == found[0].text))
        .collect();
    changes.sort_by_key(|(range, _)| Reverse(range.0));
    let mut fixed = source.to_string();
    let mut boundary = source.len();
    let mut findings = Vec::new();
    for ((start, end), found) in changes {
        if end > boundary {
            continue;
        }
        let Some(replacement) = found.into_iter().next() else {
            continue;
        };
        fixed.replace_range(start..end, &replacement.text);
        findings.push(replacement.finding);
        boundary = start;
    }
    (!findings.is_empty()).then_some((fixed, findings))
}

/// A plus-free rewrite may turn a literal plus into a new hint while the tree stays the same.
fn plus_refused_allowed(original: &Linted, fixed: &Linted, applied: &[Finding]) -> bool {
    fixed.has("plus-refused")
        && applied
            .iter()
            .all(|finding| finding.key.rule == "plus-attach")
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
        "djot-plus-bullet" => text
            .find('+')
            .map(|at| format!("{}-{}", &text[..at], &text[at + 1..])),
        _ => None,
    }
}
