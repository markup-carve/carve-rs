//! A caught panic inside `snippet::with_limits` leaves no lowered limit on
//! the thread (architecture review N3).

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use carve::api::{self, RenderOptions};
use carve::snippet::{Limits, with_limits};

#[test]
fn lowered_limits_do_not_survive_a_caught_unwind() {
    let source = "{$v}: X {$w}\n\n{$w}: Y\n\n{{ $v }}\n";
    let before = api::render(source, &RenderOptions::default()).unwrap();
    let lowered = Limits {
        depth: Some(0),
        nodes: Some(0),
        derived: Some(0),
    };
    let limited = with_limits(lowered, || {
        api::render(source, &RenderOptions::default()).unwrap()
    });
    assert_ne!(
        limited, before,
        "the lowered limits must change this render"
    );
    let caught = catch_unwind(AssertUnwindSafe(|| {
        with_limits(lowered, || resume_unwind(Box::new("interrupted")))
    }));
    assert!(caught.is_err());
    assert_eq!(
        api::render(source, &RenderOptions::default()).unwrap(),
        before
    );
}
