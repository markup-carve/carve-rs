impl<'a> Eval<'_, 'a> {
    fn text(&self, value: &Val<'a>) -> Cow<'a, str> {
        match value {
            Val::Str(s) => s.clone(),
            Val::Num(n) => Cow::Owned(n.to_string()),
            Val::Bool(b) => Cow::Borrowed(if *b { "true" } else { "false" }),
            Val::Id(id) => Cow::Borrowed(self.records.id_text(*id)),
            _ => Cow::Borrowed(""),
        }
    }

    /// The text of a value that is a string in the model: a text or a leaf id.
    fn str_of<'v>(&self, value: &'v Val<'a>) -> Option<&'v str> {
        match value {
            Val::Str(s) => Some(s),
            Val::Id(id) => Some(self.records.id_text(*id)),
            _ => None,
        }
    }

    fn number(&self, value: &Val<'a>) -> i64 {
        match value {
            Val::Num(n) => *n,
            Val::Bool(b) => i64::from(*b),
            Val::Str(s) => s.parse().unwrap_or(0),
            Val::Id(id) => self.records.id_text(*id).parse().unwrap_or(0),
            _ => 0,
        }
    }

    fn same(&self, left: &Val<'a>, right: &Val<'a>) -> bool {
        match (left, right) {
            (Val::Null, Val::Null) => true,
            (Val::Bool(a), Val::Bool(b)) => a == b,
            (Val::Num(a), Val::Num(b)) => a == b,
            (Val::Str(a), Val::Str(b)) => a == b,
            (Val::Id(id), Val::Str(s)) | (Val::Str(s), Val::Id(id)) => {
                self.records.id_text(*id) == s.as_ref()
            }
            (Val::Line(a), Val::Line(b)) | (Val::Colon(a), Val::Colon(b)) => a == b,
            (Val::Owner(a), Val::Owner(b)) | (Val::Id(a), Val::Id(b)) => a == b,
            _ => false,
        }
    }

    fn resolve(&self, path: &[Seg]) -> Val<'a> {
        let mut found = match path.first() {
            Some(Seg::Item) => self.item.clone().unwrap_or(Val::Null),
            Some(Seg::Field(name)) => self.records.subject_field(&self.subject, *name),
            _ => Val::Null,
        };
        for seg in path.iter().skip(1) {
            if found.is_null() {
                break;
            }
            found = self.records.step(&found, seg);
        }
        found
    }

    fn key_of(&self, value: &Val<'a>) -> LookupKey {
        match value {
            Val::Id(id) => LookupKey::Str(self.records.id_text(*id).to_owned()),
            _ => LookupKey::of(value),
        }
    }
}

/// A key of a lookup, owned so the index outlives the values it was built from.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum LookupKey {
    Null,
    Bool(bool),
    Num(i64),
    Str(String),
}

impl LookupKey {
    fn of(value: &Val<'_>) -> Self {
        match value {
            Val::Bool(b) => Self::Bool(*b),
            Val::Num(n) => Self::Num(*n),
            Val::Str(text) => Self::Str(text.to_string()),
            _ => Self::Null,
        }
    }
}

/// The index of one lookup for one call: the starts and records per key, and for `before` those of
/// every record, each in document order.
#[derive(Default, Debug)]
pub(super) struct LookupIndex {
    pub keys: std::collections::HashMap<LookupKey, Vec<(usize, u32)>>,
}

