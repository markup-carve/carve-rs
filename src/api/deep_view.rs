//! The stack of a call that hands out expanded snippets: to a document transform, as
//! the render view or to the comparison of a diff. An owned copy and tree JSON convert and drop once per level, and
//! 16 nested snippet uses (C2-N-093) reach a multiple of the depth the parser admits.

use super::{Carve, Error, RenderOptions, RenderResult, Tree};
use crate::ast::owned::{Document, Node};
use crate::snippet::expand;
use std::cell::Cell;

/// Lazily committed, as in [`super::import`].
const STACK: usize = 256 * 1024 * 1024;

impl Carve {
    /// [`Carve::render_pipeline`] with a stack for every view snippets can expand to.
    pub(super) fn render_deep(
        &self,
        tree: Tree,
        opts: &RenderOptions,
        refuse_loss: bool,
        source: Option<&[u8]>,
    ) -> Result<RenderResult, Error> {
        if self.has_document_transforms() && defines_snippet(&tree.document().children) {
            on_deep_stack(move || self.render_pipeline(tree, opts, refuse_loss, source))
        } else {
            self.render_pipeline(tree, opts, refuse_loss, source)
        }
    }
}

thread_local! {
    /// Whether this thread has the deep stack, so nested calls need no second one.
    static DEEP: Cell<bool> = const { Cell::new(false) };
}

/// Drops `document` on a deep stack, or on the caller's where there is no room for one.
pub(super) fn drop_deep(document: Document) {
    if DEEP.get() {
        return;
    }
    let thread = std::thread::Builder::new().stack_size(STACK);
    if let Ok(thread) = thread.spawn(move || drop(document)) {
        // A drop returns nothing, and a panic in it has been reported.
        let _ = thread.join();
    }
}

/// Runs `run` on a stack for every view snippets can expand to.
pub(crate) fn on_deep_stack<T: Send>(
    run: impl FnOnce() -> Result<T, Error> + Send,
) -> Result<T, Error> {
    // wasm has no threads, and the facts of a fragment belong to this one.
    if cfg!(target_family = "wasm") || DEEP.get() || crate::resolve::fragment::in_scope() {
        return run();
    }
    let limits = expand::limits();
    let mut waiting = Some(run);
    let done = std::thread::scope(|scope| {
        let run = || {
            DEEP.set(true);
            Some(expand::with_limits(limits, waiting.take()?))
        };
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, run).ok()?;
        thread
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    });
    match (done, waiting) {
        (Some(done), _) => done,
        // Without room for the stack, all but the deepest views fit on the caller's.
        (None, Some(run)) => run(),
        (None, None) => Err(Error::option("source", "the render failed")),
    }
}

/// Whether a definition stands where [`expand::registry_walk`] looks for one.
pub(super) fn defines_snippet(nodes: &[Node]) -> bool {
    let mut open: Vec<&Node> = nodes.iter().collect();
    while let Some(n) = open.pop() {
        if matches!(n, Node::SnippetDefinition(_)) {
            return true;
        }
        n.lend_children(&mut |c| open.push(c));
    }
    false
}
