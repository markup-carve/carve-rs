//! What one run of the writer holds: the lines written so far, the escapes and
//! spellings the reparse asked for (C2-W-089), the sidecar facts and the losses.

use super::inline::{AltForm, OtherAlt};
use super::node::{N, id, ty};
use crate::hash::{AddrMap, AddrSet};
use crate::view::{Arr, V};
use crate::write::grammar;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

/// C2-L-020: where one continuation row broke the content of a cell.
#[derive(Debug, Clone, PartialEq)]
pub struct Wrap {
    pub line: i64,
    pub path: String,
    pub offset: usize,
    pub row: Option<i64>,
    pub col: Option<i64>,
}

/// C2-B-184: the wraps of a cell in the order the reader joins their fragments: by row, then by
/// covered column, then by line; the sidecar lists them by line (C2-L-048).
pub fn content_order(wraps: &[Wrap]) -> std::borrow::Cow<'_, [Wrap]> {
    if wraps.iter().all(|w| w.row.is_none() && w.col.is_none()) {
        return std::borrow::Cow::Borrowed(wraps);
    }
    let mut sorted = wraps.to_vec();
    sorted.sort_by_key(|w| grammar::fragment_key(w.row.unwrap_or(0), w.col.unwrap_or(0), w.line));
    std::borrow::Cow::Owned(sorted)
}

/// The facts of the sidecar that the writer reads (C2-L-046), by node.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facts {
    pub bare: Option<bool>,
    pub fenced: Option<bool>,
    pub hard_break_opener: Option<bool>,
    pub continuation_lines: Option<i64>,
    pub wraps: Option<Vec<Wrap>>,
    pub raw_ref: Option<String>,
    pub option_spelling: Option<BTreeMap<String, String>>,
    pub source_format: Option<String>,
    pub header_rows: Option<i64>,
}

/// One node that did not read back, and how far the writer is in the ways to make it form.
#[derive(Debug, Clone, Default)]
pub struct Attempt<'t> {
    pub step: usize,
    pub escapes: Vec<(N<'t>, usize)>,
}

/// One entry of the record of the writer, before its path is known.
#[derive(Debug, Clone)]
pub struct Loss {
    pub code: &'static str,
    pub message: String,
    pub node: Option<usize>,
    pub step: Option<String>,
    /// For the value of a text: the offset of its first character that does not read back.
    pub at: Option<usize>,
    /// Whether the node is an extension whose fallback is written in place of its source.
    pub holds_fallback: bool,
}

impl Loss {
    /// The loss of the whole `node`.
    pub fn of_node(node: V<'_>) -> Self {
        Self {
            code: "structure-unspellable",
            message: format!("Carve source cannot spell a {} node here", ty(node)),
            node: Some(id(node)),
            step: None,
            at: None,
            holds_fallback: false,
        }
    }

    /// The field the loss stands at, or `None` where it stands at the node.
    pub fn place(&self) -> Option<&str> {
        self.step.as_deref()?.strip_prefix('/')
    }
}

/// A [`ProbeResult`] with its escapes by place in the shape of the probed inlines.
pub type ShapeResult = (Option<bool>, Vec<(usize, usize)>, Asked);

/// Whether a computation read `closer_kinds` and `whole_trials`; a cached answer carries it to its later uses.
pub type Asked = (bool, bool);

#[derive(Debug, Clone)]
pub struct ProbeResult<'t> {
    pub found: Option<bool>,
    pub taken: Vec<(N<'t>, usize)>,
    pub asked: Asked,
}

/// Whether the current group has a grammar-level read-back certificate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GroupCertificate {
    None,
    PlainRows,
}

/// The state a probe of the repair swaps in and out (write-check).
#[derive(Clone, Debug, Default)]
pub struct Spelling<'t> {
    pub escapes: AddrMap<usize, Vec<usize>>,
    pub attempts: AddrMap<usize, Attempt<'t>>,
    pub losses: Vec<Loss>,
    pub lost: super::lost::LostNodes,
    pub lost_keys: AddrMap<usize, Vec<String>>,
}

