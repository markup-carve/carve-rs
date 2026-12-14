//! C2-M-121: opt-in classes for an effective HTML text alignment.
use crate::api::Error;
use serde_json::Value;

/// Caller-supplied classes for HTML text alignment (C2-M-121).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlignmentClasses {
    /// Class for left alignment.
    pub left: Option<String>,
    /// Class for center alignment.
    pub center: Option<String>,
    /// Class for right alignment.
    pub right: Option<String>,
}

impl AlignmentClasses {
    /// Whether no alignment has a mapped class.
    pub fn is_empty(&self) -> bool {
        self.left.is_none() && self.center.is_none() && self.right.is_none()
    }

    /// Refuses a class that the HTML import option cannot spell.
    pub(crate) fn validate(&self) -> Result<(), Error> {
        for (alignment, name) in [
            ("left", &self.left),
            ("center", &self.center),
            ("right", &self.right),
        ] {
            if name.as_deref().is_some_and(|name| !valid_name(name)) {
                return Err(Error::option(
                    "alignmentClasses",
                    format!("invalid entry {alignment}"),
                ));
            }
        }
        Ok(())
    }

    pub(crate) fn from_json(value: &Value) -> Result<Self, Error> {
        let map = value
            .as_object()
            .ok_or_else(|| Error::option("alignmentClasses", "not a map"))?;
        let mut out = Self::default();
        for (alignment, value) in map {
            let name = value
                .as_str()
                .filter(|name| valid_name(name))
                .ok_or_else(|| {
                    Error::option("alignmentClasses", format!("invalid entry {alignment}"))
                })?;
            match alignment.as_str() {
                "left" => out.left = Some(name.to_string()),
                "center" => out.center = Some(name.to_string()),
                "right" => out.right = Some(name.to_string()),
                _ => {
                    return Err(Error::option(
                        "alignmentClasses",
                        format!("invalid entry {alignment}"),
                    ));
                }
            }
        }
        Ok(out)
    }

    fn get(&self, alignment: &str) -> Option<&str> {
        match alignment {
            "left" => self.left.as_deref(),
            "center" => self.center.as_deref(),
            "right" => self.right.as_deref(),
            _ => None,
        }
    }

    pub(crate) fn mapped(&self, style: Option<&str>, align: Option<&str>) -> Option<Mapping> {
        let declarations = style.map(declarations).unwrap_or_default();
        let alignments: Vec<_> = declarations
            .iter()
            .filter(|d| d.name == "text-align")
            .collect();
        let effective = alignments
            .iter()
            .rev()
            .find(|d| d.important)
            .or_else(|| alignments.last());
        let value = effective
            .map(|d| d.value.as_str())
            .or_else(|| if alignments.is_empty() { align } else { None })?;
        let class_name = self.get(&value.to_ascii_lowercase())?.to_string();
        let from_style = !alignments.is_empty();
        let rest_style = from_style.then(|| {
            declarations
                .iter()
                .filter(|d| d.name != "text-align")
                .map(|d| d.text.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        });
        Some(Mapping {
            class_name,
            rest_style,
            from_style,
        })
    }
}

pub(crate) struct Mapping {
    pub class_name: String,
    pub rest_style: Option<String>,
    pub from_style: bool,
}

struct Declaration {
    name: String,
    value: String,
    important: bool,
    text: String,
}

fn declarations(style: &str) -> Vec<Declaration> {
    style
        .split(';')
        .filter_map(|part| {
            let text = part.trim_matches(|c: char| c.is_ascii_whitespace());
            if text.is_empty() {
                return None;
            }
            let (name, raw) = text.split_once(':').unwrap_or(("", ""));
            let raw = raw.trim_matches(|c: char| c.is_ascii_whitespace());
            let lower = raw.to_ascii_lowercase();
            let mark = lower.rfind('!').filter(|&at| {
                lower[at + 1..].trim_matches(|c: char| c.is_ascii_whitespace()) == "important"
            });
            let value = raw
                .get(..mark.unwrap_or(raw.len()))
                .unwrap_or(raw)
                .trim_matches(|c: char| c.is_ascii_whitespace())
                .to_ascii_lowercase();
            Some(Declaration {
                name: name
                    .trim_matches(|c: char| c.is_ascii_whitespace())
                    .to_ascii_lowercase(),
                value,
                important: mark.is_some(),
                text: text.to_string(),
            })
        })
        .collect()
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
