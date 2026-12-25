//! `assessTablePreservation` and `renderWithTablePreservation`. The operation
//! is decoded once and selects both the option reader and the run.

use super::{WriterReply, input, source, tree};
use crate::api::options::{CallOptions, TableOperation, WriterOperation, WriterTarget};
use crate::api::table_preservation::ExportTargetOptions;
use crate::api::{
    Carve, Error, PreservationTarget, TablePreservationOptions, assess_table_preservation,
};
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub(super) struct Call {
    operation: TableOperation,
    target: PreservationTarget,
}

impl Call {
    pub(super) fn named(name: &str, req: &Value) -> Result<Option<Self>, Error> {
        let operation = match name {
            "assessTablePreservation" => TableOperation::Assess,
            "renderWithTablePreservation" if req.get("tree").is_some() => {
                TableOperation::RenderTree
            }
            "renderWithTablePreservation" => TableOperation::RenderSource,
            _ => return Ok(None),
        };
        let target = req
            .get("target")
            .and_then(Value::as_str)
            .and_then(PreservationTarget::from_name)
            .ok_or_else(|| Error::option("target", "unsupported table target"))?;
        Ok(Some(Self { operation, target }))
    }

    /// The options of the target; [`Self::limits`] reads the other two.
    pub(super) fn options(self, req: &Value) -> Result<CallOptions, Error> {
        let mut filtered = req.get("options").cloned().unwrap_or_else(|| json!({}));
        let map = filtered
            .as_object_mut()
            .ok_or_else(|| Error::option("options", "not an object"))?;
        map.remove("maxDiagnostics");
        map.remove("strictPreservation");
        crate::api::options::writer_from_json(
            WriterOperation::Table(self.operation),
            WriterTarget::from(self.target),
            Some(&filtered),
        )
    }

    fn limits<'a>(req: &Value) -> Result<TablePreservationOptions<'a>, Error> {
        let mut options = TablePreservationOptions::default();
        let Some(value) = req.get("options") else {
            return Ok(options);
        };
        let map = value
            .as_object()
            .ok_or_else(|| Error::option("options", "not an object"))?;
        for (key, value) in map {
            match key.as_str() {
                "maxDiagnostics" => {
                    options.max_diagnostics = value
                        .as_u64()
                        .filter(|n| *n <= 9_007_199_254_740_991)
                        .and_then(|n| usize::try_from(n).ok())
                        .ok_or_else(|| Error::option(key, "not a safe nonnegative integer"))?;
                }
                "strictPreservation" => {
                    options.strict_preservation = value
                        .as_bool()
                        .ok_or_else(|| Error::option(key, "not a boolean"))?;
                }
                _ => {}
            }
        }
        Ok(options)
    }

    pub(super) fn run(self, host: &Carve, req: &Value, opts: &CallOptions) -> Result<Value, Error> {
        let mut options = Self::limits(req)?;
        let export_target = if let Some(kind) = self.target.export_kind() {
            let mut options = opts.export_options();
            if self.operation != TableOperation::Assess {
                crate::export::check_write_options(kind, &mut options)?;
            }
            ExportTargetOptions::from_flat(kind, &options)
        } else {
            ExportTargetOptions::Html
        };
        let parse = opts.options.parse_options();
        options.parse = Some(&parse);
        options.html = (self.target == PreservationTarget::Html).then_some(&opts.options);
        options.export = export_target.as_write_options();
        let result = match self.operation {
            TableOperation::Assess => {
                let report = assess_table_preservation(&tree(host, req)?, self.target, options)?;
                return Ok(json!({ "report": report }));
            }
            TableOperation::RenderTree => {
                host.render_with_table_preservation(&tree(host, req)?, self.target, options)?
            }
            TableOperation::RenderSource => {
                let bytes = source(req)?;
                host.render_with_table_preservation(input(&bytes), self.target, options)?
            }
        };
        Ok(json!(WriterReply {
            output: &result.output,
            diagnostics: &result.diagnostics,
            suppressed_diagnostics: std::num::NonZeroUsize::new(result.suppressed_diagnostics),
            preservation: Some(&result.preservation),
        }))
    }
}
