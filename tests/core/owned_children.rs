use carve::ast::owned::{Children, Node, Text};

fn text(value: &str) -> Node {
    let mut text = Text::default();
    text.value = value.into();
    Node::Text(Box::new(text))
}

#[test]
fn children_support_vec_operations_and_keep_the_json_array_shape() {
    let mut children = Children::new();
    children.push(text("a"));
    children.insert(0, text("b"));
    children.extend([text("c")]);
    assert_eq!(children.len(), 3);
    assert_eq!(children[0], text("b"));
    assert_eq!(children.remove(0), text("b"));
    assert_eq!(children.pop(), Some(text("c")));
    assert_eq!(
        serde_json::to_string(&carve::ast::owned::wire::Ser(&children)).unwrap(),
        r#"[{"type":"text","value":"a"}]"#
    );

    let carve::ast::owned::wire::De(same): carve::ast::owned::wire::De<Children> =
        serde_json::from_str(
            &serde_json::to_string(&carve::ast::owned::wire::Ser(&children)).unwrap(),
        )
        .unwrap();
    assert_eq!(same, children);
    let nodes: Vec<Node> = children.clone().into();
    assert_eq!(Children::from(nodes), children);

    children.extend([text("d"), text("e")]);
    assert_eq!(children.drain(1..).count(), 2);
    children.retain(|node| *node == text("a"));
    children.truncate(0);
    assert!(children.is_empty());
    children.push(text("f"));
    children.clear();
    assert!(children.is_empty());
}

#[test]
fn children_iterate_by_value_and_borrow() {
    let mut children: Children = [text("a"), text("b")].into_iter().collect();
    assert_eq!((&children).into_iter().count(), 2);
    assert_eq!((&mut children).into_iter().count(), 2);
    assert_eq!(
        children.into_iter().rev().collect::<Vec<_>>(),
        vec![text("b"), text("a")]
    );
}
