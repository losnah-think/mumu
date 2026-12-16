//! Quality gates use fresh user-shaped input (including escapes and changed
//! topology). No upstream example or precomputed report is required.
use flow_intelligence::{
    drawio_import, parse,
    quality::{audit, audit_with_lines},
};
use serde_json::Value;

fn report(src: &str) -> Value {
    audit(&parse(src).unwrap(), "standard").unwrap()
}
fn issue<'a>(r: &'a Value, code: &str) -> &'a Value {
    r["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["code"] == code)
        .unwrap_or_else(|| panic!("{code} missing in {r}"))
}

#[test]
fn profiles_gate_warnings_while_recommendations_remain_informational() {
    let d = parse("architecture 복제:\n  service a \"검토기\"\n  service b \"검토기\"").unwrap();
    let ordinary = audit(&d, "standard").unwrap();
    assert_eq!(ordinary["passed"], true);
    assert_eq!(ordinary["coverage"]["components"], 2);
    assert_eq!(issue(&ordinary, "disconnected")["node"], "b");
    assert_eq!(issue(&ordinary, "duplicate_label")["line"], 3);
    let strict = audit(&d, "showcase").unwrap();
    assert_eq!(strict["passed"], false);
    assert_eq!(ordinary["diagnostics"], strict["diagnostics"]);
    assert!(audit(&d, "other").is_err());
    let d = parse(
        "architecture 운영:\n  service a \"검토기\"\n  property a environment \"production\"",
    )
    .unwrap();
    let r = audit(&d, "showcase").unwrap();
    assert_eq!(r["passed"], true);
    assert_eq!(issue(&r, "missing_owner")["severity"], "recommendation");
}

#[test]
fn actual_path_can_cross_or_avoid_the_same_obstacle() {
    let src = "architecture 경로:\n  service a \"시작\"\n  service b \"도착\"\n  service c \"장애물\"\n  a -> b \"요청\"\n  position a 0 0\n  position b 500 0\n  position c 250 0";
    // A straight route is blocked, but there is room for a detour.
    assert_eq!(report(src)["errors"], 0);
    // Enclose A on all four sides without overlapping any nodes.
    // No legal side is available, so an auditable collision must remain.
    let enclosed = format!(
        "{src}\n  service top \"상단\"\n  service low \"하단\"\n  service side \"좌측\"\n  position top 0 -75\n  position low 0 75\n  position side -135 0\n  service right \"우측\"\n  position right 125 0"
    );
    let r = report(&enclosed);
    assert!(!r.to_string().contains("node_overlap"));
    let hit = issue(&r, "edge_through_node");
    assert_eq!(r["passed"], false);
    assert_eq!(hit["node"], "c");
    assert_eq!(hit["edge"], 0);
    assert_eq!(hit["line"], 5);
    assert_eq!(hit["from"], "a");
    assert_eq!(hit["to"], "b");
    assert_eq!(issue(&r, "label_on_node")["node"], "c");
    // The centerline is obstructed here too, but the renderer routes around C.
    let avoided = report(&src.replace("500 0", "0 500").replace("250 0", "0 250"));
    assert_eq!(avoided["errors"], 0, "{avoided}");
    let collision = report(&src.replace("250 0", "0 0"));
    assert_eq!(issue(&collision, "node_overlap")["relatedNode"], "a");
}

#[test]
fn overlapping_independent_paths_differ_from_a_shared_branch() {
    let src = "architecture 경로:\n  service a \"입구\"\n  service b \"출구\"\n  service c \"전송\"\n  service d \"보고\"\n  a -> b\n  c -> d\n  position a 0 0\n  position b 700 200\n  position c 200 0\n  position d 900 200";
    let hit = report(src);
    assert_eq!(issue(&hit, "shared_corridor")["relatedEdge"], 0);
    let common = report(&src.replace("c -> d", "a -> d"));
    assert!(!common.to_string().contains("shared_corridor"));
    let misplaced = report(
        "architecture 구역:\n  group g \"내부\"\n  service a \"서버\" in g\n  position a -2000 0",
    );
    assert_eq!(issue(&misplaced, "outside_group")["node"], "a");
}

