impl Facts<'_> {
    /// The name the facts give an operand: the record's kind or its parent's type.
    fn name(&self, expr: &Expr, over_line: bool) -> Option<&str> {
        match own(expr) {
            Some(F::Leaf) if over_line => Some(self.kind),
            Some(F::Type) if !over_line => Some(self.kind),
            _ if parent_type(expr) => self.parent,
            _ => None,
        }
    }

    fn first(&self, expr: &Expr) -> Option<(bool, Option<u8>)> {
        match own(expr)? {
            F::Text => self.text_first.map(|first| (false, first)),
            F::Body => self.body_first.map(|first| (true, first)),
            _ => None,
        }
    }

    /// The truth of a primitive test when the facts fix it.
    fn known(&self, expr: &Expr, over_line: bool) -> Option<bool> {
        match expr {
            Expr::Cmp(op, args) => self.compared(*op, args, over_line),
            Expr::In(subject, members) => {
                let name = self.name(subject, over_line)?;
                Some(
                    members
                        .iter()
                        .any(|member| matches!(member, Val::Str(m) if m == name)),
                )
            }
            Expr::Starts(args) => {
                let prefix = literal_text(&args.1)?.as_bytes().first().copied()?;
                let (_, first) = self.first(&args.0)?;
                (first != Some(prefix)).then_some(false)
            }
            Expr::Contains(args) => self.held(&args.0, literal_text(&args.1)?),
            Expr::Matches {
                subject,
                pattern: Some(pattern),
                ..
            } => self.may_start(subject, pattern),
            Expr::Field(_) => self.flag(expr),
            Expr::ShapeIs(name) => self.shape_known(name),
            _ => None,
        }
    }

    fn compared(&self, op: Cmp, args: &(Expr, Expr), over_line: bool) -> Option<bool> {
        let eq = match op {
            Cmp::Eq => true,
            Cmp::Ne => false,
            _ if !over_line && own(&args.0) == Some(F::Index) => {
                return self.index_known(op, &args.1);
            }
            _ => return None,
        };
        if over_line && prev_same_leaf(args) {
            return self
                .flags
                .iter()
                .find(|(flag, _)| *flag == F::PrevSameLeaf)
                .map(|(_, same)| *same == eq);
        }
        if !over_line && own(&args.0) == Some(F::Index) {
            return self.index_known(op, &args.1);
        }
        self.equal(&args.0, literal_text(&args.1)?, over_line)
            .map(|same| same == eq)
    }

    /// A comparison of a block's `index` with a number: index 0 decides every comparison, a later
    /// child only `ge 1` and `gt 0`.
    fn index_known(&self, op: Cmp, limit: &Expr) -> Option<bool> {
        let Expr::Lit(Val::Num(limit)) = *limit else {
            return None;
        };
        if !self.first_child? {
            return match op {
                Cmp::Ge => (limit <= 1).then_some(true),
                Cmp::Gt => (limit <= 0).then_some(true),
                _ => None,
            };
        }
        Some(match op {
            Cmp::Eq => limit == 0,
            Cmp::Ne => limit != 0,
            Cmp::Lt => 0 < limit,
            Cmp::Le => 0 <= limit,
            Cmp::Gt => 0 > limit,
            Cmp::Ge => 0 >= limit,
        })
    }

    /// The shapes a line can only have with a known first byte of its body.
    fn shape_known(&self, name: &str) -> Option<bool> {
        let first = self.body_first?;
        let needed = match name {
            "attribute_line" => b'{',
            "div_bare_run" => b':',
            _ => return None,
        };
        (first != Some(needed)).then_some(false)
    }

    /// Whether an operand equals a literal, when the facts fix it.
    fn equal(&self, subject: &Expr, value: &str, over_line: bool) -> Option<bool> {
        if let Some(name) = self.name(subject, over_line) {
            return Some(name == value);
        }
        let (_, first) = self.first(subject)?;
        (first != value.as_bytes().first().copied()).then_some(false)
    }

    /// False when the first byte of the operand cannot start an anchored pattern.
    fn may_start(&self, subject: &Expr, pattern: &Pattern) -> Option<bool> {
        let (_, first) = self.first(subject)?;
        let set = pattern.first.as_ref()?;
        (!first.is_some_and(|byte| set[usize::from(byte)])).then_some(false)
    }

    fn flag(&self, expr: &Expr) -> Option<bool> {
        let name = own(expr)?;
        self.flags
            .iter()
            .find(|(flag, _)| *flag == name)
            .map(|(_, value)| *value)
    }

    fn held(&self, subject: &Expr, needle: &str) -> Option<bool> {
        let body = match own(subject)? {
            F::Text => false,
            F::Body => true,
            _ => return None,
        };
        self.holds
            .iter()
            .find(|(on_body, text, _)| *on_body == body && *text == needle)
            .map(|(_, _, held)| *held)
    }

    /// Whether the facts make a test false before it reaches anything that leaves state behind (a
    /// match that sets groups, a `let`); such a report entry can be skipped without changing what a
    /// later entry reads.
    pub fn skips(&self, expr: &Expr, over_line: bool) -> bool {
        match expr {
            Expr::All(items) => {
                for item in items {
                    if self.skips(item, over_line) {
                        return true;
                    }
                    if !self.sure(item, over_line) {
                        return false;
                    }
                }
                false
            }
            Expr::Any(items) => items.iter().all(|item| self.skips(item, over_line)),
            Expr::Not(item) => self.sure(item, over_line),
            _ => self.known(expr, over_line) == Some(false),
        }
    }

    /// Whether the facts make a test true without it leaving state behind.
    fn sure(&self, expr: &Expr, over_line: bool) -> bool {
        match expr {
            Expr::All(items) => items.iter().all(|item| self.sure(item, over_line)),
            Expr::Any(items) => {
                for item in items {
                    if self.sure(item, over_line) {
                        return true;
                    }
                    if !self.skips(item, over_line) {
                        return false;
                    }
                }
                false
            }
            Expr::Not(item) => self.skips(item, over_line),
            _ => self.known(expr, over_line) == Some(true),
        }
    }

    /// The truth of a test under the facts, when they decide it.
    pub fn decide(&self, expr: &Expr, over_line: bool) -> Option<bool> {
        match expr {
            Expr::All(items) => {
                let mut all = Some(true);
                for item in items {
                    match self.decide(item, over_line) {
                        Some(false) => return Some(false),
                        None => all = None,
                        Some(true) => {}
                    }
                }
                all
            }
            Expr::Any(items) => {
                let mut any = Some(false);
                for item in items {
                    match self.decide(item, over_line) {
                        Some(true) => return Some(true),
                        None => any = None,
                        Some(false) => {}
                    }
                }
                any
            }
            Expr::Not(item) => self.decide(item, over_line).map(|value| !value),
            _ => self.known(expr, over_line),
        }
    }
}

