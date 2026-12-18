use super::{MergeResult, api, merge_sources};

fn check(base: &str, ours: &str, theirs: &str, expected: Option<&str>) {
    let Ok((_, result)) = merge_sources(base, ours, theirs) else {
        panic!("driver failed for {base:?}");
    };
    match (result, expected) {
        (MergeResult::Conflicted(conflicts), None) => {
            assert_eq!(
                conflicts.first().map(|c| c.reason),
                Some(api::MergeConflictReason::DeleteEdit)
            );
        }
        (MergeResult::Merged(tree), Some(text)) => {
            let source = api::Carve::default().write(&tree, &api::WriteOptions::default());
            assert_eq!(source.ok(), Some(format!("{text}\n")));
        }
        (result, _) => panic!("{base:?} {ours:?} {theirs:?}: {:?}", result.conflicts()),
    }
}

#[test]
fn both_orders() {
    for (base, left, right, expected) in [
        (
            "= Title\n\nBody",
            "= Title",
            "= New title",
            Some("= New title"),
        ),
        ("one\ntwo", "one", "one\nred *bold*", None),
        ("a\nb", "A\\\nb", "a\\\nB", Some("A\\\nB")),
        (
            "a\nb *x\ny* c d",
            "A\nb *x\ny* c\nd",
            "a\nB *x Y* c d",
            Some("A\nB *x Y* c d"),
        ),
        (
            "one\ntwo",
            "one [two](a)",
            "one [two](a) and more",
            Some("one [two](a) and more"),
        ),
        (
            "see one\ntwo",
            "see [one](a)\ntwo",
            "see [one](a)",
            Some("see [one](a)"),
        ),
        (
            "a\nb *x* c\nd",
            "[a](u)\nb *x* c d",
            "a\nB *x* c",
            Some("[a](u)\nB *x* c"),
        ),
        (
            "one two",
            "one [two](a)",
            "one [two](a) and more",
            Some("one [two](a) and more"),
        ),
    ] {
        check(base, left, right, expected);
        check(base, right, left, expected);
    }
}

#[test]
fn seeded_triples() {
    let mut seed = 8327_u64;
    for _ in 0..1000 {
        seed = seed * 48271 % 2147483647;
        let a = format!("word{seed}");
        let mark = if seed & 2 != 0 { "*bold*" } else { "/italic/" };
        let link = format!("[{a}](url)");
        let shared = format!("{a} {link}");
        let extra = if seed & 4 != 0 {
            format!("{shared} and more")
        } else {
            format!("{shared} {mark}")
        };
        let (base, left, right, expected) = match (seed >> 3) % 4 {
            0 => (
                format!("{a}\ntwo"),
                a.clone(),
                format!("{a}\nred {mark}"),
                None,
            ),
            1 => (
                format!("{a}\nb {mark} c\nd"),
                format!("{link}\nb {mark} c d"),
                format!("{a}\nB {mark} c"),
                Some(format!("{link}\nB {mark} c")),
            ),
            2 => (format!("{a} two"), shared, extra.clone(), Some(extra)),
            _ => (
                format!("{a}\nb\nc"),
                "A\nb\nc".into(),
                format!("{a}\nb"),
                Some("A\nb".into()),
            ),
        };
        if seed & 1 != 0 {
            check(&base, &left, &right, expected.as_deref());
        } else {
            check(&base, &right, &left, expected.as_deref());
        }
    }
}

#[test]
fn deleted_siblings_are_not_additions() {
    for (base, left, right) in [
        ("one\ntwo", "one *new*", "one *new*\nTWO"),
        ("one\ntwo", "one *new*", "one *new* TWO"),
        ("one\ntwo", "one", "one red *bold*"),
        ("one\ntwo", "one", "one red"),
        (
            "one two three",
            "[one](a) [three](b)",
            "[one](a) *two* [three](b)",
        ),
        (
            "one two three",
            "one [two](a)",
            "one [two](a) three and more",
        ),
        (
            "one two *x* hello",
            "one [two](a) *x* hi[more](url)",
            "one [two](a) *x* hello[more](url)",
        ),
        (
            "= Title\n\nBody",
            "= New title",
            "= New title\n\nBody edited\n\nMore",
        ),
    ] {
        for (ours, theirs) in [(left, right), (right, left)] {
            assert!(matches!(
                merge_sources(base, ours, theirs),
                Ok((_, MergeResult::Conflicted(_)))
            ));
        }
    }
}