#[test]
fn downward_decisions_check_actual_crossings_between_clear_nodes() {
    let source = r#"flow "지출 처리" {
    start s "접수"
    decision a "승인 여부"
    end b "지급"
    task c "정정"
    end d "보류"
    s -> a
    a -> b when "승인"
    a -> c when "반려"
    c -> d
    position s 0 -150
    position a 0 0
    position b 0 650
    position c -350 0
    position d 350 450
}"#;
    let r = report(source);
    assert_eq!(r["passed"], true);
    assert_eq!(r["warnings"], 1);
    let hit = issue(&r, "edge_crossing");
    assert_eq!(hit["edge"], 3);
    assert_eq!(hit["relatedEdge"], 1);
    assert_eq!(hit["line"], 10);
    assert_eq!(
        audit(&parse(source).unwrap(), "showcase").unwrap()["passed"],
        false
    );
    for clear in [
        source.replace("350 450", "-350 450"),
        source.replace("decision a", "task a"),
        source.replace("start s", "direction right\n    start s"),
    ] {
        assert!(!report(&clear).to_string().contains("edge_crossing"));
    }
}

#[test]
fn a_hand_placed_fork_can_share_its_initial_leg() {
    let source = r#"flow "결재" {
    start s "접수"
    decision a "승인 여부"
    end b "지급"
    end c "취소"
    s -> a
    a -> b when "승인"
    a -> c when "반려"
    position s 0 -150
    position a 0 0
    position b -250 200
    position c 250 200
}"#;
    assert_eq!(report(source)["warnings"], 0);
}

#[test]
fn a_return_cannot_retrace_its_own_submission() {
    let source = r#"flow "보완" {
    start s "요청"
    decision a "승인 여부"
    task c "정정"
    end b "지급"
    s -> c -> a
    a -> b when "승인"
    a -> c when "반려"
    position s -350 -170
    position c -350 0
    position a 0 0
    position b 0 300
}"#;
    let r = report(source);
    let hit = issue(&r, "shared_corridor");
    assert_eq!(hit["edge"], 3);
    assert_eq!(hit["relatedEdge"], 1);
    assert!(!r.to_string().contains("edge_crossing"));
}

#[test]
fn evidence_counts_do_not_claim_that_unprovided_text_was_verified() {
    let src = "architecture 처리:\n  service a \"처리\"\n  database b \"이력\"\n  a -> b\n  owner a \"운영팀\"\n  source a 1\n  source b 3";
    let d = parse(src).unwrap();
    let refs = report(src);
    assert_eq!(refs["coverage"]["sources"], 2);
    assert_eq!(refs["coverage"]["owners"], 1);
    assert!(refs["coverage"]["verified"].is_null());
    let bad = audit_with_lines(&d, "standard", &["비공개 메모".into()]).unwrap();
    assert_eq!(issue(&bad, "source_out_of_range")["node"], "b");
    assert_eq!(issue(&bad, "source_mismatch")["source"], 1);
    assert!(!bad.to_string().contains("비공개 메모"));
    let good = audit_with_lines(
        &d,
        "standard",
        &["문서 처리".into(), "검토".into(), "이력 저장".into()],
    )
    .unwrap();
    assert_eq!(good["coverage"]["verified"], 2);
    assert_eq!(good["passed"], true);
    let d = parse("waterfall 응답:\n  0..8 인증\n  source n1 1").unwrap();
    let r = audit_with_lines(&d, "standard", &["0..8 us 인증".into()]).unwrap();
    assert_eq!(issue(&r, "source_mismatch")["node"], "n1");
}

#[test]
fn malformed_graph_references_fail_before_graph_algorithms_run() {
    let mut d = parse("flow 확인:\n  start 접수\n  end 완료").unwrap();
    d.edges[0].to = "unknown".into();
    d.nodes[1].id = d.nodes[0].id.clone();
    d.nodes[0].group = Some("absent".into());
    let report = audit(&d, "standard").unwrap();
    assert_eq!(report["passed"], false);
    assert_eq!(report["coverage"]["geometryChecked"], false);
    for code in ["unknown_endpoint", "node_id", "unknown_group"] {
        assert_eq!(issue(&report, code)["severity"], "error");
    }
}

#[test]
fn foreign_keys_require_real_target_columns_and_preconditions_are_checked() {
    let src = "erd 주문:\n  table a \"구매\"\n  table b \"항목\"\n  field a \"PK id : bigint\"\n  field b \"order_id bigint pk,fk a.id\"\n  a -> b as one_to_many";
    assert_eq!(report(src)["passed"], true);
    assert_eq!(
        issue(
            &report(&src.replace("a.id", "a.missing")),
            "unknown_foreign_key"
        )["node"],
        "b"
    );
    let dup = report(&format!("{src}\n  field b \"order_id bigint\""));
    assert_eq!(issue(&dup, "duplicate_field")["node"], "b");
    let r = report(
        "flow 검토:\n  start 접수\n  if 필요:\n    확인 = 검토\n  발송 = end 전송\n  require 발송 after 확인",
    );
    assert_eq!(issue(&r, "bypassed_prerequisite")["node"], "발송");
}