/// How the groups of a write settled.
#[derive(Clone, Copy, Debug, Default)]
pub struct Settlement {
    /// A source-backed paragraph whose authored spelling passed the early readback.
    pub authored_counter: bool,
    /// A repair or a refused lint round spelled a group as a whole.
    pub repaired: bool,
    /// C2-W-016: the last text of the current group and the offset of the lone CR that ends it, where a candidate
    /// read back but for that CR.
    pub(super) terminal_cr: Option<(usize, usize)>,
    /// A cell holds a soft break that no spelling gives back, so every write of the tree reports a loss.
    pub(super) unreadable_break: bool,
    /// The count of the losses above the current group.
    pub(super) losses_above: usize,
}

/// What the nodes read so far hold below them.
#[derive(Clone, Default)]
pub struct ContentMemo {
    pub kinds: AddrMap<usize, u8>,
    /// C2-W-081: whether each hard-break div holds a soft break.
    pub soft_break_divs: std::cell::RefCell<AddrMap<usize, bool>>,
    /// The ids below the document, once a group asked for them.
    pub document: Option<AddrSet<usize>>,
}

/// The spelling of a typed-opener paragraph below a list, footnote or description list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Below {
    /// C2-W-154: on the line directly below the container, at column 0.
    Direct,
    /// C2-W-155: below a blank line, with the container above written one space in.
    Indent,
    /// C2-W-117: no spelling keeps the tree.
    Unspellable,
}

/// A group's first and last node and length, and its node ids.
pub type GroupIds = ((usize, usize, usize), std::rc::Rc<Vec<usize>>);

/// The leaf blocks written with their authored content, by node.
#[derive(Clone, Default)]
pub struct AuthoredLeaves {
    pub contents: AddrMap<usize, String>,
    /// The place in `lines` where each paragraph of them starts.
    pub starts: AddrMap<usize, usize>,
}

/// The last steps of a group, which run only where its authored spelling failed.
#[derive(Clone, Default)]
pub(super) struct WaitingSteps<'t> {
    pub plain: Option<super::stage_b::PlainFallback<'t>>,
    pub late: Option<super::stage_b::LateNote<'t>>,
    /// The plain fallback that failed, with the escapes of the texts that do not read back alone.
    pub nearest: Option<super::repair::SavedGroup<'t>>,
}

/// C2-W-125: how the group in repair treats a node beside a text `^[`.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum NoteRepair {
    /// No repair beside a text `^[` was needed so far.
    #[default]
    Unused,
    /// The rows or case eight changed the spelling.
    Rows,
    /// The last pass of a group that lost a node with `Rows`: the candidate steps repair it.
    Candidates,
}

/// The repair of the group beside a text `^[`.
#[derive(Clone, Default)]
pub(super) struct BesideNote {
    pub repair: NoteRepair,
    /// Notes the candidate pass repairs by their C2-W-125 rows in every round of the group.
    pub table_notes: AddrSet<usize>,
}

/// C2-W-088, C2-I-089: the pairs behind a text `^[` whose leading caret may stay bare.
#[derive(Clone, Default)]
pub struct NoteCarets<'t> {
    /// C2-W-125 case eight: the links whose caret stays bare, as the early closers of a text note before them took
    /// the backslash.
    pub case_eight: AddrSet<usize>,
    /// The pairs of a lone caret right behind a text `^[` that read back only with their backslash.
    pub escaped_lone: AddrSet<usize>,
    /// The links of `case_eight` that only a pending note keeps bare, until an escape ends it.
    pub pending: AddrSet<usize>,
    /// The hard breaks written as a bare line feed (C2-W-080).
    pub bare_breaks: AddrSet<usize>,
    /// The pairs written with a bare caret.
    pub bare: AddrSet<usize>,
    /// The group Stage B writes for the first time, until its first leading caret.
    pub group: Option<Arr<'t>>,
    /// The pairs of that group behind a text `^[`, each with the text its caret starts.
    pub pairs: Vec<(N<'t>, N<'t>)>,
    /// The images whose alt text took another form than the one C2-W-097 names, as that form misreads on its own.
    pub other_alts: Vec<OtherAlt>,
    /// The images whose alt text takes an earlier form, as that one reads back behind an open `^[`.
    pub placed_alts: AddrMap<usize, AltForm>,
}

/// The marks that the comparison reported, by node and place.
#[derive(Clone, Default)]
pub struct ReportedMarks {
    /// Potential openers placed by a reported kind in the current group.
    pub openers: AddrSet<(usize, usize)>,
    /// C2-W-088, C2-W-091: star escapes of a reported `*` kind outside a reference block, which the prune keeps.
    pub stars: AddrSet<(usize, usize)>,
}

