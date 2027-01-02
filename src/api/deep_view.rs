//! The stack of a call that hands out expanded snippets: to a document transform, as
//! the render view or to the comparison of a diff. An owned copy and tree JSON convert and drop once per level, and
//! 16 nested snippet uses (C2-N-093) reach a multiple of the depth the parser admits.
//!
//! The engine moves to a thread with that stack, the host does not: every host callback a run on it reaches goes
//! through [`on_caller`], as a host can be bound to the thread that called the engine (Ruby is).

use super::{Carve, Error, RenderOptions, RenderResult, Tree};
use crate::ast::owned::{Document, Node};
use crate::resolve::plain;
use crate::snippet::expand;
use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::mpsc::{Sender, channel};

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
        let deep = tree.is_deep()
            || self.has_document_transforms() && defines_snippet(&tree.document().children);
        if deep {
            on_deep_stack(move || self.render_pipeline(tree, opts, refuse_loss, source))
        } else {
            self.render_pipeline(tree, opts, refuse_loss, source)
        }
    }
}

thread_local! {
    /// Whether this thread has the deep stack, so nested calls need no second one.
    static DEEP: Cell<bool> = const { Cell::new(false) };
    /// Where this thread sends the calls of the host, while another one waits for them.
    static CALLER: RefCell<Option<Sender<Call>>> = const { RefCell::new(None) };
    /// Whether this thread runs a host callback of a deep run, or engine code for one.
    static SERVING: Cell<bool> = const { Cell::new(false) };
}

type Call = Box<dyn FnOnce() + Send>;

/// Whether host callbacks have to go through [`on_caller`], which takes owned arguments.
pub(crate) fn is_away() -> bool {
    CALLER.with_borrow(Option::is_some)
}

/// Runs a host callback on the thread that called the engine; a panic in it goes on from here.
pub(crate) fn on_caller<T: Send + 'static>(call: impl FnOnce() -> T + Send + 'static) -> T {
    let Some(caller) = CALLER.with_borrow(Clone::clone) else {
        return call();
    };
    let (smart, quotes) = plain::text_typography();
    let (answer, answered) = channel();
    let call = move || {
        let call = || plain::with_text_typography(smart, quotes.as_ref(), call);
        // The receiver waits below for as long as this runs.
        let _ = answer.send(catch_unwind(AssertUnwindSafe(call)));
    };
    // The caller serves until this thread ends, so neither side is gone here.
    let _ = caller.send(Box::new(call));
    match answered.recv() {
        Ok(Ok(out)) => out,
        Ok(Err(panic)) => resume_unwind(panic),
        Err(lost) => resume_unwind(Box::new(lost.to_string())),
    }
}

/// Runs engine code over `nodes` that a host callback passes back: on a deep stack where they need one.
pub(super) fn over_nodes<T: Send>(nodes: &[Node], run: impl Fn() -> T + Send + Sync) -> T {
    if is_held_deep(nodes) {
        let (smart, quotes) = plain::text_typography();
        let on_deep = || Ok(plain::with_text_typography(smart, quotes.as_ref(), &run));
        on_deep_stack(on_deep).unwrap_or_else(|_| run())
    } else {
        run()
    }
}

/// Whether a host callback of a deep run holds `nodes`, which are too deep for its stack.
pub(super) fn is_held_deep(nodes: &[Node]) -> bool {
    SERVING.get() && nests_deep(nodes)
}

/// Whether the nodes nest past what one snippet use holds, or hold slots or metadata, which this does not walk.
fn nests_deep(nodes: &[Node]) -> bool {
    let mut open: Vec<(&Node, usize)> = nodes.iter().map(|n| (n, 0)).collect();
    while let Some((n, level)) = open.pop() {
        if level > crate::tables::INLINE_DEPTH || n.has_json() {
            return true;
        }
        n.lend_children(&mut |c| open.push((c, level + 1)));
    }
    false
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
    let held = SERVING.get();
    let mut waiting = Some(run);
    let (caller, calls) = channel::<Call>();
    let done = std::thread::scope(|scope| {
        let waiting = &mut waiting;
        let run = move || {
            DEEP.set(true);
            SERVING.set(held);
            let _caller = crate::scoped::replace(&CALLER, Some(caller));
            Some(expand::with_limits(limits, waiting.take()?))
        };
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(scope, run).ok()?;
        let serving = crate::scoped::set(&SERVING, true);
        // Ends with the run, also with one that panics: it holds the only sender.
        for call in calls {
            call();
        }
        drop(serving);
        thread.join().unwrap_or_else(|panic| resume_unwind(panic))
    });
    match (done, waiting) {
        (Some(done), _) => done,
        // Without room for the stack, all but the deepest views fit on the caller's.
        (None, Some(run)) => run(),
        (None, None) => Err(Error::option("source", "the render failed")),
    }
}

/// Whether snippets or included files can nest the blocks of a view deeper than the parser admits for one file.
pub(super) fn grows(nodes: &[Node]) -> bool {
    holds(nodes, |n| {
        matches!(n, Node::SnippetDefinition(_))
            || matches!(n, Node::Include(x) if x.children.is_some())
    })
}

/// Whether a definition stands where [`expand::registry_walk`] looks for one.
pub(super) fn defines_snippet(nodes: &[Node]) -> bool {
    holds(nodes, |n| matches!(n, Node::SnippetDefinition(_)))
}

fn holds(nodes: &[Node], found: impl Fn(&Node) -> bool) -> bool {
    let mut open: Vec<&Node> = nodes.iter().collect();
    while let Some(n) = open.pop() {
        if found(n) {
            return true;
        }
        n.lend_children(&mut |c| open.push(c));
    }
    false
}