/// The literals tests read with `contains` on the record's own `text` (false) or `body` (true).
pub(super) fn held_literals(expr: &Expr, out: &mut Vec<(bool, &'static str)>) {
    match expr {
        Expr::All(items) | Expr::Any(items) => {
            for item in items {
                held_literals(item, out);
            }
        }
        Expr::Not(item) => held_literals(item, out),
        Expr::Contains(args) => {
            if let (Some(name @ (F::Text | F::Body)), Expr::Lit(Val::Str(Cow::Borrowed(text)))) =
                (own(&args.0), &args.1)
            {
                let entry = (name == F::Body, *text);
                if !out.contains(&entry) {
                    out.push(entry);
                }
            }
        }
        _ => {}
    }
}

/// `haystack.contains(needle)` for the short literals of the model: the first byte of an ASCII-led
/// needle is found with the `memchr` path of a `char` search, then the rest is compared.
pub(super) fn holds(haystack: &str, needle: &str) -> bool {
    let Some(&lead) = needle.as_bytes().first().filter(|byte| byte.is_ascii()) else {
        return haystack.contains(needle);
    };
    let mut rest = haystack;
    while let Some(at) = rest.find(char::from(lead)) {
        if rest[at..].starts_with(needle) {
            return true;
        }
        rest = &rest[at + 1..];
    }
    false
}

/// The conjuncts of a top-level `all` that are a filtered pattern over a field, by index: tests a
/// record can fail before anything is evaluated (a field reads no `let` and no match).
pub(super) fn quick_tests(when: &Expr) -> Vec<usize> {
    let Expr::All(items) = when else {
        return Vec::new();
    };
    items
        .iter()
        .enumerate()
        .filter_map(|(at, item)| match item {
            Expr::Matches {
                subject,
                pattern: Some(pattern),
                ..
            } if pattern.filters() && matches!(**subject, Expr::Field(_)) => Some(at),
            _ => None,
        })
        .collect()
}

/// Whether a quick prefilter can be moved before later tests without changing match groups.
fn stateless(expr: &Expr) -> bool {
    match expr {
        Expr::Unknown => false,
        Expr::Matches { subject, pattern } => {
            pattern
                .as_ref()
                .is_none_or(|pattern| pattern.groups.is_empty())
                && stateless(subject)
        }
        Expr::All(items) | Expr::Any(items) => items.iter().all(stateless),
        Expr::Not(item) | Expr::In(item, _) => stateless(item),
        Expr::Cmp(_, args) | Expr::Contains(args) | Expr::Starts(args) => {
            stateless(&args.0) && stateless(&args.1)
        }
        Expr::Lit(_) | Expr::Field(_) | Expr::ShapeIs(_) => true,
    }
}

/// For a report entry's test: the quick tests that run before anything stateful, so an entry they
/// fail can be skipped without changing what a later entry reads. `usize::MAX` stands for a test
/// that is itself one filtered `matches`.
pub(super) fn entry_quick_tests(when: &Expr) -> Vec<usize> {
    if quick_test(when) {
        return vec![usize::MAX];
    }
    let Expr::All(items) = when else {
        return Vec::new();
    };
    let mut tests = Vec::new();
    for (at, item) in items.iter().enumerate() {
        if quick_test(item) {
            tests.push(at);
        }
        if !stateless(item) {
            break;
        }
    }
    tests
}

fn quick_test(expr: &Expr) -> bool {
    matches!(expr, Expr::Matches { subject, pattern: Some(pattern), .. }
        if pattern.filters() && matches!(**subject, Expr::Field(_)))
}

/// Whether one of the quick tests of a rule's `when` fails for this record; a rule whose own test
/// fails reports nothing, so these may run first and in any order.
pub(super) fn quick_rejects(
    when: &Expr,
    tests: &[usize],
    records: &Records<'_>,
    subject: &Subject<'_, '_>,
) -> bool {
    tests.iter().any(|&at| {
        let item = match when {
            _ if at == usize::MAX => Some(when),
            Expr::All(items) => items.get(at),
            _ => None,
        };
        let Some(Expr::Matches {
            subject: field,
            pattern: Some(pattern),
            ..
        }) = item
        else {
            return false;
        };
        let Expr::Field(path) = &**field else {
            return false;
        };
        match resolve_path(records, subject, path) {
            Val::Str(text) => !pattern.may_match(&text),
            Val::Id(id) => !pattern.may_match(records.id_text(id)),
            // `matches` of anything but a text is false.
            _ => true,
        }
    })
}

/// A field path of the subject record outside a `some` (where `Item` has no value).
fn resolve_path<'a>(records: &Records<'a>, subject: &Subject<'_, 'a>, path: &[Seg]) -> Val<'a> {
    let mut found = match path.first() {
        Some(Seg::Field(name)) => records.subject_field(subject, *name),
        _ => return Val::Null,
    };
    for seg in path.iter().skip(1) {
        if found.is_null() {
            break;
        }
        found = records.step(&found, seg);
    }
    found
}

