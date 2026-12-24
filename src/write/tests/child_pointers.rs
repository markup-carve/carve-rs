use super::{CodeReadback, SourceScope, node};
use crate::view::V;

#[test]
fn typed_child_steps_preserve_pointer_fields_lists_and_indices() {
    let readback = CodeReadback::new(SourceScope::default(), Vec::new());
    let result = readback.inspect("> > x\n", |doc| {
        let path = "/children/0/children/0/children/0/children";
        let list = node::pointer(doc, path).and_then(V::as_array);
        assert_eq!(list.map(crate::view::Arr::len), Some(1));
        for index in ["", "+0", "00", "-1", "1", "~1", "18446744073709551616"] {
            assert!(node::pointer(doc, &format!("{path}/{index}")).is_none());
        }
        node::pointer(doc, &format!("{path}/0/value"))
            .and_then(V::as_str)
            .map(str::to_string)
    });
    assert_eq!(result.flatten().as_deref(), Some("x"));
}

/// The nodes `Pointers` keeps from the path before never change what a path resolves to.
#[test]
fn shared_pointers_resolve_as_single_ones() {
    let source =
        "> > a *b*\n> >\n> > | x | y |\n> > + z | w |\n>\n> - one\n>\n> c\n\n![t](u)\n^ cap _d_\n";
    let readback = CodeReadback::new(SourceScope::default(), Vec::new());
    let read = readback.inspect(source, |doc| {
        let mut paths = vec![String::new()];
        let mut at = 0;
        while let Some(path) = paths.get(at).cloned() {
            at += 1;
            for step in [
                "children",
                "caption",
                "children/0",
                "children/1",
                "children/10",
                "children/01",
                "caption/children/0",
                "value",
                "a~1b",
                "",
            ] {
                let next = format!("{path}/{step}");
                if node::pointer(doc, &next).is_some() {
                    paths.push(next);
                } else if at < 40 {
                    let mut nodes = node::Pointers::new(doc);
                    assert_eq!(
                        nodes.get(&path).is_some(),
                        node::pointer(doc, &path).is_some()
                    );
                    assert!(nodes.get(&next).is_none(), "{next}");
                    assert!(nodes.get(&path).is_some(), "{path} after {next}");
                }
            }
        }
        assert!(paths.len() > 30, "{}", paths.len());
        let count = paths.len();
        paths.extend(["children".into(), "/".into(), "/children/".into()]);
        for stride in [1, 7, 11, 13] {
            let mut nodes = node::Pointers::new(doc);
            for path in paths.iter().cycle().step_by(stride).take(count * 2) {
                assert_eq!(
                    format!("{:?}", nodes.get(path)),
                    format!("{:?}", node::pointer(doc, path)),
                    "{path}"
                );
            }
        }
    });
    assert!(read.is_some());
}
