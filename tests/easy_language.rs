//! Acceptance tests for the public .flow entry points, independent of the parser internals.
use flow_intelligence::{Diagram, Kind, analyze_flow, drawio, ir, parse, render, source};
use serde_json::{Value, json};
use std::collections::HashMap;

const PURCHASE: &str = include_str!("../examples/easy/purchase.flow");
const LOOP: &str = include_str!("../examples/easy/loop.flow");
const SEQUENCE: &str = include_str!("../examples/easy/messages.flow");
const TOPICS: &str = include_str!("../examples/easy/topics.flow");
const ARCH: &str = include_str!("../examples/easy/architecture.flow");

// Match directed multisets by visible label, independently of generated node IDs.
fn paths(d: &Diagram, expected: &[(&str, &str, &str)]) {
    let names: HashMap<_, _> = d.nodes.iter().map(|n| (&n.id, n.label.as_str())).collect();
    assert_eq!(names.len(), d.nodes.len(), "duplicate node ID");
    let mut actual: Vec<_> = d
        .edges
        .iter()
        .map(|e| (names[&e.from], e.label.as_str(), names[&e.to]))
        .collect();
    let mut expected = expected.to_vec();
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

#[test]
fn approval_demo_only_flags_the_deliberate_resubmission_loop() {
    let close = parse(include_str!("../examples/easy/approval.flow")).unwrap();
    assert!(flow_intelligence::check(&close).is_empty());
    for text in [PURCHASE, include_str!("../examples/easy/resubmit.flow")] {
        let warnings = flow_intelligence::check(&parse(text).unwrap());
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].code, "cycle");
    }
}

#[test]
fn all_easy_examples_match_across_parser_preview_inspector_and_exports() {
    for (kind, text) in [
        (Kind::Flow, PURCHASE),
        (Kind::Flow, LOOP),
        (Kind::Sequence, SEQUENCE),
        (Kind::Mindmap, TOPICS),
        (Kind::Architecture, ARCH),
    ] {
        assert_eq!(source::format(text), "flow");
        let diagram = parse(text).unwrap();
        assert_eq!(diagram.kind, kind);
        let preview = analyze_flow(text, "").unwrap();
        let inspection = source::inspect(text).unwrap();
        assert_eq!(inspection["format"], "flow");
        assert_eq!(inspection["diagram"], json!(diagram));
        assert_eq!(json!(preview.diagram), json!(diagram));
        assert_eq!(preview.svg, render(&diagram));
        assert_eq!(inspection["bindings"], json!(preview.bindings));
        assert!(preview.bindings.is_some());
        let model: Value = serde_json::from_str(&ir(&diagram)).unwrap();
        let xml = drawio(&diagram);
        assert_eq!(model["metadata"]["title"], diagram.title);
        assert_eq!(model["metadata"]["type"], json!(kind));
        assert_eq!(
            model["nodes"].as_array().unwrap().len(),
            diagram.nodes.len()
        );
        assert_eq!(
            model["edges"].as_array().unwrap().len(),
            diagram.edges.len()
        );
        assert_eq!(xml.matches(" vertex=\"1\"").count(), diagram.nodes.len());
        assert_eq!(xml.matches(" edge=\"1\"").count(), diagram.edges.len());
        for (i, n) in diagram.nodes.iter().enumerate() {
            let node = &model["nodes"][i];
            assert_eq!(node["id"], n.id);
            assert_eq!(node["label"], n.label);
            assert_eq!(node["provenance"]["line"], n.line);
            assert!(preview.svg.contains(&format!("data-id=\"{}\"", n.id)));
            assert!(xml.contains(&format!("data-model-id=\"{}\"", n.id)));
        }
        for (i, e) in diagram.edges.iter().enumerate() {
            let edge = &model["edges"][i];
            assert_eq!(edge["source"], e.from);
            assert_eq!(edge["target"], e.to);
            assert_eq!(edge["label"], e.label);
            assert_eq!(edge["provenance"]["line"], e.line);
            assert!(xml.contains(&format!("source=\"{}\" target=\"{}\"", e.from, e.to)));
        }
    }
}

