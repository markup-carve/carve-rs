//! Rule selection and reporting from the pinned 0.2 lint model, compiled once per process.
#![allow(clippy::indexing_slicing, clippy::cast_possible_truncation)]

use super::data_interpreter::{
    EachProgram, Eval, Expr, F, Facts, Pattern, Program, Scope, Val, entry_quick_tests, field_expr,
    held_literals, holds, pattern, quick_rejects, quick_tests,
};
use super::data_model::{LineRec, Node, Records, Subject};
use super::pairs;
use super::{Holder, LintOptions, Range, active_catalog, lines::Line};
use crate::diagnostic::Diagnostic;
use crate::source::Source;
use crate::view::V;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::rc::Rc;
use std::sync::OnceLock;

mod generated {
    include!(concat!(env!("OUT_DIR"), "/lint_model_gen.rs"));
}

/// The lint model without its rules: the field lists and leaf sets the rules name.
#[allow(clippy::expect_used)] // The pinned model is a checked build input.
fn model() -> &'static Value {
    static MODEL: OnceLock<Value> = OnceLock::new();
    MODEL.get_or_init(|| serde_json::from_str(generated::MODEL).expect("pinned lint model"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Over {
    Line,
    Block,
    Inline,
    Attribute,
}

struct Entry {
    when: Option<Expr>,
    /// The quick tests of `when` that run before anything stateful.
    quick: Vec<usize>,
    message: usize,
    start: Option<&'static Expr>,
    end: Option<&'static Expr>,
    own_start: Option<Expr>,
    own_end: Option<Expr>,
    values: Vec<(&'static str, Expr)>,
}

struct Each {
    subject: Expr,
    pattern: Option<Pattern>,
    /// `pairs`: the mark of the pair scan and whether it is strict (C2-W-147).
    pairs: Option<(&'static str, bool)>,
    base: Option<Expr>,
}

/// A rule of the model: what rule selection reads, and the rest compiled when a document first reaches
/// it, so a call pays only for the rules its document can trigger (carve#6487).
struct Rule {
    id: &'static str,
    over: Over,
    types: Option<&'static [&'static str]>,
    verbatim: &'static [&'static str],
    json: &'static str,
    value: OnceLock<&'static Value>,
    body: OnceLock<Body>,
    program: &'static Program,
}

impl Rule {
    /// The rule as the model writes it, parsed once; compiled expressions borrow from it for good.
    #[allow(clippy::expect_used)] // The pinned model is a checked build input.
    fn value(&self) -> &'static Value {
        self.value.get_or_init(|| {
            Box::leak(Box::new(
                serde_json::from_str(self.json).expect("pinned lint rule"),
            ))
        })
    }
}

impl std::ops::Deref for Rule {
    type Target = Body;

    fn deref(&self) -> &Body {
        self.body.get_or_init(|| compile_rule(self.value()))
    }
}

struct Body {
    lets: Vec<Expr>,
    when: Option<Expr>,
    each: Option<Each>,
    entries: Vec<Entry>,
    /// The quick tests of `when`, by index into its top-level `all`.
    quick: Vec<usize>,
}

struct Compiled {
    rules: Vec<Rule>,
    ids: HashSet<&'static str>,
    verbatim_leaves: Vec<&'static str>,
    /// Every inline rule over `text` first requires a `[` in its text.
    text_needs_bracket: bool,
}

fn names(value: &'static Value) -> Vec<&'static str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

fn compile_rule(rule: &'static Value) -> Body {
    let let_names: Vec<&'static str> = rule
        .get("let")
        .and_then(Value::as_object)
        .map(|lets| lets.keys().map(String::as_str).collect())
        .unwrap_or_default();
    let scope = Scope {
        model: model(),
        lets: &let_names,
        rule,
    };
    let lets = let_names
        .iter()
        .map(|name| scope.compile(&rule["let"][*name]))
        .collect();
    let values = |object: &'static Value| -> Vec<(&'static str, &'static Value)> {
        object
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| (key.as_str(), value))
            .collect()
    };
    let shared = values(&rule["values"]);
    let mut entries: Vec<Entry> = rule["report"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let mut merged = shared.clone();
            for (key, value) in values(&entry["values"]) {
                if let Some(slot) = merged.iter_mut().find(|(name, _)| *name == key) {
                    slot.1 = value;
                } else {
                    merged.push((key, value));
                }
            }
            let when = entry.get("when").map(|when| scope.compile(when));
            Entry {
                quick: when.as_ref().map(entry_quick_tests).unwrap_or_default(),
                when,
                message: entry["message"].as_u64().unwrap_or(0) as usize,
                start: None,
                end: None,
                own_start: entry.get("start").map(|start| scope.compile(start)),
                own_end: entry.get("end").map(|end| scope.compile(end)),
                values: merged
                    .into_iter()
                    .map(|(key, value)| (key, scope.compile(value)))
                    .collect(),
            }
        })
        .collect();
    let each = rule.get("each").and_then(|each| {
        let pairs = each["pairs"].as_array();
        let items = pairs.or_else(|| each["matches"].as_array())?;
        let subject = items.first()?;
        let base = match subject.get("f").and_then(Value::as_str) {
            Some("text") => Some(field_expr("start")),
            Some("body") => Some(field_expr("body_start")),
            _ => None,
        };
        Some(Each {
            subject: scope.compile(subject),
            pattern: items
                .get(1)
                .and_then(Value::as_str)
                .filter(|_| pairs.is_none())
                .and_then(|text| pattern(text, "")),
            pairs: pairs.and_then(|items| {
                let mark = items.get(1)?.as_str()?;
                Some((mark, items.get(2).and_then(Value::as_str) == Some("strict")))
            }),
            base,
        })
    });
    let when = rule.get("when").map(|when| scope.compile(when));
    // An entry without its own range reads the rule's; both live as long as the rule list.
    let range: Option<&'static (Expr, Expr)> = rule.get("range").map(|range| {
        &*Box::leak(Box::new((
            scope.compile(&range["start"]),
            scope.compile(&range["end"]),
        )))
    });
    for entry in &mut entries {
        entry.start = range.map(|(start, _)| start);
        entry.end = range.map(|(_, end)| end);
    }
    Body {
        lets,
        each,
        entries,
        quick: when.as_ref().map(quick_tests).unwrap_or_default(),
        when,
    }
}

