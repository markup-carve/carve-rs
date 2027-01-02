//! The view a diff takes from the document transforms: it encodes, and a failed transform is a loss of the diff.
use carve::RenderOptions;
use carve::api::extensions::{
    CodeCalloutsOptions, HeadingNumbersOptions, TocPlacementOptions, code_callouts,
    heading_numbers, toc_placement,
};
use carve::api::{
    self, Carve, DiagnosticCode, DocumentTransform, Error, Extension, ExtensionDeclaration, Tree,
};

fn parsed(source: &str) -> Tree {
    api::parse(source, &api::ParseOptions::default()).unwrap()
}

/// These transforms edit the view in place, which left no wire form for the diff to read.
#[test]
fn a_diff_takes_the_view_of_a_transform_that_runs_in_place() {
    let figure = "![a](i.png)\n^ Figure #: S\n";
    for bundle in [
        heading_numbers(HeadingNumbersOptions::default()),
        toc_placement(TocPlacementOptions::default()),
        code_callouts(CodeCalloutsOptions::default()),
    ] {
        let mut carve = Carve::new();
        carve.register(bundle).unwrap();
        for (old, next) in [("a\n", "b\n"), ("= A\n", "= B\n"), (figure, "b\n")] {
            let opts = RenderOptions::default();
            let html = carve.render_diff(&parsed(old), &parsed(next), &opts);
            let html = html.unwrap_or_else(|e| panic!("{old:?}: {e}"));
            assert!(html.contains("<del") && html.contains("<ins"), "{html}");
        }
    }
}

/// Fails on a document that starts with a heading.
struct NoHeading;

impl DocumentTransform for NoHeading {
    fn transform(&self, view: Tree) -> Result<Tree, Error> {
        if api::encode_tree(&view).contains("\"heading\"") {
            return Err(Error::option("extensions", "a heading"));
        }
        Ok(view)
    }
}

/// A diff returns no record, so the failure for the old tree is refused as a render of that tree refuses it.
#[test]
fn strict_losses_refuse_a_transform_that_failed_on_the_old_tree() {
    let mut carve = Carve::new();
    let declaration = ExtensionDeclaration::new("host.transform", "1");
    carve
        .register_extension(Extension::new(declaration).with_transform(NoHeading))
        .unwrap();
    let (old, next) = (parsed("= A\n"), parsed("b\n"));
    let mut opts = RenderOptions::default();
    let html = carve.render_diff(&old, &next, &opts).unwrap();
    opts.strict_losses = true;
    for refused in [
        carve.render_tree(&old, &opts),
        carve.render_diff(&old, &next, &opts),
    ] {
        let Err(Error::Render { diagnostics, .. }) = refused else {
            panic!("the failed transform was not refused");
        };
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "extension-transform-failed");
    }
    opts.allow_losses = vec![DiagnosticCode::ExtensionTransformFailed];
    assert_eq!(carve.render_diff(&old, &next, &opts).unwrap(), html);
}
