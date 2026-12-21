//! Resolve writer-repairs positions against the same parser and lint rows
//! as the reader. These filters select candidates, never a successful read.
use super::{Grammar, arr, ascii, camel, load, s};
use std::fmt::Write as _;
use std::path::Path;

const CLASSES: &[(&str, &str)] = &[
    (
        "REFERENCE_PADDING",
        "/spelling/label_padding_before/reference",
    ),
    (
        "DEFINITION_PADDING",
        "/spelling/label_padding_before/definition",
    ),
    ("ORDERED_PREFIX", "/probes/line/ordered_prefix"),
    ("QUOTE_RETRY", "/probes/edge/quote_retry_neighbors"),
    ("FOREST_KEY", "/certificates/bracket_forest/key_chars"),
    ("FOREST_VALUE", "/certificates/bracket_forest/value_chars"),
];

const NODE_TESTS: &[(&str, &str)] = &[
    (
        "starts_code_run",
        "/ownership/code_run_edges/starts_with_run",
    ),
    ("ends_code_run", "/ownership/code_run_edges/ends_with_run"),
    ("open_unfenced", "/probes/line/open_unfenced"),
    ("comment_below", "/probes/line/comment_below"),
    ("chain_opener", "/probes/bracket/chain_openers"),
    ("bracket_barrier", "/probes/bracket/nested_barriers"),
    ("caption_first", "/lint/caption_scan/first_line"),
    (
        "caption_continuation",
        "/lint/caption_scan/continuation_only",
    ),
];

const OFFSETS: &[(&str, &str)] = &[
    ("BRACED_DASH_OFFSET", "/probes/edge/braced_dash_offset"),
    (
        "TREE_DASH_OFFSET",
        "/ownership/hyphen_offset_when_second_starts_tree_dash",
    ),
    (
        "QUOTE_BLANKS",
        "/recovery/quote_prefix/optional_blanks_after_each",
    ),
];

const FLAGS: &[(&str, &str)] = &[
    (
        "SKIP_CAPTION_INITIAL",
        "/lint/caption_scan/inside_caption_skip_initial_paragraph_mark",
    ),
    (
        "CAPTION_HARD_BREAK_CONTENT",
        "/lint/caption_scan/inside_caption_hard_break_counts_as_content",
    ),
    (
        "CODE_END_NEEDS_NO_ATTRS",
        "/ownership/code_run_edges/end_requires_no_attributes",
    ),
    (
        "SKIP_EMPTY_PAIR",
        "/ownership/closer_chain/skip_glued_empty_pair",
    ),
];

