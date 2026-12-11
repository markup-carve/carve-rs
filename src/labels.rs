//! `labels` (C2-H-125): the strings the engine writes itself.

use crate::tables;
use std::collections::BTreeMap;

/// `labels` (C2-H-125): the fifteen core strings, each with its English
/// default, and the labels of extensions under their qualified name.
///
/// ```
/// use carve::api::{Labels, RenderOptions};
///
/// let mut opts = RenderOptions::default();
/// opts.labels.endnotes = "Notes".into();
/// opts.labels.set("carve.spoilerBlock", "Hidden")?;
/// assert_eq!(opts.labels.get("endnotes"), Some("Notes"));
/// # Ok::<(), carve::api::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Labels {
    /// `footnoteBacklink`.
    pub footnote_backlink: String,
    /// `indexBackref`, written only by extensions.
    pub index_backref: String,
    /// `tabsGroup`, written only by extensions.
    pub tabs_group: String,
    /// `codeGroup`, written only by extensions.
    pub code_group: String,
    /// `endnotes`.
    pub endnotes: String,
    /// `tocNav`, written only by extensions.
    pub toc_nav: String,
    /// `task`.
    pub task: String,
    /// `admonitionNote`.
    pub admonition_note: String,
    /// `admonitionTip`.
    pub admonition_tip: String,
    /// `admonitionWarning`.
    pub admonition_warning: String,
    /// `admonitionDanger`.
    pub admonition_danger: String,
    /// `admonitionInfo`.
    pub admonition_info: String,
    /// `admonitionSuccess`.
    pub admonition_success: String,
    /// `admonitionExample`.
    pub admonition_example: String,
    /// `admonitionQuote`.
    pub admonition_quote: String,
    /// The labels of extensions by qualified key, such as `carve.spoilerBlock`.
    /// A key without a `.` is refused by [`Labels::set`] and by the render.
    pub extensions: BTreeMap<String, String>,
}

impl Default for Labels {
    fn default() -> Self {
        let mut labels = Self::empty();
        for (key, text) in tables::DEFAULT_LABELS {
            if let Some(slot) = labels.core_mut(key) {
                *slot = (*text).to_string();
            }
        }
        labels
    }
}

impl Labels {
    /// Empty labels for parse-only options, which never render a tree.
    pub(crate) fn empty() -> Self {
        Self {
            footnote_backlink: String::new(),
            index_backref: String::new(),
            tabs_group: String::new(),
            code_group: String::new(),
            endnotes: String::new(),
            toc_nav: String::new(),
            task: String::new(),
            admonition_note: String::new(),
            admonition_tip: String::new(),
            admonition_warning: String::new(),
            admonition_danger: String::new(),
            admonition_info: String::new(),
            admonition_success: String::new(),
            admonition_example: String::new(),
            admonition_quote: String::new(),
            extensions: BTreeMap::new(),
        }
    }
    /// The string of a core key (`endnotes`) or a qualified extension key
    /// (`carve.spoilerBlock`); `None` for an extension key not given.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        match self.core(key) {
            Some(text) => Some(text),
            None => self.extensions.get(key).map(String::as_str),
        }
    }

    /// Sets a core key or a qualified extension key.
    ///
    /// # Errors
    ///
    /// [`crate::api::Error::Option`] naming `labels` for a key that is no core
    /// key and has no `.`.
    pub fn set(&mut self, key: &str, text: impl Into<String>) -> Result<(), crate::api::Error> {
        if let Some(slot) = self.core_mut(key) {
            *slot = text.into();
        } else if key.contains('.') {
            self.extensions.insert(key.to_string(), text.into());
        } else {
            return Err(unknown(key));
        }
        Ok(())
    }

    /// C2-H-125: an extension key without a namespace is refused.
    pub(crate) fn check(&self) -> Result<(), crate::api::Error> {
        match self.extensions.keys().find(|key| !key.contains('.')) {
            Some(key) => Err(unknown(key)),
            None => Ok(()),
        }
    }

    fn core(&self, key: &str) -> Option<&str> {
        let text = match key {
            "footnoteBacklink" => &self.footnote_backlink,
            "indexBackref" => &self.index_backref,
            "tabsGroup" => &self.tabs_group,
            "codeGroup" => &self.code_group,
            "endnotes" => &self.endnotes,
            "tocNav" => &self.toc_nav,
            "task" => &self.task,
            _ => return self.admonition(key),
        };
        Some(text)
    }

    fn admonition(&self, key: &str) -> Option<&str> {
        let text = match key {
            "admonitionNote" => &self.admonition_note,
            "admonitionTip" => &self.admonition_tip,
            "admonitionWarning" => &self.admonition_warning,
            "admonitionDanger" => &self.admonition_danger,
            "admonitionInfo" => &self.admonition_info,
            "admonitionSuccess" => &self.admonition_success,
            "admonitionExample" => &self.admonition_example,
            "admonitionQuote" => &self.admonition_quote,
            _ => return None,
        };
        Some(text)
    }

    fn core_mut(&mut self, key: &str) -> Option<&mut String> {
        let slot = match key {
            "footnoteBacklink" => &mut self.footnote_backlink,
            "indexBackref" => &mut self.index_backref,
            "tabsGroup" => &mut self.tabs_group,
            "codeGroup" => &mut self.code_group,
            "endnotes" => &mut self.endnotes,
            "tocNav" => &mut self.toc_nav,
            "task" => &mut self.task,
            _ => return self.admonition_mut(key),
        };
        Some(slot)
    }

    fn admonition_mut(&mut self, key: &str) -> Option<&mut String> {
        let slot = match key {
            "admonitionNote" => &mut self.admonition_note,
            "admonitionTip" => &mut self.admonition_tip,
            "admonitionWarning" => &mut self.admonition_warning,
            "admonitionDanger" => &mut self.admonition_danger,
            "admonitionInfo" => &mut self.admonition_info,
            "admonitionSuccess" => &mut self.admonition_success,
            "admonitionExample" => &mut self.admonition_example,
            "admonitionQuote" => &mut self.admonition_quote,
            _ => return None,
        };
        Some(slot)
    }
}

fn unknown(key: &str) -> crate::api::Error {
    crate::api::Error::option("labels", format!("unknown label key {key}"))
}
