// Included by `data_runtime.rs`.

/// The name of the only named group of a pattern when that group is the whole pattern.
fn whole_group(
    hir: &regex_syntax::hir::Hir,
    groups: &[(&'static str, usize)],
) -> Option<&'static str> {
    let regex_syntax::hir::HirKind::Capture(capture) = hir.kind() else {
        return None;
    };
    match groups {
        [(name, index)] if *index == capture.index as usize => Some(*name),
        _ => None,
    }
}

fn pattern_edges(hir: &regex_syntax::hir::Hir) -> Option<Box<Edges>> {
    let mut edges = Box::<Edges>::default();
    let all = match hir.kind() {
        regex_syntax::hir::HirKind::Alternation(items) => {
            items.iter().all(|item| edges.branch(item))
        }
        // One branch: worth it only for a literal longer than the first or last byte.
        _ => {
            edges.branch(hir)
                && edges
                    .prefixes
                    .iter()
                    .chain(&edges.suffixes)
                    .any(|lit| lit.len() > 1)
        }
    };
    all.then_some(edges)
}

#[derive(Debug)]
enum CaptureStart {
    Full,
    First(char),
}

impl CaptureStart {
    // At the start of an anchored pattern a repeated choice can skip
    // everything up to one ASCII character when every other branch
    // and the suffix require it. No capture or context assertion may
    // observe the skipped prefix.
    fn compile(hir: &regex_syntax::hir::Hir) -> Self {
        Self::required_start(hir).map_or(Self::Full, Self::First)
    }

    fn required_start(hir: &regex_syntax::hir::Hir) -> Option<char> {
        use regex_syntax::hir::{Class, HirKind, Look};
        let HirKind::Concat(parts) = hir.kind() else {
            return None;
        };
        let [anchor, prefix, rest @ ..] = parts.as_slice() else {
            return None;
        };
        let HirKind::Repetition(rep) = prefix.kind() else {
            return None;
        };
        if !matches!(anchor.kind(), HirKind::Look(Look::Start))
            || rep.min != 0
            || rep.max.is_some()
            || prefix.properties().explicit_captures_len() != 0
        {
            return None;
        }
        let HirKind::Alternation(choices) = rep.sub.kind() else {
            return None;
        };
        let (other, branches) = choices.split_first()?;
        let HirKind::Class(Class::Unicode(set)) = other.kind() else {
            return None;
        };
        let mut excluded = set.clone();
        excluded.negate();
        let [gap] = excluded.ranges() else {
            return None;
        };
        let c = gap.start();
        if c != gap.end() || !c.is_ascii() {
            return None;
        }
        let requires = |parts: &[regex_syntax::hir::Hir]| Self::requires(parts, c);
        (requires(rest)
            && branches
                .iter()
                .all(|branch| requires(std::slice::from_ref(branch))))
        .then_some(c)
    }

    fn requires(parts: &[regex_syntax::hir::Hir], c: char) -> bool {
        use regex_syntax::hir::Look;
        if !parts
            .iter()
            .all(|p| p.properties().look_set().remove(Look::End).is_empty())
        {
            return false;
        }
        let mut first = [false; 256];
        let nullable = parts.iter().all(|p| first_bytes(p, &mut first));
        let required = std::mem::take(&mut first[c as usize]);
        !nullable && required && !first.contains(&true)
    }
}

impl Pattern {
    pub fn capture_input<'a>(&self, text: &'a str) -> (usize, &'a str) {
        let start = match self.capture_start {
            CaptureStart::Full => 0,
            CaptureStart::First(c) => text.find(c).unwrap_or(text.len()),
        };
        (start, &text[start..])
    }

    /// Calls `found` with the named group spans of each match in `text`. A group that is the whole
    /// pattern takes the match span, so the capture engine does not run over long matches.
    pub fn each_match(&self, text: &str, mut found: impl FnMut(&[(&'static str, usize, usize)])) {
        // ECMAScript whitespace includes U+FEFF. Match it as a space of
        // equal UTF-8 width so the spans still address the original text.
        let adjusted;
        let text = if self.re.text.contains(r"\s") && text.contains('\u{feff}') {
            adjusted = text.replace('\u{feff}', "\u{2000}");
            &adjusted
        } else {
            text
        };
        let mut spans = Vec::with_capacity(self.groups.len());
        if let Some(name) = self.whole {
            for hit in self.re.find_iter(text) {
                found(&[(name, hit.start(), hit.end())]);
            }
            return;
        }
        for hit in self.re.captures_iter(text) {
            spans.clear();
            spans.extend(self.groups.iter().filter_map(|&(name, index)| {
                hit.get(index).map(|span| (name, span.start(), span.end()))
            }));
            found(&spans);
        }
    }
}
