use super::{align, align_unique};

#[test]
fn unique_items_preserve_the_existing_earliest_match_rule() {
    let mut seed = 0x5814_0bad_cafe_f00d_u64;
    let mut draw = |bound: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let bound = u64::try_from(bound).unwrap_or(1);
        usize::try_from(seed % bound).unwrap_or_default()
    };
    for _ in 0..1_000 {
        let mut old = (0..12u64).collect::<Vec<_>>();
        let mut next = (0..12u64).collect::<Vec<_>>();
        for at in (1..old.len()).rev() {
            old.swap(at, draw(at + 1));
            next.swap(at, draw(at + 1));
        }
        old.truncate(draw(12) + 1);
        next.truncate(draw(12) + 1);
        let expected = align(&old, &next);
        let actual = align_unique(&old, &next, &old, &next);
        assert_eq!(
            actual.map(|item| item.anchors),
            Some(expected.anchors),
            "{old:?} {next:?}"
        );
    }
}
