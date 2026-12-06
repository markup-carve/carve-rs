//! Deterministic sibling and byte-island variants of #7665 and #7667.

use carve::api::{self, MergeResult, Options, SourcePatchResult};

fn document(blocks: &[String], ending: &str) -> String {
    let separator = format!("{ending}{ending}");
    format!("{}{ending}", blocks.join(&separator))
}

#[test]
fn independent_tree_edits_and_insertion_gaps_624_variants() {
    let writer = api::Carve::default();
    for seed in 0..312 {
        let count = seed % 5 + 2;
        let base: Vec<_> = (0..count)
            .map(|at| format!("block{seed}item{at}"))
            .collect();
        let mut ours = base.clone();
        ours[0].push('x');
        let mut theirs = base.clone();
        theirs[count - 1].push('y');
        let b = api::parse(&document(&base, "\n"), &Options::default()).unwrap();
        let o = api::parse(&document(&ours, "\n"), &Options::default()).unwrap();
        let t = api::parse(&document(&theirs, "\n"), &Options::default()).unwrap();
        let MergeResult::Merged(tree) = api::merge_tree(&b, &o, &t).unwrap() else {
            panic!("independent edit {seed}")
        };
        let mut expected = base.clone();
        expected[0].push('x');
        expected[count - 1].push('y');
        assert_eq!(
            writer.write(&tree, &api::WriteOptions::default()).unwrap(),
            document(&expected, "\n"),
            "independent edit {seed}"
        );

        let gap = seed % (count + 1);
        let mut ours = base.clone();
        ours.insert(gap, format!("ours{seed}"));
        let mut theirs = base.clone();
        theirs.insert(gap, format!("theirs{seed}"));
        let o = api::parse(&document(&ours, "\n"), &Options::default()).unwrap();
        let t = api::parse(&document(&theirs, "\n"), &Options::default()).unwrap();
        let MergeResult::Merged(tree) = api::merge_tree(&b, &o, &t).unwrap() else {
            panic!("insertion gap {seed}")
        };
        let mut expected = base;
        expected.insert(gap, format!("ours{seed}"));
        expected.insert(gap + 1, format!("theirs{seed}"));
        assert_eq!(
            writer.write(&tree, &api::WriteOptions::default()).unwrap(),
            document(&expected, "\n"),
            "insertion gap {seed}"
        );
    }
}

#[test]
fn source_islands_400_variants() {
    for seed in 0..400 {
        let count = seed % 4 + 2;
        let ending = if seed % 2 == 0 { "\n" } else { "\r\n" };
        let bom = if seed % 5 == 0 { "\u{feff}" } else { "" };
        let mut blocks: Vec<_> = (0..count).map(|at| format!("item{seed}ä{at}")).collect();
        let source = format!("{bom}{}", document(&blocks, ending));
        let changed = seed % count;
        blocks[changed].push('X');
        let target = format!("{bom}{}", document(&blocks, ending));
        let snapshot = api::SourceSnapshot::parse(source.as_bytes(), &Options::default()).unwrap();
        let tree = api::parse(target.as_str(), &Options::default()).unwrap();
        let result = api::create_source_patch(&snapshot, &tree).unwrap();
        let SourcePatchResult::Ready { patch, .. } = result else {
            panic!("source island {seed}: {result:?}")
        };
        assert_eq!(
            api::apply_source_patch_text(&source, &patch).unwrap(),
            target,
            "source island {seed}"
        );
    }
}

