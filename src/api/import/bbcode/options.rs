//! The options a `BBCode` import refuses and the list spacing it fixes in the imported tree.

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

/// `BBCode` has no loose list: 0.1 wrote every list tight (carve-js `finishBbcode`).
pub(super) fn tighten_lists(value: &mut crate::import::value::Value) {
    use crate::import::value::Value;
    match value {
        Value::Array(items) => items.iter_mut().for_each(tighten_lists),
        Value::Object(object) => {
            if object.get("type").and_then(Value::as_str) == Some("list") {
                object.insert("spacing".into(), "tight".into());
            }
            object.values_mut().for_each(tighten_lists);
        }
        _ => {}
    }
}