/// Which nodes write no attribute line where they stand, or write it elsewhere.
#[derive(Clone, Copy, Default)]
pub struct AttributeLines {
    pub prewritten: Option<usize>,
    /// The term that opens the description list written last: its attribute line stands above the list (C2-W-117).
    pub opening_term: Option<usize>,
}

#[derive(Clone)]
#[allow(clippy::struct_excessive_bools)] // Independent switches of one write.
pub struct Writer<'t> {
    pub pool: &'t super::Pool,
    pub div_matchers: Vec<String>,
    pub tab_members: AddrSet<usize>,
    pub named_divs: Option<std::sync::Arc<std::collections::HashSet<usize>>>,
    pub extensions: Vec<String>,
    /// Whether the supplied tree declares the recognized host identity namespace.
    pub identity_v1: bool,
    pub lines: Vec<String>,
    pub lead: Option<String>,
    /// Pending lead width before the innermost quote mark, beyond the continuation prefix (C2-B-003).
    pub lead_skip: usize,
    pub bare_dot_head: Option<String>,
    pub(super) boundaries: Option<Box<super::boundaries::Boundaries>>,
    pub sp: Spelling<'t>,
    /// C2-I-036: the no-host atoms whose attributes the writer leaves out and reports.
    pub atom_attr_nodes: AddrSet<usize>,
    pub forms: AddrMap<usize, u32>,
    /// The emphasis and strong whose braced form a repair round asked for (C2-W-125).
    pub round_forms: AddrSet<usize>,
    /// C2-W-069: the nodes braced only because their bare mark glued to the same mark before them in the last write.
    pub glued: AddrSet<usize>,
    /// C2-W-069: the pairs braced for their content or place, which have no bare form to ask for.
    pub braced_anyway: AddrSet<usize>,
    pub(super) pair_forms: super::pair_spans::PairForms<'t>,
    /// The nodes given a form since the log was last cleared.
    pub new_forms: Vec<usize>,
    pub starts: Vec<(N<'t>, usize)>,
    pub start_index: AddrMap<usize, usize>,
    pub facts: Option<AddrMap<usize, Facts>>,
    pub wrap_points: Option<AddrMap<usize, Vec<usize>>>,
    pub wrap_starts: Option<AddrSet<usize>>,
    pub align_tables: bool,
    pub blank_first: bool,
    pub colon_runs: AddrMap<usize, usize>,
    pub below: ContentMemo,
    pub abbreviations: super::scope::Terms,
    pub link_keys: super::scope::LinkKeys,
    /// The core readbacks of the extension sources, shared with the probe writers.
    pub core_sources: super::extension::CoreSources,
    pub sources: super::inline::Sources,
    pub origin: super::Origin,
    /// One keyed link per recent key, href, and reference form for the href readback check.
    pub reference_href_sample: HashMap<&'t str, (&'t str, Option<&'t str>)>,
    /// Supplied href links whose target must be checked against the written source.
    pub keyed_link_hrefs: Vec<V<'t>>,
    pub attribute_lines: AttributeLines,
    /// The first document child when it is frontmatter without attributes: the
    /// one block that may use the bare opener (C2-W-052).
    pub leading_frontmatter: Option<usize>,
    /// The document's own children, whose first line a typed opener would take (C2-W-154).
    pub top_blocks: crate::hash::AddrSet<usize>,
    /// Typed-opener paragraphs below a list, footnote or description list, and how each is spelled (C2-W-154, C2-W-155).
    pub below_list: crate::hash::AddrMap<usize, Below>,
    /// C2-W-155: top-level blocks written one space in; the value is true where the attribute line stays at column 0.
    pub indented: crate::hash::AddrMap<usize, bool>,
    /// C2-B-137: the comment lines reported because the open container above reads them in.
    pub read_comments: crate::hash::AddrSet<usize>,
    /// The caption blocks written as text, by node.
    pub caption_parts: crate::hash::AddrMap<usize, super::captions::Part<'t>>,
    /// C2-W-123: the colon containers written without their closer, which a comment line ends with their last fence.
    pub open_colons: crate::hash::AddrSet<usize>,
    /// C2-W-088: whether a round escapes every opener of a reported kind, or the reported openers only.
    pub kind_escapes: bool,
    /// A bracket kind reported in this group's kind pass; its potential openers survive pruning.
    pub bracket_kind_reported: bool,
    pub reported: ReportedMarks,
    /// Trials kept before later repairs that may become idle once the group settles.
    pub kept_trials: Vec<(N<'t>, usize)>,
    /// No text of a JSON tree holds a C2-W-146 mark byte, so no group asks for a pair escape.
    pub no_mark_text: bool,
    /// C2-W-088, C2-W-005: true while a group whose closer repairs gave no kind lost a node is written again with them.
    pub closer_kinds: bool,
    /// C2-W-125: true while a group that every other form lost is written again keeping a trial that gives the tree.
    pub whole_trials: bool,
    /// Set where a round's decision read `whole_trials`.
    pub whole_trials_asked: bool,
    /// Set where a round's decision read `closer_kinds`.
    pub closer_kinds_asked: std::cell::Cell<bool>,
    /// C2-W-125: true while the first rounds of a group of one paragraph run, where the write places the backslash
    /// of case nine that the rounds would.
    pub seed_cases: bool,
    /// Set when a node of the group did not read back during the kind rounds.
    pub kind_failed: bool,
    /// The kind round stopped with only temporary key differences (C2-W-075).
    pub kind_keys_only: bool,
    /// Read-back parses charged to the document budget.
    pub parses: usize,
    pub group_certificate: GroupCertificate,
    pub probes: HashMap<String, ProbeResult<'t>>,
    /// The results of `probes` by the shape of the probed inlines, their escapes by place in that shape.
    pub probe_shapes: HashMap<String, ShapeResult>,
    /// C2-I-118: the inline constructs around the content of each inline node of the group in repair, the node
    /// itself included, so a probe of that content reads it as nesting no deeper than in place.
    pub open_above: AddrMap<usize, usize>,
    /// The group `open_above` was counted for, by its first node and length.
    pub open_above_of: Option<(usize, usize)>,
    /// C2-W-125: unmatched bracket counts and escape positions of link labels.
    pub link_brackets: AddrMap<usize, (usize, usize)>,
    pub link_escapes: AddrMap<usize, Vec<(N<'t>, usize)>>,
    /// The first write of a group tests its link labels bare.
    pub link_bracket_fallback: bool,
    /// The attempts a comparison replaced, oldest first, while the link fallback may compare its round again.
    pub attempts_journal: Option<Vec<(usize, Option<Attempt<'t>>)>>,
    pub saw_link: bool,
    /// Whether the document holds a link whose text starts with a caret (C2-W-125 case eight), found once.
    pub caret_links: Option<bool>,
    /// No table cell of the written JSON tree holds a span mark.
    pub unmarked: bool,
    pub notes: NoteCarets<'t>,
    pub node_ids: AddrMap<usize, usize>,
    pub stand_ins: AddrMap<usize, HashMap<String, N<'t>>>,
    /// C2-A-175: which lost wrapper supplied each piece of text, including ruby parentheses.
    pub lost_content: AddrMap<usize, crate::ast::NodeKind>,
    pub(super) read_forms: super::read_form::ReadForms<'t>,
    pub line_opens: HashMap<String, bool>,
    pub work_chars: usize,
    pub work_limit: usize,
    /// A limit on the repair work that no later raise of `work_limit` lifts.
    pub work_cap: usize,
    /// The characters of the groups written so far, line ends included.
    pub written_chars: usize,
    /// The verbatim references written (C2-W-075): their backslashes are the author's.
    pub raw_refs: Vec<String>,
    /// C2-W-011: the images written whose alt text is unknown, reported as `image-alt-unknown` after the rounds.
    pub unknown_alts: AddrSet<usize>,
    /// C2-W-011: the images written without a destination, reported as `image-src-unknown` after the rounds.
    pub unknown_srcs: AddrSet<usize>,
    /// C2-W-088, C2-W-075: the rounds write every reference from the tree; the verbatim texts are taken after them.
    pub tree_refs: bool,
    /// C2-W-088: the rounds report the constructs behind a comparison's stop.
    pub report_behind: bool,
    /// The references a verbatim trial writes from the tree.
    pub tree_ref_ids: AddrSet<usize>,
    /// The last write of a group that keeps a loss: the bare pairs that cannot pair take their braced form.
    pub strict_pairs: bool,
    /// Emptied child lists, reused by the inline writes so a nested mark allocates none.
    pub kid_lists: Vec<Vec<N<'t>>>,
    /// While a written map is built, the spelling of each inline node by id and flags, so a level reuses the write
    /// of the level above instead of writing its subtree again (carve-rs#5718).
    pub inline_spellings: Option<AddrMap<(usize, u32), String>>,
    /// The nodes whose spellings the map visits; only those are recorded.
    pub spelling_ids: AddrSet<usize>,
    /// The node ids of the last group saved or restored.
    pub group_ids: std::cell::RefCell<GroupIds>,
    /// C2-W-088: the source the tree was read from, for the authored-block fallback; `None` without one.
    pub authored: Option<String>,
    /// C2-W-088: the leaf blocks written with their authored content while that fallback tries them.
    pub authored_leaves: AuthoredLeaves,
    pub settlement: Settlement,
    /// C2-W-088: the last steps of the last group, waiting for its authored-block fallback (carve#7879).
    pub(super) waiting: WaitingSteps<'t>,
    pub(super) beside_note: BesideNote,
    /// Whether a candidate content of a collapsed reference reads back as that reference, by node and candidate:
    /// every write of a group asks again, and the answer depends on neither.
    pub collapsed_reads: AddrMap<usize, Vec<(String, bool)>>,
    /// Parsed collapsed-reference candidates shared by nodes; each node still tests its own children.
    pub collapsed_candidates: super::inline::CollapsedCandidates,
    /// The spelling each content of a collapsed reference took (carve-rs#6214).
    pub collapsed_forms: super::inline::CollapsedForms,
    /// C2-W-091: the results of earlier groups that an equal later group takes.
    pub group_memo: super::memo::GroupMemo<'t>,
}

impl<'t> Writer<'t> {
    /// C2-W-039 blocks promotion of an anonymous div. A name already
    /// present on a nested opener must survive the claim-source write.
    pub fn allows_div_name(&self, node: crate::view::V<'_>, name: &str) -> bool {
        let member = name == "tab" && self.tab_members.contains(&id(node));
        if !member && !self.div_matchers.iter().any(|enabled| enabled == name) {
            return true;
        }
        let Some((start, _)) = node.offsets() else {
            return false;
        };
        if let Some(named) = &self.named_divs {
            return named.contains(&start);
        }
        self.authored
            .as_deref()
            .and_then(|src| crate::api::standard::opener_name(src, start))
            .as_deref()
            == Some(name)
    }

    /// What the document defines for a content read on its own.
    pub fn scope(&self) -> super::SourceScope {
        super::SourceScope {
            abbreviations: std::sync::Arc::clone(&self.abbreviations),
            link_keys: std::sync::Arc::clone(&self.link_keys),
            div_matchers: std::sync::Arc::new(self.div_matchers.clone()),
            named_divs: None,
            occurrence: std::sync::Arc::default(),
        }
    }

    /// The reads of `closer_kinds` and `whole_trials` noted so far, which start again from none.
    pub fn take_asked(&mut self) -> Asked {
        (
            self.closer_kinds_asked.replace(false),
            std::mem::take(&mut self.whole_trials_asked),
        )
    }

    pub fn note_asked(&mut self, (closer, whole): Asked) {
        if closer {
            self.closer_kinds_asked.set(true);
        }
        self.whole_trials_asked |= whole;
    }

    /// Note a repair beside a text `^[`. True where the candidate steps make it instead of the rows.
    pub(super) fn candidates_repair_note(&mut self) -> bool {
        if self.beside_note.repair == NoteRepair::Unused {
            self.beside_note.repair = NoteRepair::Rows;
        }
        self.beside_note.repair == NoteRepair::Candidates
    }

    pub fn new(pool: &'t super::Pool, align_tables: bool) -> Self {
        Self {
            pool,
            div_matchers: Vec::new(),
            tab_members: AddrSet::default(),
            named_divs: None,
            extensions: Vec::new(),
            identity_v1: false,
            lines: Vec::new(),
            lead: None,
            lead_skip: 0,
            bare_dot_head: None,
            boundaries: None,
            sp: Spelling::default(),
            atom_attr_nodes: AddrSet::default(),
            forms: AddrMap::default(),
            round_forms: AddrSet::default(),
            glued: AddrSet::default(),
            braced_anyway: AddrSet::default(),
            pair_forms: super::pair_spans::PairForms::default(),
            new_forms: Vec::new(),
            starts: Vec::new(),
            start_index: AddrMap::default(),
            facts: None,
            wrap_points: None,
            wrap_starts: None,
            align_tables,
            blank_first: false,
            colon_runs: AddrMap::default(),
            below: ContentMemo::default(),
            abbreviations: std::sync::Arc::default(),
            link_keys: std::sync::Arc::default(),
            core_sources: super::extension::CoreSources::default(),
            sources: super::inline::Sources::default(),
            origin: super::Origin::Supplied,
            reference_href_sample: HashMap::new(),
            keyed_link_hrefs: Vec::new(),
            attribute_lines: AttributeLines::default(),
            leading_frontmatter: None,
            top_blocks: crate::hash::AddrSet::default(),
            below_list: crate::hash::AddrMap::default(),
            indented: crate::hash::AddrMap::default(),
            read_comments: crate::hash::AddrSet::default(),
            caption_parts: crate::hash::AddrMap::default(),
            open_colons: crate::hash::AddrSet::default(),
            kind_escapes: true,
            bracket_kind_reported: false,
            reported: ReportedMarks::default(),
            kept_trials: Vec::new(),
            no_mark_text: false,
            closer_kinds: false,
            whole_trials: false,
            whole_trials_asked: false,
            closer_kinds_asked: std::cell::Cell::new(false),
            seed_cases: false,
            kind_failed: false,
            kind_keys_only: false,
            parses: 0,
            group_certificate: GroupCertificate::None,
            probes: HashMap::new(),
            probe_shapes: HashMap::new(),
            open_above: AddrMap::default(),
            open_above_of: None,
            link_brackets: AddrMap::default(),
            link_escapes: AddrMap::default(),
            link_bracket_fallback: false,
            attempts_journal: None,
            saw_link: false,
            caret_links: None,
            unmarked: false,
            notes: NoteCarets::default(),
            node_ids: AddrMap::default(),
            stand_ins: AddrMap::default(),
            lost_content: AddrMap::default(),
            read_forms: super::read_form::ReadForms::default(),
            line_opens: HashMap::new(),
            work_chars: 0,
            work_limit: usize::MAX,
            work_cap: usize::MAX,
            written_chars: 0,
            raw_refs: Vec::new(),
            unknown_alts: AddrSet::default(),
            unknown_srcs: AddrSet::default(),
            tree_refs: false,
            tree_ref_ids: AddrSet::default(),
            report_behind: false,
            strict_pairs: false,
            kid_lists: Vec::new(),
            inline_spellings: None,
            spelling_ids: AddrSet::default(),
            group_ids: std::cell::RefCell::default(),
            authored: None,
            authored_leaves: AuthoredLeaves::default(),
            settlement: Settlement::default(),
            waiting: WaitingSteps::default(),
            beside_note: BesideNote::default(),
            collapsed_reads: AddrMap::default(),
            collapsed_candidates: super::inline::CollapsedCandidates::default(),
            collapsed_forms: super::inline::CollapsedForms::default(),
            group_memo: super::memo::GroupMemo::default(),
        }
    }

    pub fn fact<'v>(&self, n: impl Into<V<'v>>) -> Option<&Facts> {
        self.facts.as_ref()?.get(&id(n))
    }

    /// C2-W-075: the verbatim text the sidecar records for reference `n`, where the writer may take it now.
    pub fn recorded_raw<'v>(&self, n: impl Into<V<'v>>) -> Option<&str> {
        let n = n.into();
        if self.tree_refs || self.tree_ref_ids.contains(&id(n)) {
            return None;
        }
        self.fact(n)?.raw_ref.as_deref()
    }

    /// C2-W-069: gives `n` its braced form.
    pub fn brace<'v>(&mut self, n: impl Into<V<'v>>) {
        let n = id(n);
        if self.forms.insert(n, 1).is_none() {
            self.new_forms.push(n);
        }
    }

    /// A form a comparison asked for: the node keeps it whatever stands before it.
    pub fn add_form(&mut self, n: usize) {
        self.glued.remove(&n);
        *self.forms.entry(n).or_insert(0) += 1;
    }

    pub fn form<'v>(&self, n: impl Into<V<'v>>) -> u32 {
        self.forms.get(&id(n)).copied().unwrap_or(0)
    }

    pub fn escapes_of<'v>(&self, n: impl Into<V<'v>>) -> &[usize] {
        self.sp.escapes.get(&id(n)).map_or(&[], Vec::as_slice)
    }

    pub fn has_escapes<'v>(&self, n: impl Into<V<'v>>) -> bool {
        self.sp.escapes.contains_key(&id(n))
    }

    pub fn is_lost<'v>(&self, n: impl Into<V<'v>>) -> bool {
        self.sp.lost.contains(id(n))
    }

    pub fn clear_starts(&mut self) {
        self.starts.clear();
        self.start_index.clear();
    }

    /// Adds `at` to the escapes of `n`, keeping them sorted and unique.
    pub fn add_escape<'v>(&mut self, n: impl Into<V<'v>>, at: usize) {
        let list = self.sp.escapes.entry(id(n)).or_default();
        if let Err(place) = list.binary_search(&at) {
            list.insert(place, at);
        }
    }

    /// Adds the ascending `offsets` to the escapes of `n`, in one merge.
    pub fn add_escapes<'v>(&mut self, n: impl Into<V<'v>>, offsets: impl Iterator<Item = usize>) {
        let list = self.sp.escapes.entry(id(n)).or_default();
        list.extend(offsets);
        list.sort_unstable();
        list.dedup();
    }

    /// A text node that stands in for markup in a probe, kept per anchor and role.
    pub fn stand_in<'v>(&mut self, anchor: impl Into<V<'v>>, role: &str, value: &str) -> N<'t> {
        let name = format!("{role} {value}");
        self.stand_in_node(
            anchor.into(),
            name,
            || serde_json::json!({"type": "text", "value": value}),
        )
    }

    /// The no-break space that a lost hard break reads as, kept per break.
    pub fn no_break_space(&mut self, hard_break: V<'_>) -> N<'t> {
        self.stand_in_node(
            hard_break,
            "hard_break".into(),
            || serde_json::json!({"type": "non_breaking_space"}),
        )
    }

    fn stand_in_node(&mut self, anchor: V<'_>, name: String, make: impl Fn() -> Value) -> N<'t> {
        let pool = self.pool;
        let roles = self.stand_ins.entry(id(anchor)).or_default();
        *(roles.entry(name)).or_insert_with(|| V::Json(pool.json(make())))
    }

    pub fn node_id<'v>(&mut self, n: impl Into<V<'v>>) -> usize {
        let next = self.node_ids.len();
        *self.node_ids.entry(id(n)).or_insert(next)
    }
}

