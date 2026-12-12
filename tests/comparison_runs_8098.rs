use carve::api::{self, RenderOptions};

#[test]
fn comparison_signs_need_their_exact_run() {
    let source = "a !== b, a >>= b, x <<= 1, f >=> g, f <=< g, x =>= y, a !=! b\na != b, a!=b, 0<=x<=1, x >= y, a<=b\n";
    assert_eq!(
        api::render(source, &RenderOptions::default()).expect("render"),
        "<p>a !== b, a &gt;&gt;= b, x &lt;&lt;= 1, f &gt;=&gt; g, f &lt;=&lt; g, x =&gt;= y, a !=! b\na ≠ b, a≠b, 0≤x≤1, x ≥ y, a≤b</p>"
    );
}