// Position names for algorithms that require writer state. A new
// policy needs a corresponding implementation before the pin can move.
const POLICIES: &[(&str, &str)] = &[
    ("/spelling/snippet_sigil", "$"),
    ("/spelling/heading_mark", "="),
    ("/spelling/email_label_separator", "."),
    ("/spelling/qualified_name_separator", "."),
    ("/probes/include_option/stored_quote", "output_quote"),
    ("/spelling/output_quote", "\""),
    ("/probes/line/open_container_check", "last_child"),
    ("/ownership/glued_target_on_tree", "escape_prefix"),
    ("/ownership/run_owner", "unescaped_first_unit_of_run"),
    ("/rescue/quote_before_run", "bracket_else_second_unit"),
    ("/probes/use", "optional_candidate_filters_only"),
    ("/probes/brace/exclude_after_code", "raw_inline"),
    ("/probes/edge/defer_in_group_after_name", "_"),
    ("/probes/edge/pair_substitute/edge", "="),
    ("/probes/edge/pair_substitute/stand_in", "!"),
    ("/probes/edge/reuse_authored_ticks", "emphasis"),
    (
        "/probes/edge/keep_lengthening_tick_if",
        "reported_tick_opener",
    ),
    (
        "/probes/edge/drop_lengthening_escape_if",
        "reported_inside_owner",
    ),
    ("/probes/edge/delete_requires", "only_braced_openers_inside"),
    ("/certificates/use", "optional_candidate_filters_only"),
    ("/ownership/transparent_neighbor", "braced_comment"),
    (
        "/ownership/line_target",
        "first_character_or_ordered_delimiter",
    ),
    (
        "/ownership/behind_marker",
        "individual_escape_without_line_kind",
    ),
    ("/ownership/closer_chain/scope", "direct_text_children"),
    (
        "/ownership/closer_chain/stop_at",
        "same_mark_opener_in_failed_parse",
    ),
    ("/probes/bracket/alt_adjacent_pair", "close_then_open"),
    ("/rescue/apparent_value/after", "attribute_key"),
    (
        "/rescue/apparent_value/optional_blanks_around",
        "key_value_separator",
    ),
    ("/rescue/apparent_value/quote", "output_quote"),
    (
        "/rescue/apparent_value/escape_if_before_closing_quote",
        "opening_brace",
    ),
    ("/rescue/depth/from", "bulk"),
    ("/rescue/depth/escape", "brackets_beyond_inline_cap"),
    ("/rescue/split_dash", "first_text_hyphen_after_tree_dash"),
    ("/certificates/bracket_forest/root", "single_paragraph"),
    (
        "/certificates/bracket_forest/leaf",
        "opening_bracket_then_space",
    ),
    (
        "/certificates/bracket_forest/attributes",
        "nonempty_key_values_with_unique_valid_keys",
    ),
    ("/recovery/authored/verify", "whole_output"),
    ("/recovery/quote_prefix/max", "authored_quote_depth"),
    (
        "/recovery/table_fragments/count",
        "one_wrap_per_nonempty_continuation_fragment",
    ),
    (
        "/recovery/table_fragments/line",
        "one_through_continuation_lines",
    ),
    (
        "/recovery/table_fragments/column",
        "zero_through_colspan_minus_one",
    ),
    ("/recovery/table_fragments/without_fact", "one_line"),
    ("/recovery/extension/block_source", "claimable_name"),
    (
        "/recovery/extension/div_title",
        "single_line_read_whole_between_quotes",
    ),
    ("/recovery/extension/fence_title", "quoted_text"),
    ("/recovery/extension/core_readback", "canonical_content"),
];
const PROCEDURES: &[(&str, &[&str])] = &[
    ("/spelling/snippet_name_first", &["0-9", "A-Z", "_", "a-z"]),
    ("/spelling/snippet_name_rest_extra", &["-"]),
    ("/probes/include_option/quote_if_first", &["\"", "'"]),
    (
        "/probes/include_option/quote_if_contains",
        &["\t", " ", "@", "}"],
    ),
    (
        "/rescue/attribute_brace_order",
        &[
            "glued_before_node",
            "last_inside_before_own_attributes",
            "nearest_before_node",
        ],
    ),
    (
        "/ownership/reference_restore",
        &[
            "all_together",
            "each_in_document_order_with_earlier_choices",
        ],
    ),
    ("/certificates/bracket_forest/owners", &["span"]),
    ("/recovery/authored/requires", &["source", "byte_range"]),
    (
        "/recovery/authored/order",
        &["failed_leaves", "remaining_changed_leaves"],
    ),
    ("/recovery/reference/requires", &["key", "rawRef"]),
    ("/recovery/reference/match", &["content", "key", "refForm"]),
];

/// The writer escapes every byte of a matched mark. Its boundaries must
/// therefore be character boundaries, including inside a doubled mark.
struct PairMark<'a>(&'a str);

impl<'a> PairMark<'a> {
    fn new(mark: &'a str) -> Self {
        match mark.as_bytes() {
            [first] if first.is_ascii_punctuation() => Self(mark),
            [a, b] if a == b && a.is_ascii_punctuation() => Self(mark),
            _ => panic!("unsupported pair mark {mark:?}"),
        }
    }