/// The columns a line can have in a place of `Writer::starts`.
pub const PLACE_COLUMNS: usize = 8192;

/// Notes where the paragraph `node` starts, for the test of its lines after a parse (C2-W-092).
pub fn note_place<'t>(w: &mut Writer<'t>, node: N<'t>, prefix: &str) {
    let head = w.lead.as_deref().unwrap_or(prefix);
    if !head.is_ascii() || head.len() >= PLACE_COLUMNS {
        return;
    }
    let place = w.lines.len() * PLACE_COLUMNS + head.len();
    if let Some(&i) = w.start_index.get(&id(node)) {
        if let Some(slot) = w.starts.get_mut(i) {
            slot.1 = place;
        }
    } else {
        w.start_index.insert(id(node), w.starts.len());
        w.starts.push((node, place));
    }
}

pub fn trim_end(text: &str) -> &str {
    text.trim_end_matches([' ', '\t'])
}

/// Writes one line behind the pending lead or `prefix`. C2-W-021: an empty
/// line has no spaces of its prefix either.
pub fn emit(w: &mut Writer<'_>, prefix: &str, text: &str) {
    let head = w.lead.take().unwrap_or_else(|| prefix.to_string());
    w.lead_skip = 0;
    w.bare_dot_head = None;
    if text.is_empty() {
        w.lines.push(trim_end(&head).to_string());
    } else {
        w.lines.push(head + text);
    }
}

