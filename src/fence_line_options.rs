//! Recognized foreign code fence line options shared by fix and import.

/// The attributes spelled by one complete, recognized option suffix.
#[derive(Clone, Debug)]
pub(crate) struct LineOptions {
    pub(crate) highlight: Option<String>,
    pub(crate) line_numbers: bool,
    pub(crate) start: Option<String>,
}

impl LineOptions {
    pub(crate) fn parse(words: &str) -> Option<Self> {
        let mut result = Self {
            highlight: None,
            line_numbers: false,
            start: None,
        };
        let mut seen = false;
        for word in words.split_ascii_whitespace() {
            seen = true;
            if let Some(inner) = word.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
                if result.highlight.is_some() || !valid_ranges(inner) {
                    return None;
                }
                result.highlight = Some(inner.to_string());
            } else if word == "showLineNumbers" || word == ":line-numbers" {
                if result.line_numbers {
                    return None;
                }
                result.line_numbers = true;
            } else {
                let start = number_start(word)?;
                if result.line_numbers {
                    return None;
                }
                result.line_numbers = true;
                result.start = Some(start.to_string());
            }
        }
        seen.then_some(result)
    }

    pub(crate) fn from_info(info: &str) -> Option<(&str, Self)> {
        let (first, rest) = info
            .trim()
            .split_once(char::is_whitespace)
            .unwrap_or((info.trim(), ""));
        let glued_at = first.find(['{', ':']).unwrap_or(first.len());
        let (lang, glued) = first.split_at(glued_at);
        if lang.is_empty() {
            return None;
        }
        let words = if glued.is_empty() {
            rest.to_string()
        } else {
            format!("{glued} {rest}")
        };
        Self::parse(&words).map(|options| (lang, options))
    }

    #[cfg(feature = "fs")]
    pub(crate) fn attributes(&self, existing: &crate::ast::owned::Attrs) -> Vec<String> {
        let mut parts = Vec::new();
        if self.line_numbers && !existing.classes.iter().any(|name| name == "line-numbers") {
            parts.push(".line-numbers".into());
        }
        if let Some(highlight) = &self.highlight
            && !existing
                .key_values
                .iter()
                .any(|(name, _)| name == "data-highlight")
        {
            parts.push(format!("data-highlight={highlight}"));
        }
        if let Some(start) = &self.start
            && !existing
                .key_values
                .iter()
                .any(|(name, _)| name == "data-line-start")
        {
            parts.push(format!("data-line-start={start}"));
        }
        parts
    }
}

fn positive(value: &str) -> bool {
    !value.is_empty() && !value.starts_with('0') && value.bytes().all(|b| b.is_ascii_digit())
}

fn valid_ranges(value: &str) -> bool {
    value.split(',').all(|part| {
        if let Some((start, end)) = part.split_once('-') {
            positive(start)
                && positive(end)
                && (start.len() < end.len() || start.len() == end.len() && start <= end)
        } else {
            positive(part)
        }
    })
}

fn number_start(word: &str) -> Option<&str> {
    let value = word
        .strip_prefix("showLineNumbers=")
        .or_else(|| word.strip_prefix(":line-numbers="))
        .or_else(|| {
            word.strip_prefix("showLineNumbers{")
                .and_then(|s| s.strip_suffix('}'))
        })?;
    positive(value).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::LineOptions;

    #[test]
    fn thousand_variants_are_recognized() {
        let mut count = 0;
        for lang in ["js", "php", "rust", "ts", "python"] {
            for range in ["{1}", "{1,3}", "{1-3}", "{1,3-5}", "{2-8}"] {
                for start in [
                    "showLineNumbers",
                    "showLineNumbers=42",
                    "showLineNumbers{42}",
                    ":line-numbers",
                    ":line-numbers=42",
                ] {
                    for prefix in ["", "> ", "> > ", "  "] {
                        for existing in [false, true] {
                            let info = format!("{lang} {range} {start}");
                            let parsed = LineOptions::from_info(&info);
                            assert!(parsed.is_some(), "unrecognized {info}");
                            let Some((_, options)) = parsed else { continue };
                            let mut attrs = crate::ast::owned::Attrs::default();
                            if existing {
                                attrs.key_values.push(("data-highlight".into(), "9".into()));
                            }
                            assert!(!options.attributes(&attrs).is_empty(), "{prefix}{info}");
                            count += 1;
                        }
                    }
                }
            }
        }
        assert_eq!(count, 1000);
        assert!(LineOptions::parse("{9999999999999999999999-9999999999999999999998}").is_none());
    }
}