    /// Bind each scanner to its delimiter family. The model supplies the
    /// mark, the mode and the ordering, including the two doubled marks.
    fn emit(&self, grammar: &Grammar, id: &str, mode: Option<&str>, out: &mut String) {
        let (node, expected) = match id {
            "deprecated-bare-highlight" => ("highlight", Some("highlight")),
            "deprecated-bare-strike" => ("strike", Some("strict")),
            "deprecated-bare-underline" => ("underline", Some("strict")),
            "markdown-strikethrough-double-tilde" => ("strike", None),
            "markdown-strong-double-star" => ("strong", None),
            _ => panic!("unsupported pair rule {id}"),
        };
        assert_eq!(mode, expected, "unsupported pair mode for {id}");
        let unit = grammar.braced.get(node).expect("braced pair delimiter");
        let mark = self.0;
        assert_eq!(
            mark,
            unit.repeat(if mode.is_some() { 1 } else { 2 }),
            "wrong mark for {id}"
        );
        let variant = camel(mode.unwrap_or("loose"));
        let exclude = (node == "strong").then(|| char::from(ascii(unit)));
        let _ = writeln!(
            out,
            "Self {{ mark: {mark:?}, mode: Mode::{variant}, exclude_inner_mark: {exclude:?}, #[cfg(test)] id: {id:?} }},"
        );
    }

    fn first(&self) -> String {
        self.0[..1].to_owned()
    }
}

impl Grammar {
    pub(super) fn positions(&mut self, dir: &Path) {
        let catalog = load(
            &dir.join("../spec-conformance"),
            "writer-escape-tables.json",
        );
        let source = s(&catalog, "repair_source")
            .strip_prefix("spec/0.2/data/")
            .expect("repair data path");
        let data = load(dir, source);
        let pos = &data["positions"];
        let field = |path: &str| {
            pos.pointer(path)
                .unwrap_or_else(|| panic!("missing {path}"))
        };
        for &(path, rule) in POLICIES {
            assert_eq!(field(path), rule, "unsupported writer policy at {path}");
        }
        assert_eq!(field("/ownership/closer_chain/skip_nested_owners"), true);
        assert_eq!(field("/rescue/apparent_value/keep_inner_escapes"), true);
        assert_eq!(field("/probes/brace/empty_pair_run"), 2);
        // Keep the shared include policy pinned. The Rust serializer handles
        // empty option values separately, before the bare value probe.
        assert_eq!(field("/probes/include_option/quote_empty"), true);
        assert_eq!(field("/probes/line/also_if_captioned"), true);
        assert_eq!(field("/probes/line/unfenced_quote_takes_comment"), true);
        let list = |path: &str| {
            let entries = field(path)
                .as_array()
                .unwrap_or_else(|| panic!("missing {path}"));
            assert!(!entries.is_empty(), "empty {path}");
            entries.iter().map(|v| v.as_str().expect("position entry"))
        };
        self.character("OUTPUT_QUOTE", s(&pos["spelling"], "output_quote"));
        self.position_lists(dir, list, s(&pos["lint"], "caption_rule"));
        for &(name, path) in OFFSETS {
            let value = field(path)
                .as_u64()
                .unwrap_or_else(|| panic!("missing {path}"));
            let _ = writeln!(self.code, "pub const {name}: usize = {value};");
        }
        for &(name, path) in FLAGS {
            let value = field(path)
                .as_bool()
                .unwrap_or_else(|| panic!("missing {path}"));
            let _ = writeln!(self.code, "pub const {name}: bool = {value};");
        }
        Self::check_procedures(list);
    }