#[test]
fn independent_nested_and_container_edits_400_variants() {
    let writer = api::Carve::default();
    for seed in 0..100 {
        let a = format!("alpha{seed}");
        let b = format!("beta{seed}");
        let forms = [
            format!("> {a}\n>\n> {b}\n"),
            format!("- {a}\n- {b}\n"),
            format!("- parent\n  - {a}\n  - {b}\n"),
            format!("|= Name |= Qty |\n| {a} | 1 |\n| {b} | 2 |\n"),
        ];
        for base in forms {
            let ours = base.replacen(&a, &format!("{a}X"), 1);
            let theirs = base.replacen(&b, &format!("{b}Y"), 1);
            let expected = ours.replacen(&b, &format!("{b}Y"), 1);
            let base_tree = api::parse(base.as_str(), &Options::default()).unwrap();
            let ours_tree = api::parse(ours.as_str(), &Options::default()).unwrap();
            let theirs_tree = api::parse(theirs.as_str(), &Options::default()).unwrap();
            let MergeResult::Merged(merged_tree) =
                api::merge_tree(&base_tree, &ours_tree, &theirs_tree).unwrap()
            else {
                panic!("container {seed}: {base:?}")
            };
            let canonical = writer
                .write(
                    &api::parse(expected.as_str(), &Options::default()).unwrap(),
                    &api::WriteOptions::default(),
                )
                .unwrap();
            assert_eq!(
                writer
                    .write(&merged_tree, &api::WriteOptions::default())
                    .unwrap(),
                canonical,
                "container {seed}: {base:?}"
            );
        }
    }
}

#[test]
fn reviewed_sequence_families_300_variants() {
    let writer = api::Carve::default();
    for seed in 0..100 {
        let first = format!("first{seed}");
        let second = format!("second{seed}");
        let third = format!("third{seed}");
        let base = document(&[first.clone(), second.clone()], "\n");
        let ours = document(&[format!("{first}X"), second.clone(), third.clone()], "\n");
        let theirs = document(&[format!("new{seed}"), first.clone(), second.clone()], "\n");
        let result = api::merge_tree(
            &api::parse(base.as_str(), &Options::default()).unwrap(),
            &api::parse(ours.as_str(), &Options::default()).unwrap(),
            &api::parse(theirs.as_str(), &Options::default()).unwrap(),
        )
        .unwrap();
        let MergeResult::Merged(combined) = result else {
            panic!("insert/edit {seed}: {result:?}")
        };
        let expected = document(
            &[
                format!("new{seed}"),
                format!("{first}X"),
                second.clone(),
                third.clone(),
            ],
            "\n",
        );
        assert_eq!(
            writer
                .write(&combined, &api::WriteOptions::default())
                .unwrap(),
            expected
        );

        let duplicate = document(
            &[first.clone(), first.clone(), second.clone(), third.clone()],
            "\n",
        );
        let ours = document(
            &[
                first.clone(),
                first.clone(),
                format!("{second}X"),
                third.clone(),
            ],
            "\n",
        );
        let theirs = document(
            &[
                first.clone(),
                first.clone(),
                second.clone(),
                format!("{third}Y"),
            ],
            "\n",
        );
        let result = api::merge_tree(
            &api::parse(duplicate.as_str(), &Options::default()).unwrap(),
            &api::parse(ours.as_str(), &Options::default()).unwrap(),
            &api::parse(theirs.as_str(), &Options::default()).unwrap(),
        )
        .unwrap();
        let MergeResult::Merged(combined) = result else {
            panic!("duplicates {seed}: {result:?}")
        };
        let expected = document(
            &[
                first.clone(),
                first.clone(),
                format!("{second}X"),
                format!("{third}Y"),
            ],
            "\n",
        );
        assert_eq!(
            writer
                .write(&combined, &api::WriteOptions::default())
                .unwrap(),
            expected
        );

        let base = document(&[first.clone(), second.clone(), third.clone()], "\n");
        let ours = document(&[third.clone(), first.clone()], "\n");
        let theirs = document(&[first, format!("{second}X"), third], "\n");
        let result = api::merge_tree(
            &api::parse(base.as_str(), &Options::default()).unwrap(),
            &api::parse(ours.as_str(), &Options::default()).unwrap(),
            &api::parse(theirs.as_str(), &Options::default()).unwrap(),
        )
        .unwrap();
        assert!(matches!(result, MergeResult::Conflicted(conflicts)
            if conflicts.iter().any(|c| c.path == "/children/1")));
    }
}
