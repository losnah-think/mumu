use flow_intelligence::{archify, archify_export::export, parse};
use serde_json::Value;
use std::collections::HashMap;

const TIMED: &str = "timeline 변경:\n  evidence observed\n  2026-01-03T08:04:00+09:00 change 시작\n  2026-01-03T08:05:00+09:00 recovery 복구";
fn label_graph(d: &flow_intelligence::Diagram) -> Vec<(&str, &str, &str)> {
    let labels: HashMap<_, _> = d.nodes.iter().map(|n| (&n.id, n.label.as_str())).collect();
    let mut out: Vec<_> = d
        .edges
        .iter()
        .map(|e| (labels[&e.from], labels[&e.to], e.label.as_str()))
        .collect();
    out.sort();
    out
}

#[test]
fn all_archify_types_preserve_the_graph() {
    for (kind, text) in [
        ("workflow", include_str!("../examples/easy/first.flow")),
        ("workflow", include_str!("../examples/easy/loop.flow")),
        (
            "architecture",
            include_str!("../examples/easy/architecture.flow"),
        ),
        ("dataflow", include_str!("../examples/easy/dataflow.flow")),
        ("sequence", include_str!("../examples/easy/messages.flow")),
        ("tree", include_str!("../examples/easy/tree.flow")),
        ("tree", include_str!("../examples/easy/topics.flow")),
        ("lifecycle", include_str!("../examples/easy/lifecycle.flow")),
        ("waterfall", include_str!("../examples/easy/waterfall.flow")),
        ("timeline", TIMED),
        ("class", include_str!("../examples/presets/class.flow")),
        ("erd", include_str!("../examples/presets/erd.flow")),
    ] {
        let d = parse(text).unwrap();
        let raw = export(&d).unwrap();
        let candidate: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(candidate["diagram_type"], kind);
        let restored = archify::import(&raw).unwrap_or_else(|e| panic!("{kind}: {e}"));
        let restored = parse(&restored.flow).unwrap();
        assert_eq!(d.nodes.len(), restored.nodes.len());
        assert_eq!(label_graph(&d), label_graph(&restored), "{kind}");
    }
}
#[test]
fn clock_only_is_not_an_absolute_timestamp() {
    let d = parse(include_str!("../examples/easy/timeline.flow")).unwrap();
    assert!(export(&d).unwrap_err().contains("ISO 8601"));
    let iso: Value = serde_json::from_str(&export(&parse(TIMED).unwrap()).unwrap()).unwrap();
    assert_eq!(iso["events"][0]["at"], "2026-01-03T08:04:00+09:00");
    assert_eq!(iso["meta"]["evidence"], "observed");
}

#[test]
fn retry_rail_leaves_the_forward_path_contiguous() {
    for text in [
        include_str!("../examples/easy/purchase.flow"),
        include_str!("../examples/purchase.flow"),
    ] {
        let d = parse(text).unwrap();
        let raw = export(&d).unwrap();
        let candidate: Value = serde_json::from_str(&raw).unwrap();
        let nodes = candidate["nodes"].as_array().unwrap();
        let column = |label: &str| {
            nodes.iter().find(|n| n["label"] == label).unwrap()["col"]
                .as_u64()
                .unwrap()
        };
        assert_eq!(column("발주서 생성") + 1, column("처리 완료"));
        assert!(column("반려 사유 작성") > column("처리 완료"));
        assert_eq!(
            label_graph(&d),
            label_graph(&parse(&archify::import(&raw).unwrap().flow).unwrap())
        );
    }
}
