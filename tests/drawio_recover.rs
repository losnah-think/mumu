use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::DeflateEncoder};
use flow_intelligence::{
    drawio_import::{MAX_BYTES, export, import, recover, update},
    parse,
};
use std::io::Write;

const CELLS: &str = r#"
    <mxCell id="0"/><mxCell id="1" parent="0"/>
    <mxCell id="a" vertex="1" value="접수" parent="1"/>
    <object id="b" label="검토" link="https://example.invalid/"><mxCell vertex="1" parent="1" style="html=1;"/></object>
    <mxCell id="e" edge="1" value="전달" source="a" target="b"/>
"#;

fn model(cells: &str) -> String {
    format!("<mxGraphModel><root>{cells}</root></mxGraphModel>")
}

fn deflate(plain: &str) -> String {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(plain.as_bytes()).unwrap();
    STANDARD.encode(encoder.finish().unwrap())
}

#[test]
fn recovery_isolates_bad_pages_and_never_authorizes_original_updates() {
    let good = model(CELLS);
    let bad_attrs = good.replace("value=\"접수\"", "value='오류' value='둘'");
    let bad_tag = good.replace("</object>", "</oops>");
    let xml = format!(
        r#"<mxfile>
        <diagram name="첫 쪽">{good}</diagram>
        <diagram name="잘못된 속성">{bad_attrs}</diagram>
        <diagram name="태그 불일치">{bad_tag}</diagram>
        <diagram name="손상">!invalid!</diagram>
        <diagram name="빈 쪽"/>
        <diagram name="마지막">{}</diagram>
    </mxfile>"#,
        deflate(&good)
    );
    assert!(import(&xml).is_err());
    let recovered = recover(&xml).unwrap();
    assert_eq!(recovered.len(), 6);
    assert_eq!(recovered[1].name, "잘못된 속성");
    assert_eq!(recovered[2].name, "태그 불일치");
    for p in &recovered[1..4] {
        assert!(p.flow.is_empty());
        assert!(p.warnings.iter().any(|w| w.contains("원본 보존")));
    }
    assert_eq!(recovered[3].warnings, ["압축 해제 실패 · 원본 보존"]);
    assert_eq!(recovered[4].warnings, ["빈 페이지"]);
    for i in [0, 5] {
        let graph = parse(&recovered[i].flow).unwrap();
        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.edges[0].label, "전달");
    }
    assert!(update(&xml, &recovered).is_err());
}

#[test]
fn duplicate_ids_are_not_guessed_and_orphan_references_are_skipped() {
    let extra = r#"
        <mxCell id="x" vertex="1" value="첫 후보"/>
        <mxCell id="x" vertex="1" value="다른 후보"/>
        <mxCell id="unclear" edge="1" source="x" target="b"/>
        <mxCell vertex="1" value="식별자 누락"/>
    "#;
    let mixed = model(&format!("{CELLS}{extra}"));
    let only_bad = model(extra);
    let xml = format!("<mxfile><diagram>{mixed}</diagram><diagram>{only_bad}</diagram></mxfile>");
    assert!(import(&xml).is_err());
    let pages = recover(&xml).unwrap();
    assert_eq!(pages.len(), 2);
    let graph = parse(&pages[0].flow).unwrap();
    assert_eq!(graph.nodes.len(), 5);
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(graph.edges[0].from, "a");
    for word in ["중복", "ID 누락", "선 1개", "셀 3개 임시 ID"] {
        assert!(pages[0].warnings.iter().any(|w| w.contains(word)));
    }
    let isolated = parse(&pages[1].flow).unwrap();
    assert_eq!(
        isolated
            .nodes
            .iter()
            .map(|n| n.label.as_str())
            .collect::<Vec<_>>(),
        ["첫 후보", "다른 후보", "식별자 누락"]
    );
    assert!(isolated.edges.is_empty());
    assert!(
        isolated
            .nodes
            .iter()
            .all(|n| n.id != "x" && n.group.is_none())
    );
    assert!(pages[1].warnings.iter().any(|w| w.contains("원본 보존")));
    assert!(update(&xml, &pages).is_err());
}

