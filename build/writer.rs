//! Compile parser character classes and node spellings for writer probes.
use super::{arr, camel, load, s};
use std::fmt::Write as _;
use std::path::Path;

pub(super) fn generate(dir: &Path) -> String {
    let mut grammar = Grammar::default();
    grammar.delimiters(dir);
    grammar.braces(dir);
    grammar.attributes(dir);
    grammar.finish()
}

/// Characters are needed both in byte scans and at Unicode text boundaries.
#[derive(Default)]
struct Grammar {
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
            let rules = (&row["can_open"], &row["can_close"], &row["fails_when"]);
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
        let (open, close, fails) = flanks.expect("missing bare delimiters");
        assert_eq!(fails[0], "own_mark_between_two_word_characters_inside");
        for (name, rule) in [("can_open", open), ("can_close", close)] {
            let left = flank("before", s(rule, "before"));
            let right = flank("after", s(rule, "after"));
            let _ = writeln!(
                self.code,
                "pub fn {name}(before: Option<char>, after: Option<char>) -> bool {{ {left} && {right} }}"
            );
        }
    }

    fn braces(&mut self, dir: &Path) {
        let braces = load(dir, "inline-braces.json");
        let comments = arr(&braces, "order")
            .iter()
            .filter(|r| r.get("closer").is_some());
        let mut marks = Vec::new();
        for row in comments {
            let opener = s(row, "opener");
            let mark = opener.strip_prefix('{').expect("comment brace");
            assert_eq!(s(row, "closer"), format!("{mark}}}"));
            marks.push(mark.to_owned());
            if row["name"] == "braced_comment" {
                self.literal("COMMENT_OPEN", opener);
                self.literal("COMMENT_CLOSE", s(row, "closer"));
            }
        }
        self.class("COMMENT_MARKS", marks.into_iter());
        let contexts = load(dir, "escape-contexts.json");
        let include = arr(&contexts, "contexts")
            .iter()
            .find(|r| r["name"] == "include_braces")
            .expect("include braces");
        self.literal(
            "INCLUDE_OPEN",
            include["triggers"][0].as_str().expect("include opener"),
        );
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

fn ascii(value: &str) -> u8 {
    match value.as_bytes() {
        &[b] if b.is_ascii() => b,
        _ => panic!("expected one ASCII mark, got {value:?}"),
    }
}

fn flank(side: &str, rule: &str) -> String {
    match rule {
        "not_word_character" => format!("!{side}.is_some_and(crate::chars::is_word)"),
        "not_whitespace" => format!("{side}.is_some_and(|c| !crate::chars::is_flank_space(c))"),
        _ => panic!("unsupported delimiter flank {rule:?}"),
    }
}
