//! Compile parser character classes and node spellings for writer probes.
use super::{arr, camel, load, s};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

#[path = "writer_positions.rs"]
mod positions;

pub(super) fn generate(dir: &Path) -> [String; 2] {
    let mut grammar = Grammar::default();
    grammar.delimiters(dir);
    grammar.braces(dir);
    grammar.attributes(dir);
    grammar.atoms(dir);
    grammar.brackets(dir);
    grammar.prefixes(dir);
    grammar.sigils(dir);
    grammar.fences(dir);
    grammar.lines(dir);
    grammar.ordered(dir);
    grammar.hyphens(dir);
    grammar.positions(dir);
    let pairs = std::mem::take(&mut grammar.pairs);
    [grammar.finish(), pairs]
}

/// Characters are needed both in byte scans and at Unicode text boundaries.
#[derive(Default)]
struct Grammar {
    pairs: String,
    caption_start: String,
    braced: BTreeMap<String, String>,
    code: String,
    bytes: String,
    chars: String,
}

impl Grammar {
    fn finish(self) -> String {
        format!(
            "{}\npub mod byte {{ {} }}\npub mod ch {{ {} }}",
            self.code, self.bytes, self.chars
        )
    }

    fn character(&mut self, name: &str, value: &str) {
        let c = ascii(value);
        self.byte(name, value);
        let _ = writeln!(self.chars, "pub const {name}: char = {:?};", char::from(c));
    }

    fn byte(&mut self, name: &str, value: &str) {
        let c = ascii(value);
        let _ = writeln!(self.bytes, "pub const {name}: u8 = {c};");
    }

    fn literal(&mut self, name: &str, value: &str) {
        assert!(!value.is_empty(), "missing spelling for {name}");
        let _ = writeln!(self.code, "pub const {name}: &str = {value:?};");
    }

    fn class(&mut self, name: &str, ranges: impl Iterator<Item = String>) {
        let mut bytes = Vec::new();
        for range in ranges {
            match *range.as_bytes() {
                [lo, b'-', hi] => bytes.extend(lo..=hi),
                [b] => bytes.push(b),
                _ => panic!("unsupported character class member {range:?}"),
            }
        }
        assert!(!bytes.is_empty(), "empty character class {name}");
        let _ = writeln!(
            self.code,
            "pub const {name}: crate::chars::ByteSet = crate::chars::ByteSet::new(&{bytes:?}, &[], None);"
        );
    }

