//! The losses of extension nodes and their place in the record (C2-A-173, C2-H-205).

use super::{Node, Renderer};
use crate::api::extension::CoreReport;
use crate::ast::Pos;
use crate::resolve::order::addr;

pub(crate) const FALLBACK: &str = "extension-fallback-rendered";
pub(crate) const FAILED: &str = "extension-renderer-failed";

/// An extension node written through its fallback, for want of a renderer or because it failed.
pub(crate) struct ExtensionLoss {
    pub site: usize,
    pub name: String,
    pub pos: Option<Pos>,
    pub file: Option<String>,
    /// Why a renderer kept the core output, in place of the message of the table.
    pub reason: Option<String>,
}

impl ExtensionLoss {
    pub(crate) fn is(code: &str) -> bool {
        matches!(code, FALLBACK | FAILED)
    }

    /// The message of a kept core output or a failed renderer (C2-X-050), which the message table leaves to the engine.
    pub(crate) fn message(&self, code: &str) -> Option<String> {
        self.reason.clone().or_else(|| {
            (code == FAILED).then(|| {
                format!(
                    "The renderer of the extension \"{}\" failed; its fallback was written unresolved",
                    self.name
                )
            })
        })
    }
}

impl<'a> Renderer<'_, 'a> {
    pub(super) fn extension_loss(&mut self, code: &'static str, n: &Node<'a>) {
        self.extension_loss_at(code, n, n, None);
    }

    /// A renderer of `n` chose the core output of its node.
    pub(super) fn core_output_loss(&mut self, n: &Node<'a>, report: &CoreReport) {
        self.extension_loss_at(FALLBACK, n, report.node(n), Some(report.message.clone()));
    }

    fn extension_loss_at(&mut self, code: &'static str, n: &Node<'a>, at: &Node<'a>, reason: Option<String>) {
        let name = match n {
            Node::BlockExtension(ext) => ext.name,
            Node::InlineExtension(ext) => ext.name,
            _ => return,
        };
        self.losses.push(code);
        self.extension_losses.push(ExtensionLoss {
            site: addr(at),
            name: name.to_string(),
            pos: at.pos().copied(),
            file: self.file_of(at.pos()),
            reason,
        });
    }
}