/// A value of the model: a literal, a text, or a reference to a record or list of the records.
#[derive(Clone, Debug)]
pub(super) enum Val<'a> {
    Null,
    Bool(bool),
    Num(i64),
    Str(Cow<'a, str>),
    /// The id of a leaf block, by range index; `None` is the empty id of a line without a leaf.
    Id(Option<u32>),
    Line(u32),
    /// The holder of a path, by holder index; `None` is the document.
    Owner(Option<u32>),
    Colon(u32),
    Ancestors(Option<u32>),
    Colons(u32),
    /// A node of the tree or a value inside it that is no scalar, by its handle (C2-W-140).
    Node(u32),
    /// The block or inline record of a range, as `item` of a lookup.
    Rec(u32),
    /// The owner of an attribute record, by index into the attribute table (C2-W-148).
    AttrOwner(u32),
    /// The types and the identities of the blocks that hold a block (C2-W-141).
    BlockAncestors(u32),
    AncestorIds(u32),
    /// The identities of the blocks of a line's `ancestors`, by its leaf (C2-W-150).
    LineAncestorIds(Option<u32>),
    /// An id record, by index into the id records (C2-W-150).
    IdRec(u32),
    /// The source layout entry of a block, by index into the layout entries (C2-L-009).
    Layout(u32),
    /// A list a lookup or the run gives.
    List(std::sync::Arc<[Val<'a>]>),
}

impl Val<'_> {
    pub fn num(value: usize) -> Self {
        Val::Num(value as i64)
    }

    fn is_null(&self) -> bool {
        matches!(self, Val::Null)
    }
}

pub(super) struct Eval<'r, 'a> {
    pub records: &'r Records<'a>,
    pub subject: Subject<'r, 'a>,
    pub line: &'a str,
    pub line_start: usize,
    pub generated_lets: Option<&'static [GeneratedExpr]>,
    pub vars: Vec<Option<Val<'a>>>,
    pub item: Option<Val<'a>>,
    pub spans: Vec<(&'static str, usize, usize)>,
    pub base: usize,
}

pub(super) type GeneratedExpr = for<'r, 'a> fn(&mut Eval<'r, 'a>) -> Val<'a>;

pub(super) struct EntryProgram {
    pub when: Option<GeneratedExpr>,
    pub start: Option<GeneratedExpr>,
    pub end: Option<GeneratedExpr>,
    pub message: u64,
    pub values: &'static [(&'static str, GeneratedExpr)],
}