    fn delimiters(&mut self, dir: &Path) {
        let data = load(dir, "inline-delimiters.json");
        let rows = arr(&data, "delimiters");
        let mut marks = String::new();
        let mut bare = String::new();
        let mut flanks = None;
        let mut bare_marks = Vec::new();
        for row in rows {
            let node = s(row, "node");
            let variant = camel(node);
            let mark = s(row, "mark");
            let byte = ascii(mark);
            if s(row, "form") == "braced" {
                self.braced.insert(node.to_owned(), mark.to_owned());
                assert_eq!(s(row, "opener"), format!("{{{mark}"));
                assert_eq!(s(row, "closer"), format!("{mark}}}"));
                let _ = writeln!(marks, "NodeKind::{variant} => Some({byte}),");
                if node == "superscript" {
                    self.literal("SUPERSCRIPT_OPEN", s(row, "opener"));
                }
                continue;
            }
            assert_eq!(s(row, "form"), "bare");
            bare_marks.push(mark.to_owned());
            assert_eq!(row["max_run"], 1);
            let _ = writeln!(
                self.chars,
                "pub const {}: char = {:?};",
                node.to_ascii_uppercase(),
                char::from(byte)
            );
            let _ = writeln!(bare, "NodeKind::{variant} => Some({:?}),", char::from(byte));
            // All bare marks currently share one pair of flank tests.
            let failures = arr(row, "fails_when");
            assert!(
                matches!(failures, [only] if only == "own_mark_between_two_word_characters_inside"),
                "unsupported bare delimiter failure rule"
            );
            let read = |key| {
                let rule = &row[key];
                Flanks {
                    before: Condition::parse(s(rule, "before")),
                    after: Condition::parse(s(rule, "after")),
                }
            };
            let rules = (read("can_open"), read("can_close"));
            if let Some(previous) = flanks.replace(rules) {
                assert_eq!(
                    previous, rules,
                    "different flank rules require per-mark dispatch"
                );
            }
        }
        let _ = writeln!(self.code, "
            pub const fn delimiter(kind: NodeKind) -> Option<u8> {{ match kind {{ {marks} _ => None }} }}
            pub const fn bare_mark(kind: NodeKind) -> Option<char> {{ match kind {{ {bare} _ => None }} }}");
        self.class("BARE", bare_marks.into_iter());
        let (open, close) = flanks.expect("missing bare delimiters");
        self.flank_test("can_open", open);
        self.flank_test("can_close", close);
    }

    fn flank_test(&mut self, name: &str, rule: Flanks) {
        let left = rule.before.test("before");
        let right = rule.after.test("after");
        let _ = writeln!(
            self.code,
            "pub fn {name}(before: Option<char>, after: Option<char>) -> bool {{ {left} && {right} }}"
        );
    }

    fn braces(&mut self, dir: &Path) {
        let braces = load(dir, "inline-braces.json");
        let mut marks = Vec::new();
        for role in [Comment::Braced, Comment::Editorial] {
            let row = arr(&braces, "order")
                .iter()
                .find(|r| r["name"] == role.name())
                .expect("comment role");
            let opener = s(row, "opener");
            let mark = opener.strip_prefix('{').expect("comment brace");
            assert_eq!(s(row, "closer"), format!("{mark}}}"));
            marks.push(mark.to_owned());
            if matches!(role, Comment::Braced) {
                self.literal("COMMENT_OPEN", opener);
                self.literal("COMMENT_CLOSE", s(row, "closer"));
            }
        }
        self.class("COMMENT_MARKS", marks.into_iter());
        let lines = load(dir, "line-shapes.json");
        let include = arr(&lines, "shapes")
            .iter()
            .find(|r| r["name"] == "include")
            .expect("include shape");
        let first = arr(include, "sequence").first().expect("include opener");
        assert_eq!(first["part"], "literal");
        self.literal("INCLUDE_OPEN", s(first, "text"));
    }

    fn atoms(&mut self, dir: &Path) {
        let data = load(dir, "inline-atoms.json");
        let atom = |name: &str| {
            arr(&data, "atoms")
                .iter()
                .find(|r| r["name"] == name)
                .expect("inline atom")
        };
        let code = atom("code_span");
        assert_eq!(code["closer"], "run_of_opener_length");
        self.character("TICK", s(code, "opener_run"));
        let angle = atom("autolink");
        let xref = atom("cross_reference");
        assert!(s(xref, "opener").starts_with(s(angle, "opener")));
        assert_eq!(xref["closer"], angle["closer"]);
        self.character("ANGLE", s(angle, "opener"));
        let end = char::from(ascii(s(angle, "closer")));
        let _ = writeln!(self.chars, "pub const ANGLE_END: char = {end:?};");
        self.character("LPAREN", s(atom("link_tail"), "opener"));
        self.byte("RPAREN", s(atom("link_tail"), "closer"));
        self.byte("ESCAPE", s(atom("backslash_escape"), "opener"));
        self.character("MATH", s(atom("math_inline"), "prefix"));
        let literal = char::from(ascii(s(atom("literal_text_span"), "prefix")));
        let _ = writeln!(self.chars, "pub const LITERAL: char = {literal:?};");
    }

    fn brackets(&mut self, dir: &Path) {
        let data = load(dir, "inline-brackets.json");
        let role = |name: &str| {
            arr(&data, "brackets")
                .iter()
                .find(|r| r["name"] == name)
                .expect("bracket role")
        };
        let open = s(role("plain_pair"), "opener");
        for name in [
            "full_reference",
            "collapsed_reference",
            "image",
            "inline_link",
        ] {
            assert_eq!(s(role(name), "opener"), open);
        }
        let note = role("footnote_reference");
        let reference = s(note, "opener");
        let inline = s(role("inline_footnote"), "opener");
        let caret = inline.strip_suffix(open).expect("inline note prefix");
        assert_eq!(reference.strip_prefix(open), Some(caret));
        self.literal("ADJACENT_BRACKETS", &format!("{}{open}", s(note, "closer")));
        self.literal("FOREST_LEAF", &format!("{open} "));
        self.character("LBRACKET", open);
        self.character("RBRACKET", s(note, "closer"));
        self.character("CARET", caret);
        self.byte("IMAGE", s(role("image"), "prefix"));
        self.literal("INLINE_NOTE", inline);
        self.literal("NOTE_REF", reference);
    }

    /// The table resolves prefixes and escape positions, including the two
    /// possible lengths of the math sigil. A glued prefix can join a sibling.
    fn prefixes(&mut self, dir: &Path) {
        let table = load(
            &dir.join("../spec-conformance"),
            "writer-escape-tables.json",
        );
        let mut joining = Vec::new();
        let mut brackets = Vec::new();
        for kind in arr(&table, "opener_kinds") {
            let group = s(kind, "name");
            if !matches!(group, "bracket_opener" | "inline_atom_prefix") {
                continue;
            }
            for row in arr(kind, "predicates") {
                let Some(glued) = row.get("when_glued_target_is_tree_node") else {
                    continue;
                };
                let sigil = s(glued, "escape_target");
                joining.push(sigil.to_owned());
                if group == "bracket_opener" {
                    brackets.push(sigil.to_owned());
                }
                let name = s(row, "parser_row").to_ascii_uppercase();
                let offset = row["escape_offset"].as_u64().expect("escape offset");
                let _ = writeln!(self.code, "pub const {name}_OFFSET: usize = {offset};");
            }
        }
        self.class("BRACKET_SIGILS", brackets.into_iter());
        self.class("GLUED_SIGILS", joining.into_iter());
    }

    fn sigils(&mut self, dir: &Path) {
        let data = load(dir, "inline-sigils.json");
        let sigil = |name: &str| {
            arr(&data, "sigils")
                .iter()
                .find(|r| r["name"] == name)
                .expect("inline sigil")
        };
        let extension = sigil("inline_extension");
        self.character("EXTENSION_BRACKET", s(extension, "glued_after"));
        self.character("EXTENSION", s(extension, "sigil"));
        self.class(
            "EXTENSION_EXCLUDED_BEFORE",
            arr(extension, "not_after")
                .iter()
                .map(|v| v.as_str().expect("excluded neighbor").to_owned()),
        );
        let shape = &extension["name_shape"];
        for (field, name) in [
            ("first", "EXTENSION_START"),
            ("rest", "EXTENSION_REST"),
            ("not_last", "EXTENSION_NOT_LAST"),
        ] {
            self.class(
                name,
                arr(shape, field)
                    .iter()
                    .map(|v| v.as_str().expect("extension name character").to_owned()),
            );
        }
        let mention = sigil("mention");
        let tag = sigil("tag");
        assert_eq!(mention["name_shape"], tag["name_shape"]);
        for row in [mention, tag] {
            assert_eq!(row["run_not_followed_by"], "unicode_letter_number_or_mark");
        }
        let name = &mention["name_shape"];
        let chars = arr(name, "chars");
        assert!(!chars.is_empty(), "missing sigil name characters");
        self.class(
            "SIGIL_CONTINUATION",
            chars
                .iter()
                .map(|v| v.as_str().expect("name character").to_owned())
                .chain(std::iter::once(s(name, "joiner").to_owned())),
        );
        self.class(
            "SIGIL_NOT_LAST",
            arr(name, "not_last")
                .iter()
                .map(|v| v.as_str().expect("name ending").to_owned()),
        );
    }

    fn fences(&mut self, dir: &Path) {
        let data = load(dir, "line-shapes.json");
        let run = |name: &str| {
            let shape = arr(&data, "shapes")
                .iter()
                .find(|r| r["name"] == name)
                .expect("fence shape");
            let first = arr(shape, "sequence").first().expect("fence run");
            assert_eq!(first["part"], "run");
            assert_eq!(first["same"], true);
            let [mark] = arr(first, "chars") else {
                panic!("expected a single fence mark")
            };
            let mark = mark.as_str().expect("fence mark");
            let min = usize::try_from(first["min"].as_u64().expect("minimum fence length"))
                .expect("fence length");
            assert!(min > 0);
            (ascii(mark), mark.repeat(min))
        };
        for (name, opener, closer) in [
            ("CODE_FENCE", "code_fence_opener", "code_fence_closer"),
            (
                "COMMENT_FENCE",
                "comment_block_opener",
                "comment_block_closer",
            ),
            ("DIV_FENCE", "div_opener", "div_bare_run"),
        ] {
            let (mark, prefix) = run(opener);
            assert_eq!(run(closer), (mark, prefix.clone()), "fence ends must agree");
            let _ = writeln!(
                self.code,
                "pub const {name}: Fence = Fence {{ mark: {mark}, prefix: {prefix:?} }};"
            );
        }
        let div = char::from(run("div_opener").0);
        let _ = writeln!(self.chars, "pub const DIV: char = {div:?};");
        let label = arr(&data, "refs")
            .iter()
            .find(|r| r["name"] == "bracket_label")
            .expect("fence label");
        let closer = char::from(ascii(s(label, "closer")));
        let _ = writeln!(self.chars, "pub const LABEL_END: char = {closer:?};");
    }

    fn lines(&mut self, dir: &Path) {
        let data = load(dir, "line-shapes.json");
        let shape = |name: &str| {
            arr(&data, "shapes")
                .iter()
                .find(|r| r["name"] == name)
                .expect("line shape")
        };
        let literal = |name: &str, at: usize| {
            let part = arr(shape(name), "sequence").get(at).expect("line literal");
            assert_eq!(part["part"], "literal");
            let text = s(part, "text");
            assert!(!text.is_empty(), "missing marker for {name}");
            text
        };
        let front = literal("frontmatter_opener", 0);
        assert_eq!(front, literal("frontmatter_closer", 0));
        assert_eq!(front, literal("typed_metadata_opener", 0));
        self.literal("FRONTMATTER", front);
        self.literal("LINE_COMMENT", literal("comment_only", 0));
        self.character("QUOTE", literal("quote", 0));
        self.byte("DESCRIPTION", literal("description", 0));
        self.literal("TERM_CONTEXT", &format!("{} x\n", literal("term", 0)));
        let table = load(dir, "table-marks.json");
        let pipe = s(&table["cell_split"], "separator");
        assert_eq!(pipe, literal("table_row", 0));
        assert_eq!(pipe, literal("table_row", 2));
        assert_eq!(pipe, literal("continuation_row", 2));
        self.character("PIPE", pipe);
        let plus = char::from(ascii(literal("continuation_row", 0)));
        let _ = writeln!(self.chars, "pub const CONTINUATION: char = {plus:?};");
        let caption = literal("caption", 0);
        self.byte("CAPTION", caption);
        for (name, key, at, prefix) in [
            ("caption", "CAPTION_START", 1, caption),
            (
                "abbreviation_definition",
                "ABBR_SEPARATOR",
                3,
                literal("abbreviation_definition", 2),
            ),
        ] {
            let gap = &shape(name)["sequence"][at];
            assert_eq!(gap["part"], "space");
            let n = usize::try_from(gap["min"].as_u64().expect("marker gap")).expect("marker gap");
            let spelling = format!("{prefix}{}", " ".repeat(n));
            self.literal(key, &spelling);
            if name == "caption" {
                self.caption_start = spelling;
            }
        }
    }

    fn ordered(&mut self, dir: &Path) {
        let styles = load(dir, "ordered-styles.json");
        let dot = arr(&styles, "delimiters")
            .iter()
            .find(|r| r["name"] == "dot")
            .expect("dot delimiter");
        let dot = s(dot, "char");
        let paren = arr(&styles, "delimiters")
            .iter()
            .find(|r| r["name"] == "paren")
            .expect("parenthesis delimiter");
        let paren = s(paren, "char");
        self.literal("DOT", dot);
        self.character("DOT", dot);
        self.ordered_gaps(dir, dot, paren);
    }

    fn ordered_gaps(&mut self, dir: &Path, dot: &str, paren: &str) {
        let data = load(dir, "line-shapes.json");
        let ordered = arr(&data, "shapes")
            .iter()
            .find(|r| r["name"] == "ordered")
            .expect("ordered line");
        let options = arr(&ordered["sequence"][0], "options");
        let mut gaps = BTreeMap::new();
        for option in options {
            let parts = option.as_array().expect("ordered sequence");
            let [marker @ .., attrs, gap] = parts.as_slice() else {
                panic!("incomplete ordered marker")
            };
            assert_eq!(attrs["part"], "optional");
            assert_eq!(attrs["sequence"][0]["ref"], "brace_blocks");
            assert_eq!(gap["part"], "space");
            let n = usize::try_from(gap["min"].as_u64().expect("marker gap")).expect("marker gap");
            let form = match marker {
                [only] if only["part"] == "literal" && only["text"] == dot => {
                    OrderedMarker::BareDot
                }
                [digits, delim] if digits["part"] == "run" && delim["part"] == "run" => {
                    assert_eq!(arr(digits, "chars"), ["0-9"]);
                    let chars = arr(delim, "chars");
                    assert_eq!(chars.len(), 2);
                    let actual: BTreeSet<_> = chars
                        .iter()
                        .map(|c| c.as_str().expect("decimal delimiter"))
                        .collect();
                    assert_eq!(actual, BTreeSet::from([dot, paren]));
                    OrderedMarker::Decimal
                }
                [name, delim] if name["part"] == "ref" && delim["part"] == "literal" => {
                    OrderedMarker::letter(s(name, "ref"), s(delim, "text"), dot, paren)
                }
                _ => panic!("unsupported ordered marker {option}"),
            };
            assert!(gaps.insert(form, n).is_none(), "duplicate ordered marker");
        }
        self.emit_gaps(gaps);
    }

    fn emit_gaps(&mut self, mut gaps: BTreeMap<OrderedMarker, usize>) {
        assert_eq!(gaps.len(), 5, "incomplete ordered grammar");
        let upper = gaps
            .remove(&OrderedMarker::UpperDot)
            .expect("upper dot gap");
        let normal = *gaps.get(&OrderedMarker::Decimal).expect("decimal gap");
        assert!(
            gaps.values().all(|&gap| gap == normal),
            "distinct marker gaps need separate dispatch"
        );
        self.literal("UPPER_GAP", &" ".repeat(upper));
        self.literal("MARKER_GAP", &" ".repeat(normal));
    }

    fn hyphens(&mut self, dir: &Path) {
        let table = load(
            &dir.join("../spec-conformance"),
            "writer-escape-tables.json",
        );
        let kind = arr(&table, "opener_kinds")
            .iter()
            .find(|r| r["name"] == "hyphen_run")
            .expect("hyphen run");
        let [row] = arr(kind, "predicates") else {
            panic!("expected one hyphen run predicate")
        };
        let smart = load(dir, "smart-punctuation.json");
        let mark = s(row, "escape_target");
        let prefix = s(row, "opener");
        let offset = row["escape_offset"].as_u64().expect("hyphen escape offset");
        assert_eq!(row["value"], smart["hyphen_run"]["min"]);
        assert_eq!(row["value"], prefix.len());
        assert_eq!(prefix, mark.repeat(prefix.len()));
        // The neighboring-node repair joins one hyphen across a boundary.
        assert_eq!(prefix.len(), 2);
        assert_eq!(
            offset,
            u64::try_from(prefix.len() - 1).expect("last hyphen")
        );
        let attributes = load(dir, "attribute-block.json");
        self.literal(
            "BRACED_DASH",
            &format!("{}{mark}", s(&attributes["block"], "opener")),
        );
        self.character("HYPHEN", mark);
        self.literal("HYPHEN_RUN", prefix);
        let _ = writeln!(self.code, "pub const HYPHEN_OFFSET: usize = {offset};");
    }

    fn attributes(&mut self, dir: &Path) {
        let data = load(dir, "attribute-block.json");
        self.character("LBRACE", s(&data["block"], "opener"));
        self.character("RBRACE", s(&data["block"], "closer"));
        for part in arr(&data, "parts") {
            match s(part, "name") {
                "class" => self.byte("CLASS", s(part, "sigil")),
                "id" => self.byte("ID", s(part, "sigil")),
                "key_value" => self.byte("ASSIGN", s(part, "separator")),
                _ => {}
            }
        }
        for row in arr(&data, "shapes") {
            let spec = &row["shape"];
            let members = |key| {
                arr(spec, key)
                    .iter()
                    .map(|v| v.as_str().expect("character").to_owned())
            };
            match s(row, "name") {
                "name" => self.class("NAME", members("chars")),
                "key" => self.class("KEY_START", members("first")),
                "unquoted_value" => self.class("UNQUOTED_EXCLUDED", members("excluded")),
                "quoted_value" => self.class(
                    "QUOTES",
                    arr(row, "quotes")
                        .iter()
                        .map(|v| v.as_str().expect("quote").to_owned()),
                ),
                _ => {}
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum OrderedMarker {
    BareDot,
    Decimal,
    LetterParen,
    UpperDot,
    LowerDot,
}

impl OrderedMarker {
    fn letter(name: &str, delimiter: &str, dot: &str, paren: &str) -> Self {
        match name {
            "letter_or_roman_number" if delimiter == paren => Self::LetterParen,
            "letter_or_roman_number_uppercase" if delimiter == dot => Self::UpperDot,
            "letter_or_roman_number_lowercase" if delimiter == dot => Self::LowerDot,
            _ => panic!("unsupported ordered marker {name} with {delimiter}"),
        }
    }
}

fn ascii(value: &str) -> u8 {
    match value.as_bytes() {
        &[b] if b.is_ascii() => b,
        _ => panic!("expected one ASCII mark, got {value:?}"),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Flanks {
    before: Condition,
    after: Condition,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Condition {
    NotWord,
    NotWhitespace,
}

impl Condition {
    fn parse(rule: &str) -> Self {
        match rule {
            "not_word_character" => Self::NotWord,
            "not_whitespace" => Self::NotWhitespace,
            _ => panic!("unsupported delimiter flank {rule:?}"),
        }
    }

    fn test(self, side: &str) -> String {
        match self {
            Self::NotWord => format!("!{side}.is_some_and(crate::chars::is_word)"),
            Self::NotWhitespace => {
                format!("{side}.is_some_and(|c| !crate::chars::is_flank_space(c))")
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Comment {
    Braced,
    Editorial,
}

impl Comment {
    fn name(self) -> &'static str {
        match self {
            Self::Braced => "braced_comment",
            Self::Editorial => "editorial_comment",
        }
    }
}