/// Writes the lines of `text`: the first behind the lead or `prefix`, the others behind `prefix` and `indent`.
pub fn emit_lines(w: &mut Writer<'_>, prefix: &str, indent: &str, text: &str) {
    let mut inner = prefix.to_string();
    let mut rest = text;
    loop {
        match rest.find('\n') {
            None => {
                emit(w, &inner, rest);
                return;
            }
            Some(end) => {
                emit(w, &inner, rest.get(..end).unwrap_or(""));
                rest = rest.get(end + 1..).unwrap_or("");
                // C2-W-059, C2-B-138: a comment-only line stands at the column of the leaf that holds it.
                inner = if rest.starts_with(grammar::LINE_COMMENT) {
                    prefix.to_string()
                } else {
                    format!("{prefix}{indent}")
                };
            }
        }
    }
}

/// C2-W-136: the key at `index` of the `attrs` of `node` has no spelling beside the field that writes the same key.
pub fn lose_key<'v>(w: &mut Writer<'_>, node: impl Into<V<'v>>, index: usize, key: &str) {
    let node: V<'v> = node.into();
    let keys = w.sp.lost_keys.entry(id(node)).or_default();
    if keys.iter().any(|k| k == key) {
        return;
    }
    keys.push(key.to_string());
    w.sp.losses.push(Loss {
        code: "field-unspellable",
        message: format!("Carve source cannot spell key {key} in the attrs of a {} node beside the table fields that write it", ty(node)),
        node: Some(id(node)),
        step: Some(format!("/attrs/keyValues/{index}")),
        at: None,
        holds_fallback: false,
    });
}

