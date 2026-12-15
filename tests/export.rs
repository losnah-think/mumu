use flow_intelligence::{drawio, ir, parse};

#[test]
fn typed_diagram_has_real_cells_and_semantic_ids() {
    let d = parse(include_str!("../examples/presets/architecture.flow")).unwrap();
    let xml = drawio(&d);
    assert_eq!(
        xml.matches(" vertex=\"1\"").count(),
        d.groups.len() + d.nodes.len()
    );
    assert_eq!(xml.matches("relative=\"1\"").count(), d.edges.len());
    assert!(xml.contains("parent=\"group:전용\""));
    let model: serde_json::Value = serde_json::from_str(&ir(&d)).unwrap();
    assert_eq!(model["schema"], "drawio-skill/diagram-ir/v1");
    assert_eq!(model["nodes"][2]["properties"]["owner"], "분석 운영팀");
    assert_eq!(model["edges"][1]["kind"], "async");
    assert_eq!(model["edges"][1]["target"], "분석");
}

#[test]
fn parallel_edges_and_data_are_not_markup() {
    let d = parse(
        r#"flow "A & B" {
      start a "<script>"
      end b "닫기"
      a -> b when "편집 \"1\""
      a -> b when "편집 2"
      source b 9
    }"#,
    )
    .unwrap();
    let out = drawio(&d);
    assert!(!out.contains("<script>"));
    for expected in [
        "&lt;script&gt;",
        "A &amp; B",
        "&quot;1&quot;",
        "edge:a:b:1",
        "edge:a:b:2",
        "source_line",
    ] {
        assert!(out.contains(expected));
    }
}

#[test]
fn return_path_stays_outside_the_review_step() {
    let xml = drawio(&parse(include_str!("../examples/purchase.flow")).unwrap());
    let edge = xml
        .split("source=\"반려\" target=\"요청\"")
        .nth(1)
        .unwrap()
        .split("</mxCell>")
        .next()
        .unwrap();
    assert!(edge.contains("entryX=1") && edge.contains("exitX=1"));
    assert_eq!(edge.matches("<mxPoint ").count(), 2);
}
