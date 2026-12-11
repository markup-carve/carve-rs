//! The `error` member of a response: the row of C2-T-040 and the fields of
//! the error's row of `data/errors.json` (C2-T-080).

use super::{Error, Value, json};
use serde_json::Map;

pub(super) fn encode(e: &Error) -> Value {
    let mut m = Map::new();
    m.insert("name".into(), e.spec_name().into());
    m.insert("category".into(), e.category().as_str().into());
    m.insert("status".into(), e.category().status().into());
    m.insert("message".into(), e.to_string().into());
    if let Some(path) = e.path() {
        m.insert("path".into(), path.into());
    }
    if let Some(reason) = e.reason() {
        m.insert("reason".into(), reason.into());
    }
    match e {
        Error::Option { option, .. } => {
            m.insert("option".into(), option.as_str().into());
        }
        Error::Input { profile, limit } => {
            m.insert("profile".into(), profile.as_str().into());
            m.insert("limit".into(), (*limit).into());
        }
        Error::ImportInput { from, .. } => {
            m.insert("from".into(), from.name().into());
        }
        Error::ImportLimit {
            from,
            option,
            limit,
        } => {
            m.insert("from".into(), from.name().into());
            m.insert("option".into(), option.as_str().into());
            m.insert("limit".into(), (*limit).into());
        }
        Error::Render { diagnostics } | Error::Write { diagnostics, .. } => {
            m.insert("diagnostics".into(), json!(diagnostics));
        }
        Error::Export {
            diagnostics,
            suppressed_diagnostics,
        } => {
            m.insert("diagnostics".into(), json!(diagnostics));
            m.insert(
                "suppressedDiagnostics".into(),
                (*suppressed_diagnostics).into(),
            );
        }
        Error::Preservation { report } => {
            m.insert("report".into(), json!(report));
        }
        _ => {}
    }
    Value::Object(m)
}
