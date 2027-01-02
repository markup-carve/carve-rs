use super::*;
use serde_json::{Value, json};

fn strong(raw: &str, rest: &str) -> Value {
    let citation = json!({"type": "citation", "key": "j", "namespace": "citation"});
    json!({"type": "strong", "children": [
        {"type": "citation_group", "raw": raw, "children": [citation]},
        {"type": "text", "value": rest}]})
}

fn document(pairs: &[Value]) -> Value {
    let blocks = pairs.iter();
    let blocks = blocks.map(|pair| json!({"type": "paragraph", "children": [pair]}));
    json!({"type": "document", "children": blocks.collect::<Vec<_>>()})
}

/// The repair work of a write within `cap`, the part of it that the pair trials took, and the losses.
fn write(tree: &Value, cap: usize) -> (usize, usize, Vec<&'static str>) {
    let pool = Pool::new();
    let mut writer = Writer::new(&pool, false);
    writer.work_limit = repair::WORK_FLOOR;
    writer.work_cap = cap;
    write_document(&mut writer, V::Json(tree));
    assert_eq!(writer.work_cap, cap);
    let codes = writer.sp.losses.iter().map(|loss| loss.code).collect();
    (writer.work_chars, writer.pair_forms.work, codes)
}

/// C2-W-133: the trials count as repair work, stay in the cap with it and take at most their share.
#[test]
fn pair_trials_stay_in_the_document_cap() {
    let tree = document(&[strong("see *}", "*} b"), strong("a**}", "*}a")]);
    let (work, trials, _) = write(&tree, repair::WORK_FLOOR);
    assert!(trials > 0 && trials < work, "{trials} of {work}");
    for cap in 0..work * 4 {
        let (spent, trials, codes) = write(&tree, cap);
        assert!(
            spent <= cap && trials <= cap / 4,
            "{cap}: {trials} of {spent}"
        );
        // The repairs themselves are never refused for work of a trial.
        if cap >= work - trials {
            assert!(!codes.contains(&"writer-refused"), "{cap}");
        }
    }
}

/// C2-W-133: a write that parses a long key on its own is part of the work of a trial.
#[test]
fn a_trial_reserves_the_parses_of_its_write() {
    let image = json!({"type": "image", "src": "/u", "alt": "a", "refForm": "collapsed",
        "key": "k".repeat(500)});
    let mut tree = document(&[strong("a**}", "*}a")]);
    if let Some(Value::Array(nodes)) = tree.pointer_mut("/children/0/children") {
        nodes.push(image);
    }
    let (work, trials, _) = write(&tree, repair::WORK_FLOOR);
    assert!(trials > 0);
    for cap in (0..work * 4).step_by(7) {
        let (spent, trials, _) = write(&tree, cap);
        assert!(
            trials == 0 || spent <= cap && trials <= cap / 4,
            "{cap}: {trials} of {spent}"
        );
    }
}

/// A noted pair holds no text, so a deep tree costs no copy of its content for each level.
#[test]
fn a_noted_pair_is_small() {
    fn holds_no_text<T: Copy>() {}
    holds_no_text::<super::pair_spans::Pair>();
}
