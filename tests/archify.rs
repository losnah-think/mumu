use flow_intelligence::{archify, exchange, parse};
use serde_json::{Value, json};

#[test]
fn original_properties_and_quoted_text_survive_non_fixture_label_and_edge_edits() {
    let candidate = json!({
       "schema_version":1, "diagram_type":"architecture",
       "meta":{"title":"기관","output":"unused.html","viewBox":[1200,800]},
       "components":[
         {"id":"gw-1","type":"security","label":"신청 \"확인\"","pos":[80,80],"size":[100,60],"brand":"rust"},
         {"id":"flow_item_0","type":"database","label":"신청 \"확인\"","pos":[280,80],"size":[100,60]}
       ],
       "connections":[{"id":"write","from":"gw-1","to":"flow_item_0","label":"승인","via":[[180,82]]}],
       "cards":{"gw-1":{"title":"유지"}}
    });
    let raw = candidate.to_string();
    let page = archify::import(&raw).unwrap();
    assert_eq!(archify::update(&raw, &page.flow).unwrap(), raw);
    let new = page
        .flow
        .replacen(r#"신청 \"확인\""#, r#"민원 #1 \"검토\""#, 1)
        .replace("\"승인\"", "\"기록\"");
    let changed: Value = serde_json::from_str(&archify::update(&raw, &new).unwrap()).unwrap();
    let mut expected = candidate;
    expected["components"][0]["label"] = json!("민원 #1 \"검토\"");
    expected["connections"][0]["label"] = json!("기록");
    assert_eq!(changed, expected);
    let invalid = new.replace("    security", "    client");
    assert!(archify::update(&raw, &invalid).is_err());
    let changed = new.replace("flow_item_0 -> flow_item_1", "flow_item_1 -> flow_item_0");
    assert!(archify::update(&raw, &changed).is_err());
}

#[test]
fn malformed_or_ambiguous_sources_never_create_an_unrelated_diagram() {
    let mut d = json!({"diagram_type":"tree","meta":{"title":"부분 조직도"},
        "nodes":[{"id":"a","label":"A"},{"id":"b","label":"B","parent":"a"}]});
    for parent in ["b", "absent", ""] {
        d["nodes"][1]["parent"] = json!(parent);
        assert!(archify::import(&d.to_string()).is_err());
    }
    let mut d = json!({"diagram_type":"architecture","meta":{"title":"예제"},
        "components":[{"id":"a","label":"A","type":"backend"},{"id":"b","label":"B","type":"frontend"}],
        "connections":[{"from":"a","to":"x"}]});
    assert!(archify::import(&d.to_string()).is_err());
    d["connections"][0]["to"] = json!("b");
    d["components"][0]["id"] = json!("b");
    assert!(archify::import(&d.to_string()).is_err());
    d["components"][0]["id"] = json!("a");
    d["components"][0]["type"] = json!("gateway a \"x\"\n    task");
    assert!(archify::import(&d.to_string()).is_err());
    assert!(exchange("archify", "{").is_err());
    assert!(exchange("archify-update", "[]").is_err());
    assert!(exchange("arbitrary-program", "").is_err());
}

#[test]
fn separate_real_order_from_source_order_in_time_and_tree_updates() {
    let doc=json!({"diagram_type":"waterfall","meta":{"title":"로그","unit":"ms","evidence":"measured"},
        "spans":[{"id":"write","parent":"txn","start":5,"duration":6,"name":"기록","status":"error"},
                 {"id":"txn","start":2,"end":13,"name":"총괄"}]}).to_string();
    let pages = exchange("archify", &doc).unwrap();
    let new = pages[0]["flow"]
        .as_str()
        .unwrap()
        .replace("기록", "새 기록");
    let updated = exchange("archify-update", &json!([doc, new]).to_string()).unwrap();
    let result: Value = serde_json::from_str(updated["content"].as_str().unwrap()).unwrap();
    assert_eq!(result["spans"][0]["name"], "새 기록");
    assert_eq!(result["spans"][1]["name"], "총괄");
    let d = parse(&new).unwrap();
    assert_eq!(d.nodes[0].id, "txn");
    assert!(archify::update(&doc, &new.replace("5+6", "5+7")).is_err());
    let tree = json!({"diagram_type":"tree","meta":{"title":"표지"},
        "nodes":[{"id":"a","label":"서울"},{"id":"b","parent":"a","label":"분소"}]})
    .to_string();
    let edit = archify::import(&tree).unwrap().flow.replace("서울", "본사");
    let next: Value = serde_json::from_str(&archify::update(&tree, &edit).unwrap()).unwrap();
    assert_eq!(next["meta"]["title"], "표지");
    assert_eq!(next["nodes"][0]["label"], "본사");
}

#[test]
fn audit_checks_normalized_ids_parallel_edges_and_source_specific_fields() {
    let mut doc = json!({"diagram_type":"architecture","meta":{"title":"검증","subtitle":"보관"},
        "components":[{"id":"flow_item_1","type":"backend","label":"승인","sublabel":"설명","pos":[100,100]},
                      {"id":"relay-23","type":"backend","label":"승인"}],
        "connections":[{"from":"flow_item_1","to":"relay-23","label":"요청","role":"return"},
                       {"from":"flow_item_1","to":"relay-23","label":"반려","variant":"security"}],
        "cards":[{"title":"기록"}]});
    let report = archify::audit(&doc.to_string()).unwrap();
    assert_eq!(report["issues"], json!([]));
    assert_eq!(report["matchedNodes"], 2);
    assert_eq!(report["matchedEdges"], 2);
    let original_only = report["preservedOnly"].to_string();
    for field in ["pos", "role", "cards", "subtitle"] {
        assert!(original_only.contains(field));
    }
    assert!(!original_only.contains("sublabel"));
    assert!(!original_only.contains("variant"));

    // Malformed optional fields are silently skipped by the permissive importer.
    // Counts still match; the audit must not report a successful migration.
    doc["components"][1]["sublabel"] = json!(123);
    doc["connections"][1]["label"] = json!({"text":"반려"});
    let report = archify::audit(&doc.to_string()).unwrap();
    assert_eq!(
        (report["nodes"].as_u64(), report["edges"].as_u64()),
        (Some(2), Some(2))
    );
    assert_eq!(report["matchedNodes"], 1);
    assert_eq!(report["matchedEdges"], 1);
    assert_eq!(report["issues"].as_array().unwrap().len(), 2);
}

#[test]
fn audit_validates_nested_parent_links_times_and_evidence() {
    let mut wf = json!({"diagram_type":"waterfall","meta":{"title":"실측","unit":"us","evidence":"measured"},
        "spans":[{"id":"1-a","parent":"txn","start":0.2,"duration":0.1,"name":"기록","status":"error"},
                 {"id":"txn","start":0.1,"end":0.3,"name":"총괄"}]});
    assert_eq!(
        archify::audit(&wf.to_string()).unwrap(),
        json!({"nodes":2,"matchedNodes":2,"edges":1,"matchedEdges":1,"issues":[],"preservedOnly":[]})
    );
    wf["meta"].as_object_mut().unwrap().remove("evidence");
    let report = archify::audit(&wf.to_string()).unwrap();
    assert_eq!(report["matchedNodes"], 0);
    assert!(report["issues"].to_string().contains("evidence"));

    let timeline = json!({"diagram_type":"timeline","meta":{"title":"결제","evidence":"observed","timezone":"Asia/Seoul"},
        "lanes":[{"id":"audit","label":"변경"}],
        "events":[{"id":"lane1","lane":"audit","at":"2026-12-15T12:10:00+09:00","kind":"alert","title":"지연"}]});
    let report = archify::audit(&timeline.to_string()).unwrap();
    assert_eq!(report["matchedNodes"], 1);
    assert!(report["preservedOnly"].to_string().contains("timezone"));
}

#[test]
#[ignore = "Requires the optional pinned local Archify examples"]
fn audit_original_archify_examples() {
    let mut count = 0;
    for entry in std::fs::read_dir(".tools/archify/archify/examples").unwrap() {
        let path = entry.unwrap().path();
        if !path.to_string_lossy().ends_with(".json") {
            continue;
        }
        let raw = std::fs::read_to_string(&path).unwrap();
        let d: Value = serde_json::from_str(&raw).unwrap();
        if !d["diagram_type"].is_string() || d["diagram_type"] == "explainer" {
            continue;
        }
        let report = archify::audit(&raw).unwrap_or_else(|e| panic!("{path:?} · {e}"));
        assert_eq!(report["issues"], json!([]), "{path:?}");
        assert_eq!(report["matchedNodes"], report["nodes"], "{path:?}");
        assert_eq!(report["matchedEdges"], report["edges"], "{path:?}");
        assert!(
            !report["preservedOnly"].as_array().unwrap().is_empty(),
            "{path:?}"
        );
        count += 1;
    }
    assert_eq!(count, 33);
}

#[test]
fn audit_reports_structured_members_and_keeps_parameterless_methods() {
    let doc = json!({"diagram_type":"class","meta":{"title":"도메인"},
        "types":[{"id":"flight","kind":"class","label":"예약",
            "attributes":[{"name":"seat","type":"String","visibility":"private"}],
            "methods":[{"name":"cancel"},{"name":"price","returns":"Money","static":true}]}]});
    let raw = doc.to_string();
    let flow = archify::import(&raw).unwrap().flow;
    let graph = parse(&flow).unwrap();
    assert_eq!(
        graph.nodes[0].details,
        ["- seat : String", "cancel()", "price() : Money"]
    );
    let report = archify::audit(&raw).unwrap();
    assert_eq!(report["matchedNodes"], 1);
    assert!(report["preservedOnly"].to_string().contains("메서드"));
    let draft: Value =
        serde_json::from_str(&flow_intelligence::archify_export::export(&graph).unwrap()).unwrap();
    assert_eq!(draft["types"][0]["methods"][1]["returns"], "Money");
}

#[test]
fn only_edited_json_tokens_change_even_with_bom_crlf_and_long_numbers() {
    let raw = concat!(
        "\u{feff} \r\n{\r\n\t",
        r#""meta" : {"title":"제목","raw":[null,1e+33,-0,0.12345678901234567890123456789,true,{"label":"같음"}]}, "#,
        "\r\n",
        r#""diagram_type":"architecture","sequence":1234567890123456789012345678901234567890,"#,
        r#""components":[{"id":"a", "type":"backend", "l\u0061bel" : "\uac19\uc74c"},"#,
        r#"{"id":"b","type":"database","label":"같음"}],"#,
        r#""connections":[{"from":"a","to":"b","label":"기록","note":"\ud83e\udded\/escaped"}]}"#,
        "\r\n"
    );
    let flow = archify::import(raw).unwrap().flow;
    let edit = flow
        .replace("제목", "변경")
        .replacen("같음", r#"새 \"이름\""#, 1)
        .replace("기록", "저장");
    let expected = raw
        .replace("제목", "변경")
        .replace(r#"\uac19\uc74c"#, r#"새 \"이름\""#)
        .replace("기록", "저장");
    assert_eq!(archify::update(raw, &edit).unwrap(), expected);
}

#[test]
fn label_insertion_and_removal_avoid_rewriting_siblings() {
    for (edge, expected) in [
        (
            r#"{"label":"기록", "from":"a","to":"b"}"#,
            r#"{ "from":"a","to":"b"}"#,
        ),
        (
            r#"{"from":"a", "label":"기록","to":"b"}"#,
            r#"{"from":"a","to":"b"}"#,
        ),
        (
            r#"{"from":"a","to":"b", "label":"기록"}"#,
            r#"{"from":"a","to":"b"}"#,
        ),
        (
            r#"{"from":"a","to":"b"  }"#,
            r#"{"from":"a","to":"b","label":"추가"  }"#,
        ),
    ] {
        let raw = format!(
            r#"{{"diagram_type":"architecture","meta":{{"title":"원본","data":1.02000000}},"components":[{{"id":"a","type":"backend","label":"A"}},{{"id":"b","type":"database","label":"B"}}],"connections":[{edge}]}}"#
        );
        let flow = archify::import(&raw).unwrap().flow;
        let edit = if edge.contains("기록") {
            flow.replace(" \"기록\"", "")
        } else {
            flow.replace("a -> b", "a -> b \"추가\"")
        };
        assert_eq!(
            archify::update(&raw, &edit).unwrap(),
            raw.replace(edge, expected)
        );
    }
}

#[test]
fn duplicate_keys_in_unrelated_objects_are_ambiguous_even_when_escaped() {
    let raw = r#"{"diagram_type":"tree","meta":{"title":"원본"},"nodes":[{"id":"r","label":"대표"}],"unknown":[{"id":1,"\u0069d":2}]}"#;
    let valid = raw.replace(r#","\u0069d":2"#, "");
    let flow = archify::import(&valid).unwrap().flow;
    assert!(archify::import(raw).unwrap_err().contains("중복"));
    assert!(archify::update(raw, &flow).is_err());
    assert!(archify::update(raw, &flow.replace("대표", "수정")).is_err());
}
