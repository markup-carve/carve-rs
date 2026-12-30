//! Which edits an attempt of the fixes holds back after a run.
use super::{
    CodeText, FENCE_TITLE, Finding, Fixer, HEADING_IDS, KeptText, Linted, PLUS_ATTACH, PLUS_BULLET,
    Run, SEMANTIC_NAMES, Site, final_range,
};
use crate::api;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::BTreeSet;

/// Findings on table rows and columns, which a fixed `+` mark brings where the original line was text.
const SHOWN_BY_BULLETS: [&str; 5] = [
    "comment-splits-table-row",
    "list-item-body-below-content-column",
    "list-marker-below-content-column",
    "markdown-table-separator-row",
    "uneven-list-indent",
];

impl Fixer<'_> {
    /// Holds back each edit in text that is code in the fixed source, or with `all` every edit of its rule. The fix of a
    /// plus keeps the tree, so only that of a bullet before it, in its pass or a later one, can make code of it.
    pub(super) fn exclude_code(&mut self, fixed: &Linted, run: &Run, all: bool) -> bool {
        let bullets: Vec<(usize, usize)> = run
            .applied
            .iter()
            .filter(|finding| finding.key.rule == PLUS_BULLET)
            .map(|finding| (finding.pass, final_range(finding, &run.places).start))
            .collect();
        if bullets.is_empty() {
            return false;
        }
        let code = CodeText::read(fixed.prepared.document().document(), &fixed.source);
        if code.is_empty() {
            return false;
        }
        let before = self.excluded.len() + self.in_code.len();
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
    pub(super) fn exclude_incomplete(&mut self, fixed: &Linted, run: &Run) -> bool {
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
    pub(super) fn exclude_cause(
        &mut self,
        added: &BTreeSet<Site>,
        applied: &[Finding],
        count: usize,
    ) -> bool {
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

/// The codes whose new findings hold back no fix of the run.
pub(super) fn allowed_codes(
    original: &Linted,
    fixed: &Linted,
    applied: &[Finding],
) -> Vec<&'static str> {
    let mut codes = Vec::new();
    if plus_refused_allowed(original, fixed, applied) {
        codes.push("plus-refused");
    }
    if applied
        .iter()
        .any(|finding| finding.key.rule == PLUS_BULLET)
    {
        codes.extend(SHOWN_BY_BULLETS);
    }
    codes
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