/// C2-W-011, C2-W-117: records that `node`, or its field `field`, could not be written. One entry per node and field.
pub fn lose<'v>(w: &mut Writer<'_>, node: impl Into<V<'v>>, field: Option<&str>) {
    lose_at(w, node, field, None);
}

/// Records a node that the parse of the written lines does not hold as it is. A node that lost a field differs by it, so
/// that is no loss of the node.
pub fn lose_compared<'v>(w: &mut Writer<'_>, node: impl Into<V<'v>>) {
    let node: V<'v> = node.into();
    if !w.is_lost(node) {
        lose(w, node, None);
    }
}

/// C2-A-175: loses the extension `node`, whose fallback is written in its place, and marks the loss.
pub fn lose_to_fallback<'v>(w: &mut Writer<'_>, node: impl Into<V<'v>>) {
    let before = w.sp.losses.len();
    lose(w, node, None);
    if let Some(loss) = w.sp.losses.get_mut(before) {
        loss.holds_fallback = true;
    }
}

/// A reference href loss uses the JavaScript writer's diagnostic wording.
pub fn lose_href<'v>(w: &mut Writer<'_>, node: impl Into<V<'v>>) {
    let node: V<'v> = node.into();
    let before = w.sp.losses.len();
    lose(w, node, Some("href"));
    if let Some(loss) = w.sp.losses.get_mut(before) {
        loss.message = format!(
            "Carve source cannot spell the field href of a {} node here",
            ty(node)
        );
    }
}