    fn position_lists<'a, I: Iterator<Item = &'a str>>(
        &mut self,
        dir: &Path,
        list: impl Fn(&str) -> I,
        caption: &str,
    ) {
        for &(name, path) in CLASSES {
            self.class(name, list(path).map(str::to_owned));
        }
        self.ast_positions(dir, &list);
        self.brace_marks("CAP_MARKS", list("/probes/brace/at_depth_cap"));
        self.brace_marks(
            "COMMENT_RESCUE",
            list("/probes/brace/unclosed_before_comment"),
        );
        self.partial_key(dir, list("/probes/brace/key_rest_extra"));
        self.class_or_id(list("/probes/brace/class_or_id_next_excludes"));
        self.fragment_order(list("/recovery/table_fragments/content_order"));
        self.crossing(dir, "CROSSING", list("/probes/bracket/crossing_openers"));
        self.crossing(dir, "ALT_OPENERS", list("/probes/bracket/alt_with_bracket"));
        self.lint_pairs(dir, list("/lint/pair_rules"), caption);
        self.lint_text(dir, list("/lint/text_start_rules"));
        self.forest_exclusions(list("/certificates/bracket_forest/excluded_keys"));
        self.title_suffixes(list("/recovery/extension/plain_title_word_suffix"));
    }

    /// Validate wire names before camel casing. Punctuation differences
    /// that disappear from a Rust identifier are significant in the AST.
    fn ast_positions<'a, I: Iterator<Item = &'a str>>(
        &mut self,
        dir: &Path,
        list: impl Fn(&str) -> I,
    ) {
        let schema = load(dir, "ast-schema.json");
        let defs = &schema["$defs"];
        for &(name, path) in NODE_TESTS {
            for node in list(path) {
                assert_eq!(
                    defs[node]["properties"]["type"]["const"], node,
                    "invalid AST node {node} at {path}"
                );
            }
            self.node_test(name, list(path));
        }
        let forms = "/ownership/key_from_content";
        for node in ["link", "image"] {
            let allowed = arr(&defs[node]["properties"]["refForm"], "enum");
            for form in list(forms) {
                assert!(
                    allowed.iter().any(|entry| entry == form),
                    "invalid reference form {form} for {node}"
                );
            }
        }
        self.reference_forms(list(forms));
    }

