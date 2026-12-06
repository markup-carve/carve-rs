//! Temporary thread-local values that are restored when the scope ends,
//! including on unwind, so a host that catches a panic on the same thread
//! sees no state from the interrupted call.

use std::cell::{Cell, RefCell};
use std::thread::LocalKey;

/// Puts back the prior value of a `RefCell` thread local on drop.
#[must_use]
pub(crate) struct Restore<T: 'static> {
    key: &'static LocalKey<RefCell<T>>,
    prior: Option<T>,
}

impl<T: 'static> Drop for Restore<T> {
    fn drop(&mut self) {
        if let Some(prior) = self.prior.take() {
            let _ = self.key.try_with(|cell| *cell.borrow_mut() = prior);
        }
    }
}

/// Sets `key` to `value` until the returned guard drops.
pub(crate) fn replace<T: 'static>(key: &'static LocalKey<RefCell<T>>, value: T) -> Restore<T> {
    let prior = key.with(|cell| cell.replace(value));
    Restore {
        key,
        prior: Some(prior),
    }
}

/// Puts back the prior value of a `Cell` thread local on drop.
#[must_use]
pub(crate) struct RestoreCell<T: Copy + 'static> {
    key: &'static LocalKey<Cell<T>>,
    prior: T,
}

impl<T: Copy + 'static> Drop for RestoreCell<T> {
    fn drop(&mut self) {
        let _ = self.key.try_with(|cell| cell.set(self.prior));
    }
}

/// Sets `key` to `value` until the returned guard drops.
pub(crate) fn set<T: Copy + 'static>(key: &'static LocalKey<Cell<T>>, value: T) -> RestoreCell<T> {
    RestoreCell {
        key,
        prior: key.with(|cell| cell.replace(value)),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

    thread_local! {
        static NAME: RefCell<Option<String>> = const { RefCell::new(None) };
        static DEPTH: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn values_come_back_after_a_caught_unwind() {
        NAME.with(|n| *n.borrow_mut() = Some("outer".into()));
        DEPTH.with(|d| d.set(3));
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let _name = super::replace(&NAME, Some("inner".into()));
            let _depth = super::set(&DEPTH, 9);
            assert_eq!(DEPTH.with(Cell::get), 9);
            resume_unwind(Box::new("interrupted"));
        }));
        assert!(caught.is_err());
        assert_eq!(NAME.with(|n| n.borrow().clone()), Some("outer".into()));
        assert_eq!(DEPTH.with(Cell::get), 3);
    }

    #[test]
    fn nested_scopes_restore_in_order() {
        {
            let _a = super::set(&DEPTH, 1);
            {
                let _b = super::set(&DEPTH, 2);
                assert_eq!(DEPTH.with(Cell::get), 2);
            }
            assert_eq!(DEPTH.with(Cell::get), 1);
        }
        assert_eq!(DEPTH.with(Cell::get), 0);
    }
}