#[test]
fn temporary_ids_cannot_capture_existing_or_unresolved_references() {
    let xml = model(
        r#"
        <mxCell vertex="1" value="단독"/>
        <mxCell id="recovered1" vertex="1" value="정상"/>
        <mxCell id="x" vertex="1" value="정상 둘"/>
        <mxCell edge="1" source="recovered1" target="x" value="안전한 연결"/>
        <mxCell id="e2" edge="1" source="recovered2" target="x"/>
        <mxCell id="e3" edge="1" source="x"/>
        <mxCell id="child" vertex="1" value="하위" parent="recovered3"/>
    "#,
    );
    assert!(import(&xml).is_err());
    let pages = recover(&xml).unwrap();
    let graph = parse(&pages[0].flow).unwrap();
    assert_eq!(graph.nodes.len(), 4);
    assert_eq!(graph.nodes[0].id, "recovered4");
    assert_eq!(graph.nodes[0].label, "단독");
    assert!(graph.groups.is_empty());
    assert_eq!(graph.edges.len(), 1);
    assert_eq!(graph.edges[0].from, "recovered1");
    assert_eq!(graph.edges[0].to, "x");
    assert_eq!(graph.edges[0].label, "안전한 연결");
    assert!(pages[0].warnings.iter().any(|w| w.contains("선 2개 제외")));
    assert!(update(&xml, &pages).is_err());
}

#[test]
fn fragments_and_abbreviated_captions_are_marked_without_changing_strict_behavior() {
    let long = "검".repeat(300);
    let cells = CELLS.replace("검토", &long).replace("전달", &long);
    for fragment in [
        cells.clone(),
        format!("\u{feff}<?xml version='1.0'?><!--수신--><root>{cells}</root>"),
        format!("<mxfile><diagram>{cells}</diagram></mxfile>"),
        format!("<diagram name='외부 페이지'>{cells}</diagram>"),
    ] {
        assert!(import(&fragment).is_err());
        let pages = recover(&fragment).unwrap();
        let page = &pages[0];
        let graph = parse(&page.flow).unwrap();
        assert_eq!(graph.nodes.len(), 2);
        assert_eq!(graph.nodes[1].label.chars().count(), 200);
        assert!(graph.nodes[1].label.ends_with('…'));
        assert_eq!(graph.edges[0].label, graph.nodes[1].label);
        assert!(page.warnings.iter().any(|w| w.contains("XML 조각")));
        assert!(page.warnings.iter().any(|w| w.contains("2개 축약")));
        assert!(!page.flow.contains("example.invalid"));
        assert!(update(&fragment, &pages).is_err());
    }
    let original = export("flow \"전체\" {\n    task a \"보존\"\n}").unwrap();
    assert_eq!(
        serde_json::to_value(recover(&original).unwrap()).unwrap(),
        serde_json::to_value(import(&original).unwrap()).unwrap()
    );
}

#[test]
fn malformed_envelopes_and_decompression_budget_remain_hard_failures() {
    for invalid in [
        "<mxfile><diagram>",
        "<mxfile><diagram/></wrong>",
        "<svg><script>text</script></svg>",
        "<!DOCTYPE mxfile [<!ENTITY x 'foo'>]><mxfile><diagram/></mxfile>",
        "<section><mxCell vertex='1'/></section>",
        &" ".repeat(MAX_BYTES + 1),
    ] {
        assert!(recover(invalid).is_err());
    }
    let packed = deflate(&"A".repeat(MAX_BYTES / 2 + 1));
    let xml = format!("<mxfile><diagram>{packed}</diagram><diagram>{packed}</diagram></mxfile>");
    assert!(recover(&xml).unwrap_err().contains("8 MiB"));
    let nodes: String = (1..=257)
        .map(|id| format!("<mxCell id='x{id}' vertex='1'/>"))
        .collect();
    let xml = format!(
        "<mxfile><diagram>{}</diagram><diagram>{}</diagram></mxfile>",
        model(&nodes),
        model(CELLS)
    );
    let pages = recover(&xml).unwrap();
    assert!(pages[0].flow.is_empty());
    assert!(pages[0].warnings.iter().any(|w| w.contains("한도 초과")));
    assert!(parse(&pages[1].flow).is_ok());
}