    fn title_suffixes<'a>(&mut self, entries: impl Iterator<Item = &'a str>) {
        let suffixes = entries.map(|x| char::from(ascii(x))).collect::<Vec<_>>();
        let _ = writeln!(
            self.code,
            "pub const TITLE_SUFFIXES: &[char] = &{suffixes:?};"
        );
    }

    fn node_test<'a>(&mut self, name: &str, nodes: impl Iterator<Item = &'a str>) {
        let kinds = nodes
            .map(|node| format!("NodeKind::{}", camel(node)))
            .collect::<Vec<_>>()
            .join(" | ");
        let _ = writeln!(
            self.code,
            "pub const fn {name}(kind: NodeKind) -> bool {{ matches!(kind, {kinds}) }}"
        );
    }

    fn reference_forms<'a>(&mut self, forms: impl Iterator<Item = &'a str>) {
        let variants = forms
            .map(|form| format!("LinkRefForm::{}", camel(form)))
            .collect::<Vec<_>>()
            .join(" | ");
        let _ = writeln!(
            self.code,
            "pub fn key_from_content(value: &str) -> bool {{
            use crate::ast::LinkRefForm;
            matches!(LinkRefForm::from_name(value), Some({variants}))
        }}"
        );
    }

    fn forest_exclusions<'a>(&mut self, strings: impl Iterator<Item = &'a str>) {
        let patterns = strings
            .map(|v| format!("{v:?}"))
            .collect::<Vec<_>>()
            .join(" | ");
        let _ = writeln!(
            self.code,
            "pub fn excluded_forest_key(value: &str) -> bool {{ matches!(value, {patterns}) }}"
        );
    }

    fn brace_marks<'a>(&mut self, name: &str, nodes: impl Iterator<Item = &'a str>) {
        let marks = nodes
            .map(|node| {
                self.braced
                    .get(node)
                    .unwrap_or_else(|| panic!("no braced delimiter for {node}"))
                    .clone()
            })
            .collect::<Vec<_>>();
        self.class(name, marks.into_iter());
    }

    fn partial_key<'a>(&mut self, dir: &Path, extra: impl Iterator<Item = &'a str>) {
        let data = load(dir, "attribute-block.json");
        let key = arr(&data, "shapes")
            .iter()
            .find(|r| r["name"] == "key")
            .expect("key shape");
        let ranges = arr(&key["shape"], "rest");
        assert!(!ranges.is_empty(), "missing key rest class");
        let rest = ranges.iter().map(|r| r.as_str().expect("key range"));
        self.class(
            "PROBE_KEY",
            rest.map(str::to_owned).chain(extra.map(str::to_owned)),
        );
    }

    fn class_or_id<'a>(&mut self, excluded: impl Iterator<Item = &'a str>) {
        let conditions = excluded
            .map(|name| match name {
                "whitespace" => "!c.is_whitespace()",
                "opening_brace" => "c != ch::LBRACE",
                "closing_brace" => "c != ch::RBRACE",
                _ => panic!("unsupported class or id exclusion {name}"),
            })
            .collect::<Vec<_>>()
            .join(" && ");
        let _ = writeln!(
            self.code,
            "pub fn class_or_id_next(c: char) -> bool {{ {conditions} }}"
        );
    }

    /// The sort key and the monotonicity check must use the same order.
    fn fragment_order<'a>(&mut self, order: impl Iterator<Item = &'a str>) {
        let parts = order.collect::<Vec<_>>();
        let mut fields = parts.clone();
        fields.sort_unstable();
        assert_eq!(fields, ["col", "line", "row"], "invalid fragment order");
        let key = parts.join(", ");
        let _ = writeln!(
            self.code,
            "pub fn fragment_key(row:i64,col:i64,line:i64) -> (i64,i64,i64) {{ ({key}) }}"
        );
    }

    fn crossing<'a>(&mut self, dir: &Path, name: &str, rows: impl Iterator<Item = &'a str>) {
        let atoms = load(dir, "inline-atoms.json");
        let brackets = load(dir, "inline-brackets.json");
        let sigils = load(dir, "inline-sigils.json");
        self.class(
            name,
            rows.map(|row| {
                let opener = arr(&atoms, "atoms")
                    .iter()
                    .chain(arr(&brackets, "brackets"))
                    .chain(arr(&sigils, "sigils"))
                    .filter(|r| r["name"] == row)
                    .find_map(|r| {
                        ["prefix", "sigil", "opener_run", "opener"]
                            .into_iter()
                            .find_map(|key| r[key].as_str())
                    })
                    .unwrap_or_else(|| panic!("no opening character for {row}"));
                opener.get(..1).expect("ASCII opener").to_owned()
            }),
        );
    }

    fn lint_text<'a>(&mut self, dir: &Path, ids: impl Iterator<Item = &'a str>) {
        let schema = load(dir, "schemas/writer-repairs.schema.json");
        let lint = &schema["properties"]["positions"]["properties"]["lint"]["properties"];
        let ids = ids.collect::<Vec<_>>();
        assert_eq!(
            arr(&lint["text_start_rules"], "const"),
            ids.as_slice(),
            "text rule inventory"
        );
        assert_eq!(
            ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
            5
        );
        let catalog = load(dir, "lint-rules.json");
        let model = load(dir, "lint-model.json");
        let mut variants = String::new();
        let mut codes = String::new();
        for id in ids {
            arr(&catalog, "rules")
                .iter()
                .find(|r| r["id"] == id)
                .unwrap_or_else(|| panic!("unknown lint rule {id}"));
            let (index, rule) = arr(&model, "rules")
                .iter()
                .enumerate()
                .find(|(_, r)| r["id"] == id)
                .unwrap_or_else(|| panic!("no lint model for {id}"));
            match id {
                "bare-html-tag" | "block-marker-as-text" | "table-shaped-paragraph" => {
                    assert_eq!(rule["over"], "line");
                }
                "emphasis-marker-before-attributes" | "unclosed-inline-emphasis" => {
                    assert_eq!(rule["over"], "inline");
                    assert!(arr(rule, "types").iter().any(|ty| ty == "text_run"));
                }
                _ => panic!("unsupported text start rule {id}"),
            }
            let variant = camel(id);
            let _ = write!(variants, "{variant} = {index},");
            let _ = write!(codes, "{id:?} => Some(Self::{variant}),");
        }
        let _ = writeln!(
            self.pairs,
            "#[derive(Clone, Copy, Eq, PartialEq)]
             #[repr(usize)]
             pub(crate) enum TextRule {{ {variants} }}
             impl TextRule {{
                pub(crate) fn from_code(code: &str) -> Option<Self> {{
                    match code {{ {codes} _ => None }}
                }}
             }}"
        );
    }

    fn pair_ids<'a>(dir: &Path, ids: impl Iterator<Item = &'a str>, caption: &str) -> Vec<&'a str> {
        let schema = load(dir, "schemas/writer-repairs.schema.json");
        let lint = &schema["properties"]["positions"]["properties"]["lint"]["properties"];
        assert_eq!(lint["caption_rule"]["const"], caption, "caption rule");
        let ids = ids.collect::<Vec<_>>();
        assert_eq!(
            arr(&lint["pair_rules"], "const"),
            ids.as_slice(),
            "pair inventory"
        );
        assert_eq!(
            ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
            5
        );
        ids
    }

    fn lint_pairs<'a>(&mut self, dir: &Path, ids: impl Iterator<Item = &'a str>, caption: &str) {
        let catalog = load(dir, "lint-rules.json");
        let model = load(dir, "lint-model.json");
        let rule = |id: &str| {
            assert!(
                arr(&catalog, "rules").iter().any(|r| r["id"] == id),
                "unknown lint rule {id}"
            );
            arr(&model, "rules")
                .iter()
                .find(|r| r["id"] == id)
                .unwrap_or_else(|| panic!("no lint model for {id}"))
        };
        let scan = rule(caption);
        assert_eq!(scan["over"], "line");
        let body_start = arr(&scan["when"], "all")
            .iter()
            .find_map(|test| {
                let [field, prefix] = arr(test, "starts") else {
                    return None;
                };
                (field["f"] == "body").then(|| prefix.as_str()).flatten()
            })
            .expect("caption body prefix");
        assert_eq!(body_start, self.caption_start, "caption spelling");
        self.literal("LINT_CAPTION_START", body_start);
        let mut pairs = String::new();
        let mut highlight = None;
        let mut marks = Vec::new();
        for id in Self::pair_ids(dir, ids, caption) {
            let row = rule(id);
            let args = arr(&row["each"], "pairs");
            assert_eq!(
                arr(row, "types"),
                ["text_run"],
                "unsupported pair subject for {id}"
            );
            let mark = PairMark::new(args[1].as_str().expect("pair mark"));
            assert_eq!(row["over"], "inline", "unsupported pair scope for {id}");
            assert_eq!(args[0]["f"], "text", "unsupported pair source for {id}");
            // The writer prefilter and the lint trigger must select the
            // same text and the same complete mark, including doubled marks.
            assert_eq!(
                arr(&row["when"], "contains"),
                &args[..2],
                "different lint trigger and scan for {id}"
            );
            let mode = args.get(2).map(|v| v.as_str().expect("pair mode"));
            mark.emit(self, id, mode, &mut pairs);
            if mode == Some("highlight") {
                assert!(
                    highlight.replace(marks.len()).is_none(),
                    "multiple highlight rules"
                );
            }
            marks.push(mark.first());
        }
        let highlight = highlight.expect("missing highlight rule");
        self.class("PAIR_MARKS", marks.into_iter());
        let _ = writeln!(
            self.pairs,
            "impl PairRule {{ pub(crate) const ALL: [Self; 5] = [{pairs}]; pub(crate) const HIGHLIGHT: Self = Self::ALL[{highlight}]; }}"
        );
    }

    // A different order requires a different traversal. The generator
    // accepts only procedures the writer implements.
    fn check_procedures<'a, I: Iterator<Item = &'a str>>(list: impl Fn(&str) -> I) {
        for &(path, expected) in PROCEDURES {
            assert!(
                list(path).eq(expected.iter().copied()),
                "unsupported procedure at {path}"
            );
        }
    }
}