fn compiled() -> &'static Compiled {
    static COMPILED: OnceLock<Compiled> = OnceLock::new();
    COMPILED.get_or_init(|| {
        let rules: Vec<Rule> = generated::RULES
            .iter()
            .enumerate()
            .map(|(index, &(id, over, types, verbatim, json))| Rule {
                id,
                over: match over {
                    Some("block") => Over::Block,
                    Some("inline") => Over::Inline,
                    Some("attribute") => Over::Attribute,
                    _ => Over::Line,
                },
                types,
                verbatim,
                json,
                value: OnceLock::new(),
                body: OnceLock::new(),
                program: &super::data_interpreter::PROGRAMS[index],
            })
            .collect();
        let text_rules: Vec<&Rule> = rules
            .iter()
            .filter(|rule| {
                rule.over == Over::Inline && rule.types.is_some_and(|types| types.contains(&"text"))
            })
            .collect();
        let text_needs_bracket = !text_rules.is_empty()
            && text_rules.iter().all(|rule| {
                rule.value()["when"]["contains"]
                    .as_array()
                    .is_some_and(|args| {
                        args.first().is_some_and(|value| value["f"] == "text")
                            && args.get(1).is_some_and(|value| value == "[")
                    })
            });
        Compiled {
            ids: rules.iter().map(|rule| rule.id).collect(),
            rules,
            verbatim_leaves: names(&model()["verbatim_leaves"]),
            text_needs_bracket,
        }
    })
}

pub(super) fn modeled_ids() -> &'static HashSet<&'static str> {
    &compiled().ids
}