/// The index site of a lookup: one per kind of records, types and key, numbered as the model compiles.
/// A key that reads anything but its `item` is the rule's own, so it gets a site of its own.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = text.get(at + 1..at + 3)?;
            out.push(
                u8::from_str_radix(hex, 16)
                    .ok()
                    .filter(|_| hex.bytes().all(|b| b.is_ascii_hexdigit()))?,
            );
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn resolve_from<'a>(records: &Records<'a>, mut found: Val<'a>, path: &[Seg]) -> Val<'a> {
    for seg in path {
        if found.is_null() {
            break;
        }
        found = records.step(&found, seg);
    }
    found
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::{STRIP_QUOTES, pattern, strip_quotes};
    use regex::Regex;
    use serde_json::Value;

    fn capture_groups(re: &Regex) -> Vec<(String, usize)> {
        re.capture_names()
            .enumerate()
            .filter_map(|(index, name)| name.map(|name| (name.to_owned(), index)))
            .collect()
    }

    fn owned(groups: &[(&str, usize)]) -> Vec<(String, usize)> {
        groups
            .iter()
            .map(|&(name, index)| (name.to_owned(), index))
            .collect()
    }

    #[test]
    fn every_pinned_pattern_builds_with_the_groups_its_parse_names() {
        fn walk<'a>(value: &'a Value, out: &mut Vec<(&'a str, &'a str)>) {
            match value {
                Value::Object(map) => {
                    for (key, item) in map {
                        if key == "matches"
                            && let Some(text) = item.get(1).and_then(Value::as_str)
                        {
                            out.push((text, item.get(2).and_then(Value::as_str).unwrap_or("")));
                        }
                        walk(item, out);
                    }
                }
                Value::Array(items) => items.iter().for_each(|item| walk(item, out)),
                _ => {}
            }
        }
        let model: Value =
            serde_json::from_str(include_str!("../../../spec-data/lint-model.json")).expect("model");
        let mut found = Vec::new();
        walk(&model, &mut found);
        assert!(found.len() > 100, "{}", found.len());
        for (text, flags) in found {
            let compiled = pattern(text, flags).expect(text);
            let built = regex::RegexBuilder::new(&text.replace("(?<", "(?P<"))
                .case_insensitive(flags.contains('i'))
                .build()
                .expect(text);
            assert_eq!(compiled.re.as_str(), built.as_str());
            assert_eq!(owned(&compiled.groups), capture_groups(&built), "{text}");
            for (re, groups) in compiled.branches.iter().flatten() {
                assert_eq!(owned(groups), capture_groups(re), "{text}");
            }
        }
    }

    #[test]
    fn branches_give_the_groups_the_whole_pattern_gives() {
        let text = r"(?<link>\[[^\]\n]+\][ \t]+\((?<dest>[^)\n]*)\))|\[[^\]\n]+\][ \t]+\([^)\n]*|\[[^\]\n]*";
        let compiled = pattern(text, "").expect("pattern");
        let branches = compiled.branches.as_ref().expect("branches");
        let parts = ["[", "]", "a", " ", "(", ")", "\t", "[a] ("];
        let mut inputs = vec![String::new()];
        for _ in 0..5 {
            inputs = inputs
                .iter()
                .flat_map(|head| parts.iter().map(move |part| format!("{head}{part}")))
                .collect();
        }
        for input in &inputs {
            let whole: Vec<Vec<Option<(usize, usize)>>> = compiled
                .re
                .captures_iter(input)
                .map(|caps| {
                    compiled
                        .groups
                        .iter()
                        .map(|&(_, index)| caps.get(index).map(|m| (m.start(), m.end())))
                        .collect()
                })
                .collect();
            let split: Vec<Vec<Option<(usize, usize)>>> = compiled
                .re
                .find_iter(input)
                .map(|found| {
                    let span = found.as_str();
                    let (re, groups) = branches
                        .iter()
                        .find(|(re, _)| re.is_match(span))
                        .expect("a branch");
                    let caps = re.captures(span);
                    compiled
                        .groups
                        .iter()
                        .map(|&(name, _)| {
                            let index = groups.iter().find(|(own, _)| *own == name)?.1;
                            let group = caps.as_ref()?.get(index)?;
                            Some((found.start() + group.start(), found.start() + group.end()))
                        })
                        .collect()
                })
                .collect();
            assert_eq!(whole, split, "{input:?}");
        }
        assert_eq!(inputs.len(), 32_768);
    }

    #[test]
    fn strip_quotes_reads_the_group_the_regex_reads() {
        let re = pattern(STRIP_QUOTES, "").expect("pattern").re;
        let parts = [
            "", " ", "\t", ">", "> ", ">\t", ":", "a", " >", "x ", "\u{e9}", "\0",
        ];
        let mut checked = 0;
        for a in parts {
            for b in parts {
                for c in parts {
                    for d in parts {
                        let text = format!("{a}{b}{c}{d}");
                        let found = re.captures(&text).and_then(|caps| caps.get(1));
                        let expected = found.map(|group| (group.start(), group.end()));
                        assert_eq!(Some(strip_quotes(&text)), expected, "{text:?}");
                        checked += 1;
                    }
                }
            }
        }
        assert_eq!(checked, 12 * 12 * 12 * 12);
    }
}
