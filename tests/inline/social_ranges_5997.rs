//! C2-W-138: a generated social URL belongs to the mention or tag.

use carve::api::{
    ByteRange, DiagnosticCode, RecordCode, RenderOptions, Social, UrlPolicy,
    render_with_diagnostics,
};

#[test]
fn social_losses_use_the_badge_range_and_path() {
    let mut social = Social::default();
    social.mention_url = Some("demo:{name}".to_owned());
    social.tag_url = Some("demo:{name}".to_owned());
    let mut opts = RenderOptions::default();
    opts.social = Some(social);
    opts.url_policy = UrlPolicy::Allow(vec!["https".into()]);
    for (source, start, end, path) in [
        ("@person\n", 0, 7, "/children/0/children/0"),
        ("#topic\n", 0, 6, "/children/0/children/0"),
        ("> é @person\n", 5, 12, "/children/0/children/0/children/1"),
    ] {
        let result = render_with_diagnostics(source, &opts).expect("render");
        let [entry] = &*result.diagnostics else {
            panic!("expected one loss for {source:?}");
        };
        assert_eq!(
            entry.code,
            RecordCode::Known(DiagnosticCode::DestinationDenied)
        );
        assert_eq!(entry.range, Some(ByteRange::new(start, end)));
        assert_eq!(entry.path.as_deref(), Some(path));
    }
}