fn report(
    rule: &'static Rule,
    open: u64,
    eval: &mut Eval<'_, '_>,
    out: &mut Vec<Diagnostic>,
    path: &dyn Fn() -> String,
) {
    for (at, entry) in rule.program.entries.iter().enumerate() {
        if at < 64 && open & (1 << at) == 0 {
            continue;
        }
        if !entry
            .when
            .is_none_or(|when| super::data_interpreter::truth(&when(eval)))
        {
            continue;
        }
        let offset = |eval: &mut Eval<'_, '_>,
                      f: Option<super::data_interpreter::GeneratedExpr>| {
            f.map_or(0, |f| match f(eval) {
                Val::Num(n) => n.max(0) as usize,
                _ => 0,
            })
        };
        let start = offset(eval, entry.start.or(rule.program.range_start));
        let end = offset(eval, entry.end.or(rule.program.range_end));
        let source = eval.records.positions();
        if start > end || end > source.text().len() {
            return;
        }
        let values: Vec<(&str, std::borrow::Cow<'_, str>)> = entry
            .values
            .iter()
            .map(|(key, expression)| {
                (*key, {
                    let value = expression(eval);
                    eval.generated_text(&value)
                })
            })
            .collect();
        let refs: Vec<(&str, &str)> = values
            .iter()
            .map(|(key, value)| (*key, value.as_ref()))
            .collect();
        let mut diagnostic = Diagnostic::nth(
            rule.id,
            entry.message as usize,
            &refs,
            None,
            Some(source.pos(start, end)),
        );
        diagnostic.path = Some(path());
        out.push(diagnostic);
        return;
    }
}

fn run_rule<'a>(
    (rule, open): (&'static Rule, u64),
    records: &Records<'a>,
    subject: Subject<'_, 'a>,
    line_index: usize,
    out: &mut Vec<Diagnostic>,
    path: &dyn Fn() -> String,
) {
    if let Some(when) = &rule.when
        && quick_rejects(when, &rule.quick, records, &subject)
    {
        return;
    }
    // Every open entry failing a quick test means no report, whatever the rule's own test says.
    if rule.entries.iter().enumerate().all(|(at, entry)| {
        (at < 64 && open & (1 << at) == 0)
            || entry
                .when
                .as_ref()
                .is_some_and(|when| quick_rejects(when, &entry.quick, records, &subject))
    }) {
        return;
    }
    let line = &records.lines[line_index];
    let mut eval = Eval {
        records,
        subject,
        line: line.text,
        line_start: line.start,
        lets: &rule.lets,
        generated_lets: Some(rule.program.lets),
        vars: Vec::new(),
        item: None,
        spans: Vec::new(),
        base: 0,
    };
    if !rule
        .program
        .when
        .is_none_or(|when| super::data_interpreter::truth(&when(&mut eval)))
    {
        return;
    }
    let Some(each) = &rule.program.each else {
        report(rule, open, &mut eval, out, path);
        return;
    };
    run_each(rule, open, each, &mut eval, out, path);
}

/// The report entries of a rule with `each`, once per match or pair of its text.
fn run_each(
    rule: &'static Rule,
    open: u64,
    each: &EachProgram,
    eval: &mut Eval<'_, '_>,
    out: &mut Vec<Diagnostic>,
    path: &dyn Fn() -> String,
) {
    let subject = (each.subject)(eval);
    let Val::Str(text) = subject else {
        return;
    };
    let base = match (each.base)(eval) {
        Val::Num(n) => n.max(0) as usize,
        _ => 0,
    };
    if each.kind == "pairs" {
        let (mark, strict) = (each.pattern, each.strict);
        for pair in pairs::scan(&text, mark, strict) {
            eval.spans.clear();
            eval.spans.extend(pair);
            eval.base = base;
            report(rule, open, eval, out, path);
        }
        return;
    }
    let Some(pattern) = rule.each.as_ref().and_then(|each| each.pattern.as_ref()) else {
        return;
    };
    if let Some(branches) = &pattern.branches {
        for found in pattern.re.find_iter(&text) {
            let (from, span) = (found.start(), found.as_str());
            eval.spans.clear();
            let branch = branches.iter().find(|(re, _)| re.is_match(span));
            if let Some((re, groups)) = branch.filter(|(_, groups)| !groups.is_empty())
                && let Some(captures) = re.captures(span)
            {
                for &(name, index) in groups {
                    if let Some(group) = captures.get(index) {
                        eval.spans
                            .push((name, from + group.start(), from + group.end()));
                    }
                }
            }
            eval.base = base;
            report(rule, open, eval, out, path);
        }
        return;
    }
    for found in pattern.re.captures_iter(&text) {
        eval.spans.clear();
        for &(name, index) in &pattern.groups {
            if let Some(span) = found.get(index) {
                eval.spans.push((name, span.start(), span.end()));
            }
        }
        eval.base = base;
        report(rule, open, eval, out, path);
    }
}

/// A multiplicative hash for the small integer keys of the line buckets.
#[derive(Default)]
struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            let mut word = [0; 8];
            word.copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
        let mut tail = [0; 8];
        tail[..chunks.remainder().len()].copy_from_slice(chunks.remainder());
        self.write_u64(u64::from_le_bytes(tail) ^ (bytes.len() as u64) << 56);
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }

    fn write_u8(&mut self, value: u8) {
        self.write_u64(u64::from(value));
    }

    fn write_u16(&mut self, value: u16) {
        self.write_u64(u64::from(value));
    }

    fn write_usize(&mut self, value: usize) {
        self.write_u64(value as u64);
    }
}

