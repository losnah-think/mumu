use flow_intelligence::{Kind, analyze_flow, check, compare, drawio, ir, parse, render, source};
use serde_json::{Value, json};

const DATA: &str = include_str!("../examples/easy/dataflow.flow");
const STATES: &str = include_str!("../examples/easy/lifecycle.flow");
const TREE: &str = include_str!("../examples/easy/tree.flow");
const EVENTS: &str = include_str!("../examples/easy/timeline.flow");
const SPANS: &str = include_str!("../examples/easy/waterfall.flow");
fn model(text: &str) -> Value {
    serde_json::from_str(&ir(&parse(text).unwrap())).unwrap()
}
fn center(n: &Value) -> i64 {
    n["x"].as_i64().unwrap() + n["width"].as_i64().unwrap() / 2
}

#[test]
fn flow_modes_retain_labels_ids_groups_and_links_across_each_output() {
    for (kind, src) in [
        (Kind::Dataflow, DATA),
        (Kind::Lifecycle, STATES),
        (Kind::Tree, TREE),
        (Kind::Timeline, EVENTS),
        (Kind::Waterfall, SPANS),
        (
            Kind::Flow,
            "workflow 문서:\n  start 접수\n  검토\n  end 발송",
        ),
    ] {
        assert_eq!(source::format(src), "flow");
        let p = analyze_flow(src, "").unwrap();
        assert_eq!(p.diagram.kind, kind);
        assert!(p.warnings.is_empty(), "{kind:?} {:?}", p.warnings);
        assert_eq!(p.svg, render(&p.diagram));
        let xml = drawio(&p.diagram);
        let m = model(src);
        assert_eq!(m["metadata"]["type"], json!(kind));
        assert_eq!(m["metadata"]["groups"], json!(p.diagram.groups));
        assert_eq!(m["edges"].as_array().unwrap().len(), p.diagram.edges.len());
        let b = p.bindings.unwrap();
        for (i, n) in p.diagram.nodes.iter().enumerate() {
            assert_eq!(m["nodes"][i]["id"], n.id);
            assert_eq!(m["nodes"][i]["label"], n.label);
            assert!(xml.contains(&format!("data-model-id=\"{}\"", n.id)));
            assert!(p.svg.contains(&format!("data-id=\"{}\"", n.id)));
            assert!(b.iter().any(|s| s.kind == "node"
                && s.id == n.id
                && s.label == n.label
                && s.line == n.line));
        }
        for (i, e) in p.diagram.edges.iter().enumerate() {
            assert!(xml.contains(&format!("source=\"{}\" target=\"{}\"", e.from, e.to)));
            if !e.label.is_empty() {
                assert!(
                    b.iter()
                        .any(|s| s.kind == "edge" && s.id == i.to_string() && s.label == e.label)
                );
            }
        }
    }
    assert_eq!(
        source::format("timeline\n  title Git\n  2005 : release"),
        "mermaid"
    );
}

#[test]
fn stages_are_columns_and_lifecycle_can_return_or_terminate() {
    let n = &model(DATA)["nodes"];
    assert_eq!(center(&n[0]), center(&n[1]));
    assert!(center(&n[1]) < center(&n[2]) && center(&n[2]) < center(&n[4]));
    let d = parse(
        "dataflow 문서:\n  입력 = input 신청서\n  저장 = storage 문서함\n  입력 -> 저장: 접수 문서",
    )
    .unwrap();
    assert_eq!(d.edges[0].label, "접수 문서");
    assert!(check(&d).is_empty());
    assert!(
        check(&parse("dataflow 문서:\n  입력 = input 신청서").unwrap())
            .iter()
            .any(|w| w.code == "isolated_data")
    );
    let d=parse("lifecycle 상태:\n  a = start 신청\n  b = waiting 보완\n  c = success 승인\n  a -> b\n  b -> b \"재시도\" as retry").unwrap();
    let warnings = check(&d);
    assert!(warnings.iter().any(|w| w.code == "unreachable"));
    assert!(warnings.iter().any(|w| w.code == "no_exit"));
    assert!(!warnings.iter().any(|w| w.code == "cycle"));
}

#[test]
fn a_tree_has_exactly_one_parent_per_nonroot_and_no_sibling_edges() {
    let d = parse("tree 제품:\n  소스 = 코드:\n    a = 웹\n    b = Rust\n  문서").unwrap();
    let links: Vec<_> = d
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str()))
        .collect();
    assert_eq!(
        links,
        [("n0", "소스"), ("소스", "a"), ("소스", "b"), ("n0", "n4")]
    );
    assert!(parse("tree 제목:\n  X\n  X -> Y").is_err());
}

