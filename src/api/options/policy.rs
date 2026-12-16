//! C2-H-128: the JSON URL policy shared by rendering, exports and the editor bridge.

use super::{Error, Value, object};
use crate::options::UrlPolicy;

pub(crate) fn url_policy(v: &Value) -> Result<UrlPolicy, Error> {
    let map = object("urlPolicy", v)?;
    match (map.get("deny"), map.get("allow"), map.len()) {
        (None, None, 0) => Ok(UrlPolicy::default()),
        (Some(list), None, 1) => Ok(UrlPolicy::Deny(policy_list("/deny", list)?)),
        (None, Some(list), 1) => Ok(UrlPolicy::Allow(policy_list("/allow", list)?)),
        _ => Err(Error::option(
            "urlPolicy",
            "expected an empty object or one deny or allow list",
        )),
    }
}

/// A scheme list of `urlPolicy`, refused at its member (`/urlPolicy/deny`).
fn policy_list(at: &str, v: &Value) -> Result<Vec<String>, Error> {
    let Some(items) = v.as_array() else {
        return Err(Error::option_at("urlPolicy", at, "the value is not a list"));
    };
    items
        .iter()
        .map(|item| {
            item.as_str()
                .map(str::to_string)
                .ok_or_else(|| Error::option_at("urlPolicy", at, "an item is not a string"))
        })
        .collect()
}
