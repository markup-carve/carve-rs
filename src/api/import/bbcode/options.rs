//! The options a `BBCode` import refuses and the HTML provenance it strips from the imported tree.

use super::super::{ImportAdapter, ImportOptions, LossOptions};
use crate::api::Error;

/// The options a `BBCode` import refuses before it reads the input (C2-H-204, C2-T-076).
pub(super) fn check_options(opts: &ImportOptions, limits: &LossOptions) -> Result<(), Error> {
    crate::api::options::check_loss_codes(&limits.allow_losses)?;
    if opts.raw_html {
        return Err(Error::option("rawHtml", "HTML only"));
    }
    if opts.adapter != ImportAdapter::Generic {
        return Err(Error::option("adapter", "HTML only"));
    }
    if opts.list_table {
        return Err(Error::option("listTable", "HTML only"));
    }
    if opts.math {
        return Err(Error::option("math", "Markdown or GFM only"));
    }
    if !opts.labels.is_empty() {
        return Err(Error::option("labels", "HTML only"));
    }
    Ok(())
}

pub(super) fn strip_html_provenance(value: &mut crate::import::value::Value) -> bool {
    use crate::import::value::Value;
    match value {
        Value::Array(items) => {
            let mut styled = false;
            for item in items {
                styled |= strip_html_provenance(item);
            }
            styled
        }
        Value::Object(object) => {
            let mut styled = false;
            // BBCode has no loose list: 0.1 wrote every list tight (carve-js `finishBbcode`).
            if object.get("type").and_then(Value::as_str) == Some("list") {
                object.insert("spacing".into(), "tight".into());
            }
            if let Some(data) = object.get_mut("data").and_then(Value::as_object_mut) {
                data.remove("carve.source");
                styled = data.contains_key("carve.style");
                if data.len() == 0 {
                    object.remove("data");
                }
            }
            for child in object.values_mut() {
                styled |= strip_html_provenance(child);
            }
            styled
        }
        _ => false,
    }
}
