use carve::api::{Carve, FormatOptions};

#[test]
fn alt_interrupters_round_trip() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Carve::new();
    for source in [
        "> `c\n> | d`![a\n> \\| q |\n> b](u)\n",
        "![a\n\\***\nb](u)\n",
        "- ![a\n  \\****\n  \\| x | y |\n  | q |](u)\n",
        "![a\n**\n| q\n***](u)\n",
    ] {
        assert_eq!(engine.format(source, &FormatOptions::default())?, source);
    }
    Ok(())
}
