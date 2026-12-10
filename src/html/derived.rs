//! The derived-text budget of one render (C2-H-201).

use super::{DerivedLoss, Renderer, XrefLabels};
use crate::ast::{Node, Pos};
use crate::resolve::order::addr;
use std::cell::{Cell, RefCell};

/// What one render has left of its derived-text budget. Cells, so degraded text that borrows the renderer can
/// draw on it too.
#[derive(Default)]
pub(super) struct DerivedBudget {
    pub(super) remaining: Cell<usize>,
    pub(super) exhausted: Cell<bool>,
    failure: RefCell<Option<Failure>>,
}

/// The first node the budget refused: its address, its range and the file that holds it.
struct Failure {
    at: usize,
    pos: Option<Pos>,
    file: Option<String>,
}

impl DerivedBudget {
    pub(super) fn new(remaining: usize) -> Self {
        Self {
            remaining: Cell::new(remaining),
            ..Self::default()
        }
    }

    /// Draws `bytes` for `node`; false where they do not fit. The first refused node is the failure, and
    /// `file_of` names the file of its range.
    pub(super) fn charge(
        &self,
        bytes: usize,
        node: &Node<'_>,
        file_of: impl FnOnce(Option<&Pos>) -> Option<String>,
    ) -> bool {
        if let Some(left) = self.remaining.get().checked_sub(bytes) {
            self.remaining.set(left);
            return true;
        }
        if !self.exhausted.replace(true) {
            self.failure.replace(Some(Failure {
                at: addr(node),
                pos: node.pos().copied(),
                file: file_of(node.pos()),
            }));
        }
        false
    }

    /// The address of the first node the budget refused.
    pub(super) fn failure(&self) -> Option<usize> {
        self.failure.borrow().as_ref().map(|f| f.at)
    }
}

impl Renderer<'_, '_> {
    pub(super) fn charge_derived(&mut self, bytes: usize, node: &Node<'_>) -> bool {
        let fits = self.derived.charge(bytes, node, |pos| self.file_of(pos));
        self.report_derived();
        fits
    }

    /// Reports the first node the budget refused, once per render.
    pub(super) fn report_derived(&mut self) {
        if self.derived_loss.is_some() {
            return;
        }
        let loss = self.derived.failure.borrow().as_ref().map(|f| DerivedLoss {
            pos: f.pos,
            file: f.file.clone(),
            budget: self.derived_budget,
        });
        if loss.is_some() {
            self.losses.push("derived-text-budget");
            self.derived_loss = loss;
        }
    }

    /// [`Self::xref_labels`] for degraded text that is written: each label draws on the budget.
    pub(super) fn charged_xref_labels(&self) -> XrefLabels<'_> {
        XrefLabels {
            budget: Some(&self.derived),
            files: self.files,
            ..self.xref_labels()
        }
    }
}