pub(super) struct EachProgram {
    pub subject: GeneratedExpr,
    pub kind: &'static str,
    pub pattern: &'static str,
    pub mode: super::pairs::Mode,
    pub base: GeneratedExpr,
}

pub(super) struct Program {
    pub lets: &'static [GeneratedExpr],
    pub when: Option<GeneratedExpr>,
    pub range_start: Option<GeneratedExpr>,
    pub range_end: Option<GeneratedExpr>,
    pub each: Option<EachProgram>,
    pub entries: &'static [EntryProgram],
    pub prefilter: fn() -> PrefilterBody,
}

pub(super) struct PrefilterEntry {
    pub when: Option<Expr>,
    pub quick: Vec<usize>,
}

pub(super) struct PrefilterBody {
    pub when: Option<Expr>,
    pub quick: Vec<usize>,
    pub entries: Vec<PrefilterEntry>,
    pub each_pattern: Option<Pattern>,
}

pub(super) struct GeneratedLookup {
    pub site: usize,
    pub indexed: bool,
    pub over: &'static str,
    pub types: &'static [&'static str],
    pub key: Option<GeneratedExpr>,
    pub value: Option<GeneratedExpr>,
    pub from: Option<GeneratedExpr>,
    pub field: &'static [Seg],
    pub guard: Option<GeneratedGuard>,
    pub side: i8,
    pub all: bool,
}

pub(super) struct GeneratedGuard {
    pub site: usize,
    pub test: GeneratedExpr,
    pub key: GeneratedExpr,
    pub miss: GeneratedExpr,
    pub context: &'static [GeneratedExpr],
}

#[allow(dead_code, unused_variables)]
mod generated {
    use super::{
        Cmp, EachProgram, EntryProgram, Eval, Expr, GeneratedGuard, GeneratedLookup, PrefilterBody,
        PrefilterEntry, Program, Val, truth,
    };
    include!(concat!(env!("OUT_DIR"), "/lint_rules_gen.rs"));
}

pub(super) use generated::PROGRAMS;