#[test]
fn generated_sources_round_trip_exactly_through_xml_and_svg_for_all_17_types() {
    for seed in [3, 7, 11, 17, 23] {
        let name = format!("업무 {seed} & <{seed}> 🐟");
        let mut sources = vec![
            format!("flow {name}:\n  start 등록\n  검토 {seed}\n  end 완료"),
            format!("mindmap {name}:\n  디자인:\n    웹 {seed}\n    앱 {seed}"),
            format!("tree {name}:\n  디자인:\n    웹 {seed}\n    앱 {seed}"),
            format!(
                "sequence {name}:\n  A -> B: 요청 {seed}\n  B -> B: 처리 {seed}\n  B -> A: 결과 {seed}"
            ),
            format!(
                "timeline {name}:\n  lane 관제:\n    08:{seed:02} alert 장애 {seed}\n    09:{seed:02} recovery 복구 {seed}"
            ),
            format!(
                "waterfall {name}:\n  0..100 처리 {seed}:\n    0..{seed} 확인\n    {seed}..100 반영"
            ),
            format!(
                "lifecycle {name}:\n  a = start 대기\n  b = success 완료\n  a -> b: 승인 {seed}"
            ),
            format!(
                "dataflow {name}:\n  stage 수집:\n    a = input 자료 {seed}\n  stage 저장:\n    b = database 저장소\n  a -> b: 가공본"
            ),
            format!(
                "swimlane {name}:\n  lane l \"승인 부서\"\n  start a \"요청 {seed}\" in l\n  end b \"완료\" in l\n  a -> b"
            ),
        ];
        for (kind, a, b) in [
            ("architecture", "frontend", "service"),
            ("erd", "table", "entity"),
            ("class", "class", "interface"),
            ("network", "router", "server"),
            ("ml", "input", "output"),
            ("c4", "person", "system"),
            ("sysml", "block", "port"),
            ("bpmn", "start", "end"),
        ] {
            sources.push(format!("{kind} {name}:\n  {a} 출발{seed} \"접수 {seed}\"\n  {b} 도착{seed} \"발행 {seed}\"\n  출발{seed} -> 도착{seed} \"단계 {seed}\""));
        }
        assert_eq!(sources.len(), 17);
        for src in sources {
            let p = report(&src);
            assert_eq!(p["passed"], true, "{src} {p}");
            for xml in [
                drawio_import::export(&src).unwrap(),
                drawio_import::svg(&src).unwrap(),
            ] {
                let pages = drawio_import::import(&xml).unwrap();
                assert_eq!(pages.len(), 1);
                assert_eq!(pages[0].flow, src);
                assert_eq!(report(&pages[0].flow), p);
            }
        }
    }
}

#[test]
fn browser_exchange_checks_supplied_evidence_and_duplicate_edge_indices_are_exact() {
    let src = "architecture 문서:\n  service a \"신청\"\n  service b \"분석\"\n  service c \"반송\"\n  a -> b -> a -> b -> c\n  source a 1";
    let input = serde_json::to_string(&(src, ["신청서 기록"])).unwrap();
    let r = flow_intelligence::exchange("showcase", &input).unwrap();
    assert_eq!(r["coverage"]["verified"], 1);
    assert_eq!(issue(&r, "duplicate_edge")["edge"], 2);
    let implicit = report("flow \"임시\" {\n  task a \"요청\"\n  task b \"결과\"\n  a -> b\n}");
    assert_eq!(issue(&implicit, "dead_end")["severity"], "warning");
    let explicit = report("flow 검토:\n  start 신청\n  확인");
    assert_eq!(issue(&explicit, "dead_end")["severity"], "error");
}

#[test]
fn separate_labeled_routes_keep_their_own_direction_and_text() {
    for direction in ["down", "up", "left", "right"] {
        let src = format!(
            "architecture 메시지:\n  direction {direction}\n  service a \"신청 프로세스\"\n  service b \"인증 프로세스\"\n  a -> b \"확인\" as sync\n  a -> b \"통지\" as async\n  b -> a \"응답\" as return"
        );
        let d = parse(&src).unwrap();
        let r = audit(&d, "showcase").unwrap();
        assert_eq!(r["passed"], true, "{direction} {r}");
        let svg = flow_intelligence::render(&d);
        for label in ["확인", "통지", "응답"] {
            assert!(svg.contains(&format!("data-flow-label=\"{label}\"")));
        }
        assert_eq!(svg.matches("marker-end=").count(), 3);
        assert_eq!(d.edges[2].from, "b");
    }
}
