//! The JSON writer call mode controls loss refusal independently of its target.
use super::{CallOptions, Carve, Error, Tree, WriterTarget};
use crate::api::{WriterResult, refuse_losses};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Write,
    WithDiagnostics,
}

#[derive(Clone, Copy)]
pub(super) struct Call {
    pub(super) mode: Mode,
    pub(super) target: WriterTarget,
}

fn write_source(
    host: &Carve,
    tree: &Tree,
    opts: &CallOptions,
    mode: Mode,
) -> Result<WriterResult, Error> {
    let result = host.write_to("carve", tree, &opts.write)?;
    if mode == Mode::Write {
        refuse_losses(result.clone().into_write_result())?;
    }
    Ok(result)
}

impl Call {
    pub(super) fn run(
        self,
        host: &Carve,
        tree: &Tree,
        opts: &CallOptions,
    ) -> Result<WriterResult, Error> {
        Ok(match self.target {
            WriterTarget::Html if self.mode == Mode::Write && opts.options.strict_losses => {
                WriterResult {
                    output: host.render_tree(tree, &opts.options)?,
                    ..Default::default()
                }
            }
            WriterTarget::Html => host
                .render_tree_with_diagnostics(tree, &opts.options)?
                .into(),
            WriterTarget::Carve => write_source(host, tree, opts, self.mode)?,
            WriterTarget::Export(target) => {
                let export = opts.export_options();
                host.write_export_flat(target, tree, &export)?
            }
        })
    }
}
