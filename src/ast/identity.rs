//! Which extension nodes are one node (C2-X-092): a clone and a copy in an arena stay the node they
//! are made from, as host code can return the node it was given only as a clone.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(1);

/// The identity of an extension node.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Identity(usize);

impl Identity {
    fn new() -> Self {
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// The identity an owned node holds. It is no content of the node, so any two compare equal.
#[derive(Clone)]
pub(crate) struct OwnedIdentity(Identity);

impl OwnedIdentity {
    pub(crate) const fn get(&self) -> Identity {
        self.0
    }
}

impl Default for OwnedIdentity {
    fn default() -> Self {
        Self(Identity::new())
    }
}

impl From<Identity> for OwnedIdentity {
    fn from(identity: Identity) -> Self {
        Self(identity)
    }
}

/// The identity of an arena node, which a parsed node gets when something first asks for it.
#[derive(Default)]
pub(crate) struct LazyIdentity(AtomicUsize);

impl LazyIdentity {
    pub(crate) fn get(&self) -> Identity {
        let known = self.0.load(Ordering::Relaxed);
        if known != 0 {
            return Identity(known);
        }
        let new = Identity::new();
        match self
            .0
            .compare_exchange(0, new.0, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => new,
            Err(known) => Identity(known),
        }
    }
}

impl From<Identity> for LazyIdentity {
    fn from(identity: Identity) -> Self {
        Self(AtomicUsize::new(identity.0))
    }
}

macro_rules! no_content {
    ($($ty:ident),*) => {$(
        impl PartialEq for $ty {
            fn eq(&self, _: &Self) -> bool {
                true
            }
        }

        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("_")
            }
        }
    )*};
}

no_content!(OwnedIdentity, LazyIdentity);
