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