/// The address of a type name: the parse hands out the same `&'static str` for a type, so this finds
/// a known bucket without comparing text; a second address for the same text only adds an alias.
fn address(text: &str) -> (usize, usize) {
    (text.as_ptr() as usize, text.len())
}

fn type_matches(rule: &Rule, kind: &str) -> bool {
    rule.types
        .as_ref()
        .is_none_or(|types| types.contains(&kind))
}

/// Runs the active rules of the model over the records of one parse, lines first, then nodes in tree order.
#[allow(clippy::too_many_arguments)]
pub(super) fn run<'a, 't: 'a>(
    source: &'a str,
    positions: &'a Source<'a>,
    ranges: &'a [Range<'a>],
    holders: &'a [Holder],
    nodes: &'a dyn super::data_model::NodeTree,
    values: &[V<'t>],
    tree: V<'t>,
    model: &'a [Line],
    options: &LintOptions,
) -> Vec<Diagnostic> {
    let active: Vec<usize> = compiled()
        .rules
        .iter()
        .enumerate()
        .filter(|(_, rule)| active_catalog(rule.id, options))
        .map(|(at, _)| at)
        .collect();
    let mut out = Vec::new();
    if active.is_empty() {
        return out;
    }
    // The id records read the heading ids of the run's options; the tree here has the default ones.
    let generated = (options.heading_ids != crate::options::HeadingIds::default()).then(|| {
        let opts = crate::Options {
            heading_ids: options.heading_ids,
            ..crate::Options::default()
        };
        let mut ids = HashMap::new();
        crate::with_lint_tree(source, &opts, &opts, true, |tree, _| {
            if let Some(tree) = tree {
                super::data_model::heading_ids(tree, &mut ids);
            }
        });
        ids
    });
    let mut records = Records::new(
        source,
        positions,
        ranges,
        holders,
        nodes,
        model,
        super::data_model::TreeFacts::read(
            ranges,
            values,
            Some(tree),
            generated.as_ref(),
            options.raw_html,
            source.len(),
        ),
        options.extensions.clone(),
    );
    CACHE.with(|cache| {
        // A nested lint (none today) gets buckets of its own instead of the shared ones.
        let mut own;
        let mut shared = cache.try_borrow_mut();
        let cache = if let Ok(cache) = shared.as_deref_mut() {
            cache
        } else {
            own = Cache::default();
            &mut own
        };
        if cache.active != active {
            *cache = Cache::new(active);
        }
        if !cache.attribute_rules.is_empty() && source.contains('{') {
            records.read_attributes(values);
        }
        run_lines(&records, cache, &mut out);
        run_nodes(&records, cache, &mut out);
        run_text_runs(&records, cache, &mut out);
        run_attributes(&records, cache, &mut out);
    });
    out
}

