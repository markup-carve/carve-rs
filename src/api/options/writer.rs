//! Target-specific settings for the JSON writer and table preservation calls.

use super::{CallOptions, Error, Value, from_json, from_json_in, option_rows};
use crate::api::PreservationTarget;

/// A JSON writer must accept the same settings as its typed target. Check
/// membership before decoding so even an explicit default of another
/// target is refused. Leave unknown names to the catalog reader.
pub(crate) fn writer_from_json(
    call: &str,
    target: Option<PreservationTarget>,
    value: Option<&Value>,
) -> Result<CallOptions, Error> {
    if target == Some(PreservationTarget::Html) {
        return from_json("render", value);
    }
    if let Some(fields) = value.and_then(Value::as_object) {
        for name in fields.keys() {
            if !writer_reads(target, name)
                && option_rows().iter().any(|row| row["name"] == name.as_str())
            {
                return Err(Error::unread_option(
                    name,
                    format!(
                        "the {} writer does not read it",
                        target.map_or("carve", PreservationTarget::name)
                    ),
                ));
            }
        }
    }
    if target.is_none() {
        return from_json(call, value);
    }
    from_json_in(call, &["format", "render"], value)
}

fn writer_reads(target: Option<PreservationTarget>, name: &str) -> bool {
    match name {
        "extensions" => true,
        "alignTables" => target.is_none(),
        "headingShift" | "social" | "roundtrip" => target == Some(PreservationTarget::Markdown),
        "smartTypography" | "strictLosses" | "urlPolicy" | "profile" | "maxLosses"
        | "renderers" => target.is_some(),
        _ => false,
    }
}
