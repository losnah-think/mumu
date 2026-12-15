use flow_intelligence::{
    Kind,
    archify::{import, recover, update},
    parse,
};
use serde_json::json;

#[test]
fn nonstandard_links_trigger_recovery_instead_of_disappearing() {
    let mut doc = json!({"diagram_type":"architecture","meta":{"title":"서비스"},
        "components":[{"id":"a","label":"앱","type":"frontend"},{"id":"b","label":"API","type":"backend"}],
        "connections":[],"edges":[{"source":"a","target":{"id":"b"},"name":"호출"}]});
    let raw = doc.to_string();
    assert!(import(&raw).is_err());
    let p = recover(&raw).unwrap();
    let d = parse(&p.flow).unwrap();
    assert_eq!(d.kind, Kind::Architecture);
    assert_eq!(d.edges.len(), 1);
    assert_eq!(
        (
            &d.edges[0].from[..],
            &d.edges[0].to[..],
            &d.edges[0].label[..]
        ),
        ("a", "b", "호출")
    );
    assert!(update(&raw, &p.flow).is_err());
    assert!(p.warnings.iter().any(|s| s.contains("읽기 전용")));
    doc["edges"][0]["name"] = json!(" ");
    doc["edges"][0]["label"] = json!("\t ");
    let p = recover(&doc.to_string()).unwrap();
    assert_eq!(parse(&p.flow).unwrap().edges[0].label, "");
    assert!(p.warnings.join(" ").contains("연결 이름 제외 1개"));
    doc["edges"] = json!([]);
    assert!(import(&doc.to_string()).is_ok());
}

#[test]
fn aliases_recover_without_inventing_ids_or_connections() {
    let doc = json!({"diagram_type":"custom","title":"연계",
        "nodes":[{"id":1,"name":"첫째"},{"id":"out-1"},{"id":"dup","name":"가"},{"id":"dup","name":"나"},{"text":"독립"},null],
        "links":[{"source":1,"target":"out-1","text":"전송"},{"source":"dup","target":1},
        {"source":"독립","target":"out-1"},{"source":1,"target":"missing"},{"from":1,"source":"out-1","target":"out-1"}]});
    let p = recover(&doc.to_string()).unwrap();
    let d = parse(&p.flow).unwrap();
    assert_eq!(d.title, "연계");
    assert_eq!(
        d.nodes.iter().map(|n| n.label.as_str()).collect::<Vec<_>>(),
        ["첫째", "out-1", "가", "나", "독립"]
    );
    assert_eq!(d.edges.len(), 1);
    assert_eq!(d.edges[0].from, d.nodes[0].id);
    assert_eq!(d.edges[0].to, d.nodes[1].id);
    assert_eq!(d.edges[0].label, "전송");
    let notes = p.warnings.join(" / ");
    for warning in [
        "중복 ID 노드 분리 2개",
        "임시 ID 적용 1개",
        "ID 표시 1개",
        "연결 제외 4개",
        "노드 제외 1개",
    ] {
        assert!(notes.contains(warning), "{warning} · {notes}");
    }
}

#[test]
fn hierarchy_and_bad_time_modes_keep_the_known_graph_only() {
    let doc = json!({"diagram_type":"waterfall","spans":[
        {"id":"x","name":"결제","parent":"root"},{"id":"root","name":"구매"},{"id":"y","name":"재시도","parent":"missing"}]});
    let p = recover(&doc.to_string()).unwrap();
    let d = parse(&p.flow).unwrap();
    assert_eq!(d.nodes.len(), 3);
    assert_eq!(d.edges.len(), 1);
    assert_eq!(d.edges[0].from, "root");
    assert_eq!(d.edges[0].to, "x");
    assert!(p.warnings.join(" ").contains("상위 항목"));
}

#[test]
fn duplicate_keys_unrelated_documents_and_oversized_graphs_stay_closed() {
    for bad in [
        r#"{"nodes":[{"id":"a","\u0069d":"b"}]}"#,
        r#"{"cards":[{"id":"a"}]}"#,
        r#"{"nodes":[null,{},false]}"#,
        "null",
        "{}",
        "{",
    ] {
        assert!(recover(bad).is_err(), "{bad}");
    }
    assert!(recover(&json!({"nodes":vec![json!({"id":"a"});257]}).to_string()).is_err());
    let hostile = json!({"diagram_type":"alien","components":[
       {"id":"ext","name":"<script> \"Hi\"\n  task other \"bad\"","href":"https://unrelated.invalid/","command":"UNTRUSTED"},
       {"id":"other","name":"내부"}],
       "connections":[{"from":"ext","to":"other","label":"승인"}]});
    let p = recover(&hostile.to_string()).unwrap();
    let d = parse(&p.flow).unwrap();
    assert_eq!(d.nodes.len(), 2);
    assert_eq!(d.edges.len(), 1);
    assert!(!p.flow.contains("UNTRUSTED") && !p.flow.contains("unrelated.invalid"));
    assert!(!flow_intelligence::render(&d).contains("<script>"));
}
