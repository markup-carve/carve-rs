use carve::api::{self, Carve, FormatOptions, ParseOptions, TreeReadOptions, WriteOptions};

#[test]
fn alt_interrupters_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Carve::new();
    for source in [
        "> `c\n> | d`![a\n> \\| q |\n> b](u)\n",
        "![a\n\\***\nb](u)\n",
        "- ![a\n  \\****\n  \\| x | y |\n  | q |](u)\n",
        "![a\n**\n| q\n***](u)\n",
    ] {
        let parsed = api::parse(source, &ParseOptions::default())?;
        let tree = api::decode_tree(&api::encode_tree(&parsed), &TreeReadOptions::default())?;
        assert_eq!(engine.write(&tree, &WriteOptions::default())?, source);
        assert_eq!(engine.format(source, &FormatOptions::default())?, source);
    }
    Ok(())
}