/// [`lose`], with the offset in the value of a text of its first character that does not read back.
pub fn lose_at<'v>(
    w: &mut Writer<'_>,
    node: impl Into<V<'v>>,
    field: Option<&str>,
    at: Option<usize>,
) {
    let node: V<'v> = node.into();
    // C2-W-117: the line end that a stand-in is read for is a loss of its own.
    if w.sources.read_ends.contains(&id(node)) {
        return;
    }
    // A field the node does not have is reported at the node.
    let place = field.filter(|f| node.get(f).is_some());
    // A slot that lost its blocks stays. Any other lost node is not written, and none of its fields is.
    let stays = matches!(
        super::node::kind(node),
        crate::ast::NodeKind::TableCell | crate::ast::NodeKind::Caption
    );
    if place.is_some() && !stays && w.sp.lost.contains_place(id(node), None) {
        return;
    }
    if !w.sp.lost.insert(id(node), place) {
        return;
    }
    let whole = Loss::of_node(node);
    let field_message = |f: &str| {
        let field = if f.is_empty() {
            "a field".into()
        } else {
            format!("field {f}")
        };
        format!(
            "Carve source cannot spell {field} of a {} node here",
            ty(node)
        )
    };
    w.sp.losses.push(Loss {
        code: field.map_or(whole.code, |_| "field-unspellable"),
        message: field.map_or(whole.message.clone(), field_message),
        step: place.map(|f| format!("/{f}")),
        at,
        ..whole
    });
}