#[test]
fn custom_branch_labels_and_goto_keep_identity_without_fallthrough() {
    let d = parse(PURCHASE).unwrap();
    assert_eq!(d.title, "구매 승인");
    assert_eq!(d.nodes.len(), 6);
    for (id, kind, text, line) in [
        ("요청", "start", "구매 요청", 2),
        ("검토", "task", "구매팀 검토", 3),
        ("승인", "decision", "승인 여부", 4),
    ] {
        let n = d.nodes.iter().find(|n| n.id == id).unwrap();
        assert_eq!(n.kind, kind);
        assert_eq!(n.label, text);
        assert_eq!(n.line, line);
    }
    paths(
        &d,
        &[
            ("구매 요청", "", "구매팀 검토"),
            ("구매팀 검토", "", "승인 여부"),
            ("승인 여부", "승인", "발주서 생성"),
            ("승인 여부", "반려", "반려 사유 작성"),
            ("반려 사유 작성", "", "구매 요청"),
            ("발주서 생성", "", "처리 완료"),
        ],
    );
}

#[test]
fn nested_branches_join_only_the_live_paths() {
    let text = "flow 구매 승인:
  start 접수
  if 제출 여부:
    if 인증 여부:
      지급 요청
    else:
      end 거절
  else:
    보완 통보
  기록
  end 마침";
    let result = analyze_flow(text, "").unwrap();
    paths(
        &result.diagram,
        &[
            ("접수", "", "제출 여부"),
            ("제출 여부", "예", "인증 여부"),
            ("제출 여부", "아니오", "보완 통보"),
            ("인증 여부", "예", "지급 요청"),
            ("인증 여부", "아니오", "거절"),
            ("지급 요청", "", "기록"),
            ("보완 통보", "", "기록"),
            ("기록", "", "마침"),
        ],
    );
    assert!(result.warnings.is_empty(), "{:?}", result.warnings);
}

#[test]
fn implicit_else_and_while_backedge_exclude_terminated_paths() {
    paths(
        &parse(LOOP).unwrap(),
        &[
            ("민원 접수", "", "보완 필요?"),
            ("보완 필요?", "예", "자료 보완 요청"),
            ("자료 보완 요청", "", "접수 취소?"),
            ("접수 취소?", "예", "취소"),
            ("접수 취소?", "아니오", "보완 자료 접수"),
            ("보완 자료 접수", "", "보완 필요?"),
            ("보완 필요?", "아니오", "처리 결과 통지"),
            ("처리 결과 통지", "", "완료"),
        ],
    );
}

#[test]
fn nested_loop_break_and_continue_have_distinct_targets() {
    let text = "flow 재시도:
    start 준비
    while 대기:
        while 미처리:
            if 보류:
                continue
            if 오류:
                break
            처리
        if 중단:
            break
        확인
    end 완료";
    let d = parse(text).unwrap();
    paths(
        &d,
        &[
            ("준비", "", "대기"),
            ("대기", "예", "미처리"),
            ("대기", "아니오", "완료"),
            ("미처리", "예", "보류"),
            ("미처리", "아니오", "중단"),
            ("보류", "예", "미처리"),
            ("보류", "아니오", "오류"),
            ("오류", "예", "중단"),
            ("오류", "아니오", "처리"),
            ("처리", "", "미처리"),
            ("중단", "예", "완료"),
            ("중단", "아니오", "확인"),
            ("확인", "", "대기"),
        ],
    );
}

#[test]
fn sequence_infers_each_participant_once_preserves_message_order_and_direction() {
    let d = parse(SEQUENCE).unwrap();
    assert_eq!(d.nodes.len(), 3);
    assert_eq!(
        d.edges.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
        ["견적 요청", "견적 회신", "구매 결재 요청"]
    );
    paths(
        &d,
        &[
            ("담당자", "견적 요청", "구매팀"),
            ("구매팀", "견적 회신", "담당자"),
            ("담당자", "구매 결재 요청", "결재자"),
        ],
    );
    assert!(d.edges.iter().enumerate().all(|(i, e)| e.line == i + 2));
}