/// The rules of a bucket with the report entries its facts leave open (bit `i` for entry `i`; entries
/// past 64 always run), shared between the calls that meet the same facts.
type Bucket = Rc<[(&'static Rule, u64)]>;

/// The rules the facts do not rule out, each with its open report entries.
fn open_rules(
    rules: &[&'static Rule],
    facts: &Facts<'_>,
    over_line: bool,
    keep: impl Fn(&Rule) -> bool,
) -> Vec<(&'static Rule, u64)> {
    rules
        .iter()
        .copied()
        .filter(|rule| {
            keep(rule)
                && rule
                    .when
                    .as_ref()
                    .is_none_or(|when| facts.decide(when, over_line) != Some(false))
        })
        .map(|rule| {
            let mut open = u64::MAX;
            for (at, entry) in rule.entries.iter().enumerate().take(64) {
                if entry
                    .when
                    .as_ref()
                    .is_some_and(|when| facts.skips(when, over_line))
                {
                    open &= !(1 << at);
                }
            }
            (rule, open)
        })
        .filter(|(_, open)| *open != 0)
        .collect()
}
type Small<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;

/// The active rules of the last calls and their buckets, keyed by the facts that decide them; a call
/// with other active rules starts over.
#[derive(Default)]
struct Cache {
    active: Vec<usize>,
    line_rules: Vec<&'static Rule>,
    block_rules: Vec<&'static Rule>,
    inline_rules: Vec<&'static Rule>,
    attribute_rules: Vec<&'static Rule>,
    literals: Vec<(bool, &'static str)>,
    lines: Small<String, Small<u64, Bucket>>,
    blocks: Small<String, Small<String, [Option<Bucket>; 8]>>,
    inlines: Small<String, Small<u16, Bucket>>,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

impl Cache {
    fn new(active: Vec<usize>) -> Self {
        let rules = &compiled().rules;
        let over = |kind: Over| -> Vec<&'static Rule> {
            active
                .iter()
                .map(|at| &rules[*at])
                .filter(|rule| rule.over == kind)
                .collect()
        };
        let line_rules = over(Over::Line);
        let mut literals = Vec::new();
        for rule in &line_rules {
            if let Some(when) = &rule.when {
                held_literals(when, &mut literals);
            }
        }
        // The key keeps 31 bits for literals; a literal past them is simply not decided.
        literals.truncate(31);
        Self {
            line_rules,
            block_rules: over(Over::Block),
            inline_rules: over(Over::Inline),
            attribute_rules: over(Over::Attribute),
            literals,
            active,
            ..Self::default()
        }
    }

    fn line(
        &mut self,
        leaf: &str,
        key: u64,
        make: impl FnOnce(&Self) -> Vec<(&'static Rule, u64)>,
    ) -> Bucket {
        if let Some(bucket) = self.lines.get(leaf).and_then(|known| known.get(&key)) {
            return bucket.clone();
        }
        let bucket: Bucket = make(self).into();
        self.lines
            .entry(leaf.to_owned())
            .or_default()
            .insert(key, bucket.clone());
        bucket
    }

    fn block(&mut self, key: BlockKey<'_>) -> Bucket {
        let (kind, parent, attributed, image_line, first_child) = key;
        let slot =
            usize::from(attributed) * 4 + usize::from(image_line) * 2 + usize::from(first_child);
        if let Some(bucket) = self
            .blocks
            .get(kind)
            .and_then(|known| known.get(parent))
            .and_then(|known| known[slot].as_ref())
        {
            return bucket.clone();
        }
        let bucket: Bucket = block_bucket(&self.block_rules, key).into();
        self.blocks
            .entry(kind.to_owned())
            .or_default()
            .entry(parent.to_owned())
            .or_default()[slot] = Some(bucket.clone());
        bucket
    }

    fn inline(&mut self, key: InlineKey<'_>) -> Bucket {
        let (kind, first) = key;
        let slot = first.map_or(256, u16::from);
        if let Some(bucket) = self.inlines.get(kind).and_then(|known| known.get(&slot)) {
            return bucket.clone();
        }
        let bucket: Bucket = inline_bucket(&self.inline_rules, key).into();
        self.inlines
            .entry(kind.to_owned())
            .or_default()
            .insert(slot, bucket.clone());
        bucket
    }
}

/// The line rules a bucket of lines needs: those its facts do not rule out.
fn line_bucket(
    rules: &[&'static Rule],
    literals: &[(bool, &'static str)],
    line: &LineRec<'_>,
    first: bool,
    prev_same: bool,
    held: u64,
) -> Vec<(&'static Rule, u64)> {
    let leaf = line.leaf_kind;
    let verbatim = compiled().verbatim_leaves.contains(&leaf);
    let holds: Vec<(bool, &'static str, bool)> = literals
        .iter()
        .enumerate()
        .map(|(bit, (on_body, needle))| (*on_body, *needle, held & (1 << bit) != 0))
        .collect();
    let facts = Facts {
        kind: leaf,
        parent: None,
        text_first: Some(line.text.as_bytes().first().copied()),
        body_first: Some(line.body().as_bytes().first().copied()),
        flags: &[(F::LeafFirst, first), (F::PrevSameLeaf, prev_same)],
        first_child: None,
        holds: &holds,
    };
    open_rules(rules, &facts, true, |rule| {
        !verbatim || rule.verbatim.contains(&leaf)
    })
}

fn possible_line_literals(
    records: &Records<'_>,
    literals: &[(bool, &'static str)],
) -> Vec<(usize, bool, &'static str)> {
    // A line's text and body are slices of the source, with escaped punctuation possibly
    // hidden. A literal absent from the source cannot be held by any line in this call.
    literals
        .iter()
        .enumerate()
        .filter(|(_, (_, needle))| holds(records.positions().text(), needle))
        .map(|(bit, (on_body, needle))| (bit, *on_body, *needle))
        .collect()
}

fn line_literal_mask(line: &LineRec<'_>, possible: &[(usize, bool, &str)]) -> u64 {
    let mut held = 0u64;
    for &(bit, on_body, needle) in possible {
        if holds(if on_body { line.body() } else { line.text }, needle) {
            held |= 1 << bit;
        }
    }
    held
}

fn run_lines(records: &Records<'_>, cache: &mut Cache, out: &mut Vec<Diagnostic>) {
    let quote_fence = cache
        .line_rules
        .iter()
        .any(|rule| rule.id == "quote-fence-ends-the-quote-above");
    let mut leaves: Vec<&str> = Vec::new();
    let possible = possible_line_literals(records, &cache.literals);
    let mut by_key: Small<u64, usize> = HashMap::default();
    let mut buckets: Vec<Bucket> = Vec::new();
    // Neighboring lines often share their facts: the last key is checked before the map.
    let mut last: Option<(u64, usize)> = None;
    for (index, line) in records.lines.iter().enumerate() {
        let leaf = line.leaf_kind;
        let at = leaves
            .iter()
            // A second address for the same leaf type only adds a bucket with the same rules.
            .position(|known| std::ptr::eq(*known, leaf))
            .unwrap_or_else(|| {
                leaves.push(leaf);
                leaves.len() - 1
            });
        let text = line.text.as_bytes().first().copied();
        let body = line.body().as_bytes().first().copied();
        let first = records.leaf_first(index);
        let prev_same = records.prev_same_leaf(index);
        let held = line_literal_mask(line, &possible);
        // Bits: 31 literals, 9 each for the first byte of body and text, then the two flags.
        let facts = (u64::from(prev_same) << 50)
            | (u64::from(first) << 49)
            | (u64::from(text.map_or(256, u16::from)) << 40)
            | (u64::from(body.map_or(256, u16::from)) << 31)
            | held;
        let key = ((at as u64) << 51) | facts;
        let found = match last {
            Some((known, found)) if known == key => found,
            _ => *by_key.entry(key).or_insert_with(|| {
                buckets.push(cache.line(leaf, facts, |cache| {
                    line_bucket(
                        &cache.line_rules,
                        &cache.literals,
                        line,
                        first,
                        prev_same,
                        held,
                    )
                }));
                buckets.len() - 1
            }),
        };
        last = Some((key, found));
        let path = || records.line_path(index);
        for rule in buckets[found].iter() {
            // These catalog rows can report only when their line contains a marker at the
            // candidate position. Test the necessary source mark before evaluating their lets.
            if rule.0.id == "block-marker-as-text"
                && !line
                    .text
                    .bytes()
                    .any(|byte| matches!(byte, b'~' | b':' | b'{'))
            {
                continue;
            }
            if rule.0.id == "description-separator-below-content-column" {
                let after = super::data_model::quoted_start_pub(line.text, usize::MAX);
                if !line.text.get(after..).unwrap_or("").starts_with(':') {
                    continue;
                }
            }
            run_rule(*rule, records, Subject::Line(index), index, out, &path);
        }
        if quote_fence {
            report_list_quote_fence(records, index, out);
        }
    }
}

/// The raw-line model misses a quote mark behind a list marker on the prior line.
fn report_list_quote_fence(records: &Records<'_>, index: usize, out: &mut Vec<Diagnostic>) {
    let Some(previous) = index.checked_sub(1).and_then(|at| records.lines.get(at)) else {
        return;
    };
    let line = &records.lines[index];
    if !line.text.contains("::: >")
        || compiled().verbatim_leaves.contains(&line.leaf_kind)
        || previous.quote_depth() <= line.quote_depth()
        || previous
            .text
            .trim_start_matches([' ', '\t'])
            .starts_with('>')
    {
        return;
    }
    let trimmed = line.text.trim_end_matches([' ', '\t']);
    let opener = trimmed.trim_start_matches([' ', '\t']);
    if !opener.starts_with("::: >") {
        return;
    }
    let start = line.start + trimmed.len() - opener.len();
    let Some(owner_column) = records.quote_item_column(index - 1, index) else {
        return;
    };
    if records.column_at(start, line.quote_depth()) < owner_column {
        return;
    }
    let mut finding = Diagnostic::new(
        "quote-fence-ends-the-quote-above",
        &[],
        None,
        Some(records.positions().pos(start, line.start + trimmed.len())),
    );
    finding.path = Some(records.line_path(index));
    out.push(finding);
}

/// What a block's bucket is keyed by: its type, its parent's type, its `attributed` and `image_line`,
/// and whether it is the first child.
type BlockKey<'a> = (&'a str, &'a str, bool, bool, bool);
/// A block key by the addresses of its type names.
type BlockAlias = ((usize, usize), (usize, usize), bool, bool, bool);
/// What an inline's bucket is keyed by: its type and the first byte of its text.
type InlineKey<'a> = (&'a str, Option<u8>);

fn block_bucket(rules: &[&'static Rule], key: BlockKey<'_>) -> Vec<(&'static Rule, u64)> {
    let (kind, parent, attributed, image_line, first_child) = key;
    let facts = Facts {
        kind,
        parent: Some(parent),
        text_first: None,
        body_first: None,
        flags: &[(F::Attributed, attributed), (F::ImageLine, image_line)],
        first_child: Some(first_child),
        holds: &[],
    };
    open_rules(rules, &facts, false, |rule| type_matches(rule, kind))
}

fn inline_bucket(rules: &[&'static Rule], key: InlineKey<'_>) -> Vec<(&'static Rule, u64)> {
    let (kind, first) = key;
    let facts = Facts {
        kind,
        parent: None,
        text_first: Some(first),
        body_first: None,
        flags: &[],
        first_child: None,
        holds: &[],
    };
    open_rules(rules, &facts, false, |rule| {
        rule.types
            .as_ref()
            .is_some_and(|types| types.contains(&kind))
    })
}

/// C2-W-140: the inline rules that name `text_run`, over each text run.
fn run_text_runs(records: &Records<'_>, cache: &mut Cache, out: &mut Vec<Diagnostic>) {
    let mut hints = Vec::new();
    let mut wanted = false;
    for rule in &cache.inline_rules {
        if !rule
            .types
            .as_ref()
            .is_some_and(|types| types.contains(&"text_run"))
        {
            continue;
        }
        wanted = true;
        if !matches!(rule.when.as_ref(), Some(Expr::Contains(_))) {
            hints.clear();
            break;
        }
        let mut literals = Vec::new();
        if let Some(when) = &rule.when {
            held_literals(when, &mut literals);
        }
        // A rule without a necessary literal must see every text run.
        if literals.is_empty() {
            hints.clear();
            break;
        }
        hints.extend(
            literals
                .into_iter()
                .filter(|(body, _)| !body)
                .map(|(_, text)| text),
        );
    }
    if !wanted {
        return;
    }
    for at in 0..records.ranges.len() {
        let Some(record) = records.text_run(at) else {
            continue;
        };
        if !hints.is_empty() && !hints.iter().any(|needle| holds(record.text(), needle)) {
            continue;
        }
        let bucket = cache.inline(("text_run", record.first_byte()));
        // C2-W-157: a text run has no node; it names the node whose children make it.
        let path = || records.run_holder_path(record.range);
        for rule in bucket.iter() {
            run_rule(
                *rule,
                records,
                Subject::Inline(&record),
                record.line_index,
                out,
                &path,
            );
        }
    }
}

/// C2-W-148: the attribute rules over each attribute record whose owner has a type they name.
fn run_attributes(records: &Records<'_>, cache: &Cache, out: &mut Vec<Diagnostic>) {
    for (at, part) in records.attributes.parts.iter().enumerate() {
        let owner = &records.attributes.owners[part.owner as usize];
        let range = &records.ranges[owner.range as usize];
        let kind = if range.kind == "comment" && range.form_block {
            "comment_block"
        } else {
            range.kind
        };
        let line_index = records
            .positions()
            .line_of(part.start)
            .min(records.lines.len().saturating_sub(1));
        let path = || records.path_of(owner.range);
        for rule in &cache.attribute_rules {
            if type_matches(rule, kind) {
                run_rule(
                    (rule, u64::MAX),
                    records,
                    Subject::Attribute(at as u32),
                    line_index,
                    out,
                    &path,
                );
            }
        }
    }
}

fn node_candidate(kind: &str, has_attrs: bool, raw: &str, text_needs_bracket: bool) -> bool {
    if kind == "text" && text_needs_bracket {
        return raw.contains('[');
    }
    kind != "table_cell"
        || has_attrs
        || raw
            .bytes()
            .any(|byte| matches!(byte, b'<' | b'>' | b'~' | b'?' | b'^' | b'{'))
}

fn first_footnote_starts(records: &Records<'_>, rules: &[&Rule]) -> HashMap<String, usize> {
    let mut first = HashMap::new();
    if !rules
        .iter()
        .any(|rule| rule.id == "unused-footnote-definition")
    {
        return first;
    }
    for (at, range) in records.ranges.iter().enumerate() {
        if range.kind == "footnote"
            && let Some(key) = records.footnote_key(at as u32)
        {
            first
                .entry(key)
                .and_modify(|start: &mut usize| *start = (*start).min(range.start))
                .or_insert(range.start);
        }
    }
    first
}

fn later_unused_footnote(
    records: &Records<'_>,
    first: &HashMap<String, usize>,
    rule: &Rule,
    range: u32,
) -> bool {
    rule.id == "unused-footnote-definition"
        && records.footnote_key(range).is_some_and(|key| {
            first
                .get(&key)
                .is_some_and(|start| *start < records.ranges[range as usize].start)
        })
}

fn run_nodes<'a>(records: &Records<'a>, cache: &mut Cache, out: &mut Vec<Diagnostic>) {
    let text_needs_bracket = compiled().text_needs_bracket;
    let first_footnotes = first_footnote_starts(records, &cache.block_rules);
    let mut block_alias: Small<BlockAlias, usize> = HashMap::default();
    let mut inline_alias: Small<((usize, usize), u16), usize> = HashMap::default();
    let buckets: RefCell<Vec<Bucket>> = RefCell::new(Vec::new());
    let add = |bucket: Bucket| {
        let mut buckets = buckets.borrow_mut();
        buckets.push(bucket);
        buckets.len() - 1
    };
    let mut found_block = 0;
    let mut found_inline = 0;
    let cache = RefCell::new(cache);
    for (at, range) in records.ranges.iter().enumerate() {
        // Candidate tests precede the node record, its holder walk and the bucket lookup.
        // Every text rule needs `[`, and the cell rules need an alignment, span or attribute mark.
        let raw = records
            .positions()
            .text()
            .get(range.start..range.end)
            .unwrap_or("");
        if !node_candidate(range.kind, range.has_attrs, raw, text_needs_bracket) {
            continue;
        }
        let mut block = |kind: &'a str, parent: &'a str| {
            let key = (
                kind,
                parent,
                range.has_attrs,
                range.image_line,
                range.index == 0,
            );
            found_block = *block_alias
                .entry((address(kind), address(parent), key.2, key.3, key.4))
                .or_insert_with(|| add(cache.borrow_mut().block(key)));
            !buckets.borrow()[found_block].is_empty()
        };
        let mut inline = |kind: &'a str, text: &'a str| {
            let first = text.as_bytes().first().copied();
            found_inline = *inline_alias
                .entry((address(kind), first.map_or(256, u16::from)))
                .or_insert_with(|| add(cache.borrow_mut().inline((kind, first))));
            !buckets.borrow()[found_inline].is_empty()
                && (kind != "text" || !text_needs_bracket || text.contains('['))
        };
        match records.node(at, &mut block, &mut inline) {
            Node::Skip => {}
            Node::Block(record) => {
                let path = || records.path_of(record.range);
                for rule in buckets.borrow()[found_block].iter() {
                    if later_unused_footnote(records, &first_footnotes, rule.0, record.range) {
                        continue;
                    }
                    run_rule(
                        *rule,
                        records,
                        Subject::Block(&record),
                        record.line_index,
                        out,
                        &path,
                    );
                }
            }
            Node::Inline(record) => {
                let path = || records.path_of(record.range);
                for rule in buckets.borrow()[found_inline].iter() {
                    run_rule(
                        *rule,
                        records,
                        Subject::Inline(&record),
                        record.line_index,
                        out,
                        &path,
                    );
                }
            }
        }
    }
}
