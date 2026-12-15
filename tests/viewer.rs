use flow_intelligence::{check, parse, render, viewer};

#[test]
fn html_contains_canonical_drawing_and_inert_review_data() {
    let mut d = parse(include_str!("../examples/easy/first.flow")).unwrap();
    let attack = "</ScRiPt><img src=x onerror=alert(1)><!-- <script>&";
    d.title = attack.into();
    d.nodes[0].label = attack.into();
    d.nodes[1].label = attack.into();
    d.nodes[2].details.push(attack.into());
    let html = viewer::html(&d);
    assert!(html.contains(&render(&d)));
    assert!(!html.contains(attack));
    assert_eq!(html.to_lowercase().matches("</script>").count(), 2);
    let raw = html
        .split_once("id=\"model\">")
        .unwrap()
        .1
        .split_once("</script>")
        .unwrap()
        .0;
    assert!(!raw.contains('<'));
    let model: serde_json::Value = serde_json::from_str(raw).unwrap();
    assert_eq!(model, serde_json::json!([d, check(&d)]));
    assert!(!model[1].as_array().unwrap().is_empty());
    assert!(html.contains("default-src 'none'"));
    assert!(!html.contains("<script src="));
}

#[test]
fn offline_reader_keeps_order_and_evidence() {
    let d = parse(include_str!("../examples/presets/architecture.flow")).unwrap();
    let html = viewer::html(&d);
    assert!(html.contains("분석 운영팀"));
    assert!(html.contains("결과 저장"));
    assert_eq!(html, viewer::html(&d));
}
