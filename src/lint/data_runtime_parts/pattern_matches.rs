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

impl Pattern {
    /// Before the first angle the tag pattern can only consume [^<],
    /// one character at a time. Start captures at that angle so a long
    /// prefix (including masked code) never enters the capture engine.
    pub fn capture_input<'a>(&self, text: &'a str) -> (usize, &'a str) {
        if self.groups.as_slice() == [("tag", 1)]
            && self.re.text.starts_with("^(?:[^<]|(?:<<)*")
            && self.re.text.contains(")*?<*(?P<tag><")
            && let Some(start) = text.find('<')
        {
            return (start, &text[start..]);
        }
        (0, text)
    }

    /// Calls `found` with the named group spans of each match in `text`. A group that is the whole
    /// pattern takes the match span, so the capture engine does not run over long matches.
    pub fn each_match(&self, text: &str, mut found: impl FnMut(&[(&'static str, usize, usize)])) {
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
