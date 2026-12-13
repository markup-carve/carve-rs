use carve::api::{Carve, FormatOptions, ParseOptions, WriteOptions};

#[test]
fn bulk_openers_repair_the_closer_they_free() {
    let carve = Carve::new();
    let authored = "- \\{^{^^{^^}^^}^}\n";
    let canonical = "- \\{^{^^\\{^\\^}^^}^}\n";
    assert_eq!(
        carve.format(authored, &FormatOptions::default()).unwrap(),
        canonical
    );

    let source = "\\{^{^^{^^}^^}^} x\n";
    let tree = carve.parse(source, &ParseOptions::default()).unwrap();
    assert_eq!(
        carve.write(&tree, &WriteOptions::default()).unwrap(),
        "\\{^{^^\\{^\\^}^^}^} x\n"
    );
}