#[test]
fn mindmap_indentation_creates_siblings_under_the_right_parent() {
    let d = parse(TOPICS).unwrap();
    assert_eq!(d.nodes.len(), 9);
    assert_eq!(d.nodes[0].id, "n0");
    assert_eq!(d.nodes[0].kind, "root");
    paths(
        &d,
        &[
            ("정보시스템 구축", "", "기획"),
            ("정보시스템 구축", "", "개발"),
            ("정보시스템 구축", "", "검증"),
            ("기획", "", "요구사항 분석"),
            ("기획", "", "기능 명세"),
            ("개발", "", "프론트엔드"),
            ("개발", "", "백엔드"),
            ("검증", "", "사용자 인수 시험"),
        ],
    );
    assert_eq!(source::format("mindmap\n root((Title))"), "mermaid");
    assert_eq!(
        source::format("architecture-beta\n  service app(server)[Application]"),
        "mermaid"
    );
    assert_eq!(
        source::format("sequenceDiagram\n  A->>B: request"),
        "mermaid"
    );
    assert_eq!(source::format("flowchart TD\n A-->B"), "mermaid");
    assert_eq!(source::format("@startuml\nA -> B\n@enduml"), "plantuml");
}

// Model an editor that uses zero-based UTF-16 indices into a single source line.
// No search/replace is used: a duplicate label in a comment must not be touched.
fn replace_span(text: &str, b: &flow_intelligence::Binding, token: &str) -> String {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    // The editor hides the BOM but the original byte sequence survives a round trip.
    let bom = usize::from(b.line == 1 && text.starts_with('\u{feff}'));
    let offset = bom
        + text
            .split_inclusive('\n')
            .take(b.line - 1)
            .map(|s| s.encode_utf16().count())
            .sum::<usize>();
    units.splice(offset + b.start..offset + b.end, token.encode_utf16());
    String::from_utf16(&units).unwrap()
}
fn verify_bindings(text: &str) {
    let p = analyze_flow(text, "").unwrap();
    let mut seen = std::collections::HashSet::new();
    for b in p.bindings.as_ref().unwrap() {
        let line: Vec<u16> = text
            .trim_start_matches('\u{feff}')
            .lines()
            .nth(b.line - 1)
            .unwrap()
            .encode_utf16()
            .collect();
        if let Some(prefix) = b.insert {
            assert_eq!(b.start, b.end);
            assert!(b.end <= line.len());
            let changed = replace_span(text, b, &format!(r#"{prefix}"변경된 이름""#));
            let parsed = analyze_flow(&changed, text).unwrap();
            assert_ne!(p.svg, parsed.svg);
            let rebound = parsed
                .bindings
                .unwrap()
                .into_iter()
                .find(|v| v.id == b.id && v.kind == b.kind)
                .unwrap();
            assert_eq!(rebound.label, "변경된 이름");
            assert_eq!(rebound.insert, None);
            continue;
        }
        assert!(b.start < b.end && b.end <= line.len(), "{b:?}");
        let raw = String::from_utf16(&line[b.start..b.end]).unwrap();
        assert_eq!(b.quoted, raw.starts_with('"'), "{b:?}, source {raw:?}");
        let decoded = if b.quoted {
            serde_json::from_str::<String>(&raw).unwrap()
        } else {
            raw
        };
        assert_eq!(decoded, b.label, "binding {b:?}");
        assert!(seen.insert((b.kind, &b.id)), "duplicate {b:?}");
        let (label, number) = match b.kind {
            "node" => {
                let n = p.diagram.nodes.iter().find(|n| n.id == b.id).unwrap();
                (&n.label, n.line)
            }
            "edge" => {
                let e = &p.diagram.edges[b.id.parse::<usize>().unwrap()];
                (&e.label, e.line)
            }
            _ => panic!("unsupported binding {b:?}"),
        };
        assert_eq!(label, &b.label);
        assert_eq!(number, b.line);
        let changed = replace_span(text, b, "\"변경 🧾 #1\"");
        let new = analyze_flow(&changed, text).unwrap();
        assert_ne!(new.svg, p.svg);
        assert!(!new.changes.is_empty());
        let rebound = new
            .bindings
            .unwrap()
            .into_iter()
            .find(|item| item.kind == b.kind && item.id == b.id)
            .unwrap();
        assert_eq!(rebound.label, "변경 🧾 #1");
        assert_eq!(
            replace_span(
                &changed,
                &rebound,
                &String::from_utf16(&line[b.start..b.end]).unwrap()
            ),
            text
        );
    }
}
#[test]
fn quoted_tokens_and_edge_labels_on_the_same_line_round_trip_without_reformatting() {
    let source = r#"flow "업무 #1": # 설명
  start 시작
  # 설명의 깊이는 무관합니다
  검토 = if "증빙 📑 | \"정상\" #1" | "회신 🧾":   # 회신 🧾
    "검토 #1"
  else 반려:
    "goto 검토"
  end 완료
"#
    .replace('\n', "\r\n");
    let p = analyze_flow(&source, "").unwrap();
    let bindings = p.bindings.unwrap();
    let node = bindings
        .iter()
        .find(|b| b.id == "검토" && b.kind == "node")
        .unwrap();
    let edge = bindings
        .iter()
        .find(|b| b.line == 4 && b.kind == "edge")
        .unwrap();
    assert_eq!(node.line, 4);
    assert!(node.quoted && edge.quoted && node.end < edge.start);
    assert_eq!(node.label, "증빙 📑 | \"정상\" #1");
    assert_eq!(edge.label, "회신 🧾");
    assert_eq!(bindings.iter().filter(|b| b.line == 4).count(), 2);
    assert_eq!(
        replace_span(&source, edge, "\"승인\""),
        source.replacen("\"회신 🧾\"", "\"승인\"", 1)
    );
    verify_bindings(&source);
    for sample in [PURCHASE, LOOP, SEQUENCE, TOPICS, ARCH] {
        verify_bindings(sample);
    }
}
#[test]
fn control_words_remain_intact_and_inferred_aliases_are_unbound() {
    let p = analyze_flow(
        "flow 단계:\n    start\n    if 확인:\n        작업\n    end",
        "",
    )
    .unwrap();
    let labels: Vec<_> = p
        .bindings
        .unwrap()
        .into_iter()
        .filter(|b| b.insert.is_none())
        .map(|b| b.label)
        .collect();
    assert_eq!(labels, ["확인", "작업"]);
    let p = analyze_flow(SEQUENCE, "").unwrap();
    assert_eq!(p.bindings.as_ref().unwrap().len(), 3);
    assert!(p.bindings.unwrap().iter().all(|b| b.kind == "edge"));
}
#[test]
fn bom_and_comments_do_not_skew_offsets_or_detection() {
    for (source, kind) in [
        ("\u{feff}mindmap 🧠 지도:\n  기획", Kind::Mindmap),
        ("# 설명\nmindmap 설계: // 설명\n  준비", Kind::Mindmap),
        (
            "architecture 설계: // 설명\n  service app \"Service\"",
            Kind::Architecture,
        ),
        (
            "// 설명\nflow 예시: # 설명\n  # 단계\n  start 시작\n  end 끝",
            Kind::Flow,
        ),
    ] {
        assert_eq!(source::format(source), "flow", "{source}");
        assert_eq!(parse(source).unwrap().kind, kind);
        verify_bindings(source);
    }
}
#[test]
fn all_twelve_kinds_keep_classic_bodies_and_support_indented_sources() {
    const ALL: [(Kind, &str); 12] = [
        (Kind::Flow, include_str!("../examples/purchase.flow")),
        (Kind::Mindmap, include_str!("../examples/system.flow")),
        (Kind::Sequence, include_str!("../examples/sequence.flow")),
        (
            Kind::Architecture,
            include_str!("../examples/presets/architecture.flow"),
        ),
        (Kind::C4, include_str!("../examples/presets/c4.flow")),
        (Kind::Class, include_str!("../examples/presets/class.flow")),
        (Kind::Bpmn, include_str!("../examples/presets/bpmn.flow")),
        (Kind::Erd, include_str!("../examples/presets/erd.flow")),
        (Kind::Ml, include_str!("../examples/presets/ml.flow")),
        (
            Kind::Network,
            include_str!("../examples/presets/network.flow"),
        ),
        (Kind::Sysml, include_str!("../examples/presets/sysml.flow")),
        (
            Kind::Swimlane,
            include_str!("../examples/presets/swimlane.flow"),
        ),
    ];
    for (kind, classic) in ALL {
        let preview = analyze_flow(classic, "").unwrap();
        assert!(preview.bindings.is_none());
        assert_eq!(preview.diagram.kind, kind);
        assert_eq!(source::format(classic), "flow");
        if kind == Kind::Flow {
            // Automatic flow uses explicit aliases in place of arrow statements.
            let easy = parse(PURCHASE).unwrap();
            let route = |d: &Diagram| {
                d.edges
                    .iter()
                    .map(|e| {
                        let node_name =
                            |id: &str| d.nodes.iter().find(|n| n.id == id).unwrap().label.clone();
                        (node_name(&e.from), e.label.clone(), node_name(&e.to))
                    })
                    .collect::<std::collections::BTreeSet<_>>()
            };
            assert_eq!(route(&preview.diagram), route(&easy));
            continue;
        }
        // Keep blank lines in place of closing braces to compare provenance exactly.
        let indented = classic
            .lines()
            .map(|line| match line {
                s if s.trim() == "}" => String::new(),
                s if s.ends_with(" {") => format!("{}:", s.trim_end_matches(" {")),
                s => s.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(source::format(&indented), "flow");
        let easy = analyze_flow(&indented, classic).unwrap_or_else(|e| panic!("{kind:?} · {e}"));
        assert_eq!(json!(easy.diagram), json!(preview.diagram), "{kind:?}");
        assert!(easy.changes.is_empty(), "{kind:?}: {:?}", easy.changes);
        assert!(easy.bindings.is_some());
        assert_eq!(ir(&easy.diagram), ir(&preview.diagram));
    }
}
#[test]
fn errors_point_to_original_lines_in_both_public_entry_points() {
    for (line, text) in [
        (2, "flow 이름:\n시작"),
        (2, "flow 이름:\n\tstart 시작"),
        (3, "flow 이름:\n  start 시작\n   end 완료"),
        (3, "flow 이름:\n  start 시작\n    단계 건너뛰기"),
        (3, "flow 이름:\n  start 시작\n  else:\n    end 종료"),
        (3, "flow 이름:\n  start 시작\n  if 조건\n    end 종료"),
        (
            3,
            "flow 이름:\n  start 시작\n  if 조건:\n    # 누락\n  end 종료",
        ),
        (3, "flow 이름:\n  start 시작\n  while 조건:"),
        (3, "flow 이름:\n  start 시작\n  continue"),
        (3, "flow 이름:\n  start 시작\n  break"),
        (3, "flow 이름:\n  start 시작\n  goto 미등록"),
        (3, "flow 이름:\n  A = start 시작\n  A = 다시"),
        (4, "flow 이름:\n  start 시작\n  end 종료\n  추가 작업"),
        (4, "flow 이름:\n  A = start 시작\n  goto A\n  추가 작업"),
        (2, "mindmap 이름:\n  하위:\n  다음"),
        (3, "mindmap 이름:\n  상위\n    하위"),
        (2, "sequence 이름:\n  A -> B:"),
        (
            3,
            "architecture 이름:\n  service a \"업무\"\n  a -> 없는대상",
        ),
        (3, "flow 이름:\n  # 설명\n  \"닫히지 않은 문구"),
    ] {
        let error = parse(text).expect_err(text);
        assert_eq!(error.line, line, "{text} · {error}");
        assert!(!error.error.is_empty());
        let other = analyze_flow(text, "").err().expect(text);
        assert_eq!(other.line, line);
        assert_eq!(error.error, other.error);
    }
}

#[test]
fn position_and_evidence_directives_survive_label_edits_without_adding_steps() {
    let text = r##"flow 문서 검토:
    시작 = start 접수
    서류 = document 증빙 제출
    owner 서류 "감사팀"
    source 서류 9
    position 서류 420 180
    style 서류 "#E8F4FE" "#1259A0" "#204060"
    require 서류 after 시작
    end 완료
"##;
    let p = analyze_flow(text, "").unwrap();
    paths(
        &p.diagram,
        &[("접수", "", "증빙 제출"), ("증빙 제출", "", "완료")],
    );
    let binding = p
        .bindings
        .unwrap()
        .into_iter()
        .find(|b| b.id == "서류")
        .unwrap();
    let revised = replace_span(text, &binding, "\"증빙 #2\"");
    assert_eq!(revised, text.replace("증빙 제출", "\"증빙 #2\""));
    let updated = analyze_flow(&revised, text).unwrap();
    let node = &updated.diagram.nodes[1];
    assert_eq!(node.id, "서류");
    assert_eq!(node.label, "증빙 #2");
    assert_eq!(node.pos, Some((420, 180)));
    assert_eq!(node.owner.as_deref(), Some("감사팀"));
    assert_eq!(node.source, Some(9));
    assert_eq!(node.line, 3);
    assert_eq!(updated.diagram.edges.len(), 2);
    assert_eq!(p.diagram.nodes[1].properties, node.properties);
    let model: Value = serde_json::from_str(&ir(&updated.diagram)).unwrap();
    let item = &model["nodes"][1];
    assert_eq!(item["properties"]["source_line"], 9);
    assert_eq!(item["provenance"]["line"], 3);
    assert!(drawio(&updated.diagram).contains("fillColor=#E8F4FE"));
}

#[test]
fn quoted_syntax_is_literal_and_xml_exports_escape_it() {
    let text = r#"flow 입력 처리:
    start 접수
    "if x: # 설명"
    "A -> B"
    "<script> & 확인"
    end 마침
"#;
    let d = parse(text).unwrap();
    assert_eq!(d.nodes.len(), 5);
    assert_eq!(d.edges.len(), 4);
    assert_eq!(d.nodes[1].kind, "task");
    assert_eq!(d.nodes[1].label, "if x: # 설명");
    assert_eq!(d.nodes[2].label, "A -> B");
    let model: Value = serde_json::from_str(&ir(&d)).unwrap();
    assert_eq!(model["nodes"][3]["label"], "<script> & 확인");
    for xml in [render(&d), drawio(&d)] {
        assert!(!xml.contains("<script>"));
        assert!(xml.contains("&lt;script&gt;") && xml.contains("&amp;"));
    }
}
#[test]
fn first_example_is_compact_and_each_branch_is_editable() {
    let s = include_str!("../examples/easy/first.flow");
    verify_bindings(s);
    let p = analyze_flow(s, "").unwrap();
    assert!(p.warnings.is_empty());
    let fields = p.bindings.unwrap();
    assert_eq!(fields.iter().filter(|b| b.insert.is_some()).count(), 2);
    assert_eq!(p.diagram.edges.iter().filter(|e| e.to == "n6").count(), 2);
}
#[test]
fn elif_checks_in_order_and_terminated_paths_stay_terminated() {
    let s = "flow 접수:\n  start 접수\n  if 취소:\n    end 종료\n  elif 승인 | 확정:\n    발주\n  else:\n    보완\n  end 완료";
    paths(
        &parse(s).unwrap(),
        &[
            ("접수", "", "취소"),
            ("취소", "예", "종료"),
            ("취소", "아니오", "승인"),
            ("승인", "확정", "발주"),
            ("승인", "아니오", "보완"),
            ("발주", "", "완료"),
            ("보완", "", "완료"),
        ],
    );
    verify_bindings(s);
}

#[test]
fn dx_defaults_leave_authored_colors_and_text_intact() {
    let source = "flow 승인:\n    요청 = start 요청\n    확인 = 검토\n    end 완료\n    style 확인 \"#087f72\" \"#159581\" \"#263e59\"";
    let d = parse(source).unwrap();
    let svg = render(&d);
    assert!(svg.contains("fill=\"#084CB5\""));
    for color in ["#087f72", "#159581", "#263e59"] {
        assert!(svg.contains(&format!("'{color}'")));
        assert!(drawio(&d).contains(color));
    }
    let dark = parse(&source.replace("승인:", "승인:\n    theme dark")).unwrap();
    assert!(render(&dark).contains("#5fd1be"));
}