#[test]
fn clock_accounts_for_calendar_boundaries_time_zones_and_parallel_events() {
    let src = "timeline 장애:\n  evidence observed\n  lane 배포:\n    2024-02-29T23:59:59.250Z change 배포\n    2024-03-01T09:00:00.250+09:00 action 복원\n    2024-03-01T00:00:00.250Z alert 오류\n  lane 관제:\n    2024-03-01T00:00:03.250Z recovery 확인";
    let n = &model(src)["nodes"];
    assert_eq!(
        (center(&n[0]), center(&n[1]), center(&n[2]), center(&n[3])),
        (0, 195, 195, 780)
    );
    assert_ne!(n[1]["y"], n[2]["y"]);
    assert_eq!(n[0]["properties"]["flow.evidence"], "observed");
    let svg = render(&parse(src).unwrap());
    assert!(
        svg.contains("관측")
            && svg.contains("경과 4초")
            && svg.contains("data-min-x=\"195\" data-max-x=\"195\"")
    );
    let xml = drawio(&parse(src).unwrap());
    assert!(xml.contains("2024-02-29T23:59:59.250Z"));
}

#[test]
fn nested_spans_do_not_sum_parallel_durations_and_changes_are_visible() {
    let src = "waterfall API:\n  evidence measured\n  unit s\n  req = 0..0.3 요청:\n    a = 0.1+0.2 ok 인증\n    b = 0.1..0.2 error 검증\n  source req 1\n  style b \"#ABCDEF\" \"#001122\" \"#123456\"";
    let m = model(src);
    let n = &m["nodes"];
    assert_eq!(n[0]["properties"]["flow.duration"], "0.3");
    assert_eq!(n[1]["properties"]["flow.end"], "0.3");
    assert_eq!(n[1]["x"], n[2]["x"]);
    assert_eq!(
        (n[0]["width"].as_i64(), n[2]["width"].as_i64()),
        (Some(780), Some(260))
    );
    assert_eq!(m["edges"][1]["kind"], "contains");
    let d = parse(src).unwrap();
    let svg = render(&d);
    assert!(svg.contains("오류") && svg.contains("0.2 s") && svg.contains("#ABCDEF"));
    let changed = parse(&src.replace("0.1+0.2", "0.1+0.1")).unwrap();
    assert!(compare(&d, &changed).contains(&"시간 변경 · a".to_owned()));
    assert!(drawio(&d).contains("0.1+0.2 s"));
}

#[test]
fn timed_bindings_address_only_the_label_even_after_non_bmp_text_and_comments() {
    for (src, label) in [
        (
            "timeline 일정:\n  lane 운영:\n    사건 = 10:10 alert \"⚠️ 확인 🚥\" # 주석",
            "⚠️ 확인 🚥",
        ),
        ("waterfall 처리:\n  0..2 응답 👋:\n    0..1 검증", "응답 👋"),
    ] {
        let p = analyze_flow(src, "").unwrap();
        let b = &p.bindings.unwrap()[0];
        let line: Vec<_> = src
            .lines()
            .nth(b.line - 1)
            .unwrap()
            .encode_utf16()
            .collect();
        assert_eq!(
            String::from_utf16(&line[b.start..b.end])
                .unwrap()
                .trim_matches('"'),
            label
        );
    }
}

#[test]
fn invalid_clock_values_nesting_and_layout_fail_at_the_responsible_line() {
    for invalid in [
        "25:00",
        "12:61",
        "12:10:60",
        "12:12:12.1234",
        "12:00Z",
        "2025-02-29T15:00:00Z",
        "2025-01-01T10:10",
        "2025-05-06T00:00+25:00",
        "영어🕰️",
    ] {
        assert_eq!(
            parse(&format!("timeline x:\n  {invalid} alert 오류"))
                .unwrap_err()
                .line,
            2,
            "{invalid}"
        );
    }
    for invalid in [
        "-1..2",
        "1..0",
        "0+-1",
        "0..1.0001",
        "0..NaN",
        "0..9e99",
        "0..inf",
        "0..",
        "0..1..2",
        "0++1",
    ] {
        assert_eq!(
            parse(&format!("waterfall x:\n  {invalid} 시간"))
                .unwrap_err()
                .line,
            2,
            "{invalid}"
        );
    }
    for src in [
        "waterfall x:\n  0..5 실행:\n    3..6 초과",
        "waterfall x:\n  0..5 실행\n    3..5 들여쓰기",
        "timeline x:\n  12:00 배포\n  2024-01-01T10:00Z 감지",
        "timeline x:\n  12:00 감지\n  position n1 100 100",
        "dataflow x:\n  stage 처리:\n    입력 -> 저장",
        "waterfall x:\n  0..5 실행\n  unit s",
    ] {
        assert_eq!(parse(src).unwrap_err().line, 3, "{src}");
    }
}
