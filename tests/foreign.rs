use flow_intelligence::{
    Kind, check,
    foreign::{edit, inspect, model},
};

const MERMAID: &str = include_str!("../examples/compat/order.mmd");
const ACTIVITY: &str = include_str!("../examples/compat/order.puml");
const SEQUENCE_M: &str = include_str!("../examples/compat/review.mmd");
const SEQUENCE_P: &str = include_str!("../examples/compat/review.puml");

fn replace(format: &str, source: &str, old: &str, new: &str) -> String {
    let info = inspect(format, source).unwrap();
    let slot = info["edits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["label"] == old)
        .unwrap_or_else(|| panic!("label {old:?} absent in {info}"));
    edit(format, source, slot["id"].as_str().unwrap(), new).unwrap()
}

#[test]
fn mermaid_branches_survive_labels_and_comments() {
    let text = format!(
        "\u{feff}%% 승인\r\n{}%% 반려\r\n",
        MERMAID.replace('\n', "\r\n")
    );
    let d = model("mermaid", &text).unwrap().unwrap();
    assert_eq!(d.edges.len(), 3);
    assert_eq!(d.nodes[1].kind, "decision");
    assert_eq!(d.edges[2].label, "반려");
    assert!(check(&d).iter().any(|w| w.code == "cycle"));
    let changed = replace("mermaid", &text, "반려", "보완 후 재신청");
    assert_eq!(changed, text.replace("|반려|", "|보완 후 재신청|"));
    assert_eq!(
        replace("mermaid", &text, "승인 여부", "결재 여부"),
        text.replace("승인 여부", "결재 여부")
    );
}

#[test]
fn activity_keeps_both_join_paths() {
    let d = model("plantuml", ACTIVITY).unwrap().unwrap();
    assert_eq!(d.nodes.len(), 6);
    assert_eq!(d.edges.len(), 6);
    let decision = d.nodes.iter().find(|n| n.kind == "decision").unwrap();
    let labels: Vec<_> = d
        .edges
        .iter()
        .filter(|e| e.from == decision.id)
        .map(|e| e.label.as_str())
        .collect();
    assert_eq!(labels, ["승인", "반려"]);
    let end = d.nodes.last().unwrap();
    assert_eq!(d.edges.iter().filter(|e| e.to == end.id).count(), 2);
    for (old, new) in [
        ("승인 여부", "발주 판단"),
        ("승인", "승인됨"),
        ("반려", "보완"),
        ("구매 요청", "의뢰"),
    ] {
        let changed = replace("plantuml", ACTIVITY, old, new);
        assert!(changed.contains(new));
        assert_eq!(replace("plantuml", &changed, new, old), ACTIVITY);
    }
}

#[test]
fn sequence_keeps_condition_blocks_and_order() {
    for (format, source) in [("mermaid", SEQUENCE_M), ("plantuml", SEQUENCE_P)] {
        let info = inspect(format, source).unwrap();
        assert_eq!(info["blocks"][0]["kind"], "alt");
        assert_eq!(info["blocks"][1]["kind"], "else");
        let d = model(format, source).unwrap().unwrap();
        assert_eq!(d.kind, Kind::Sequence);
        assert_eq!(d.nodes[0].id, "A");
        assert_eq!(d.nodes[1].label, "구매팀");
        let labels: Vec<_> = d.edges.iter().map(|e| e.label.as_str()).collect();
        assert_eq!(labels, ["구매 요청", "발주", "재검토"]);
        for old in ["신청자", "발주", "반려"] {
            assert_eq!(
                replace(format, source, old, "새 표시명"),
                source.replace(old, "새 표시명")
            );
        }
    }
}

#[test]
fn zenuml_block_delimiters_are_not_editable_message_text() {
    for block in ["par {", "opt {", "par{"] {
        let input = format!(
            "zenuml\r\n    {block}\r\n        Alice->Bob: Hello guys!\r\n        Alice->John: Hello guys!\r\n    }}\r\n"
        );
        let info = inspect("mermaid", &input).unwrap();
        assert_eq!(info["blocks"][0]["label"], "");
        let edits = info["edits"].as_array().unwrap();
        assert_eq!(edits.len(), 2);
        for (i, slot) in edits.iter().enumerate() {
            assert_eq!(slot["kind"], "message");
            assert_eq!(slot["label"], "Hello guys!");
            assert_eq!(slot["line"], i + 3);
        }
        let id = edits[0]["id"].as_str().unwrap();
        assert!(edit("mermaid", &input, id, "bad {").is_err());
        let changed = edit("mermaid", &input, id, "승인 요청").unwrap();
        assert_eq!(changed, input.replacen("Hello guys!", "승인 요청", 1));
        let rendered = flow_intelligence::standalone::render("mermaid", &changed).unwrap();
        assert!(rendered.svg.contains("승인 요청"));
        assert!(rendered.svg.contains("Hello guys!"));
    }
    let plain = "sequenceDiagram\npar 병렬 처리\n A->>B: 접수\nend";
    assert_eq!(
        replace("mermaid", plain, "병렬 처리", "동시 처리"),
        plain.replace("병렬 처리", "동시 처리")
    );
}

#[test]
fn duplicate_strings_target_one_span_and_stale_edits_fail() {
    let m = "flowchart LR\n  A[\"공통\"] -->|공통| B[\"공통\"]\n";
    let info = inspect("mermaid", m).unwrap();
    let b = info["edits"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["hint"] == "B")
        .unwrap()["id"]
        .as_str()
        .unwrap();
    assert_eq!(
        edit("mermaid", m, b, "다른 값").unwrap(),
        m.replace("B[\"공통", "B[\"다른 값")
    );
    for bad in ["\nfoo", " 공백", "x\"] --> N[\"x", "", "a%%b"] {
        assert!(edit("mermaid", m, b, bad).is_err());
    }
    assert!(edit("mermaid", &m.replace("공통", "재사용"), b, "업데이트").is_err());
}

// Run after the project corpus builder. The report contains source keys only,
// never text. Native renderer results are measured independently.
#[test]
#[ignore = "requires .tools/corpus/examples.json"]
fn official_edits() {
    use serde_json::{Value, json};
    use std::{
        collections::{BTreeMap, HashSet},
        fs,
    };
    #[derive(Default, serde::Serialize)]
    struct Counts {
        total: usize,
        projected: usize,
        editable: usize,
        slots: usize,
        roundtrip: usize,
    }
    let cases: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(".tools/corpus/examples.json").unwrap()).unwrap();
    let mut overall = Counts::default();
    let mut by_format = BTreeMap::<String, Counts>::new();
    let mut by_type = BTreeMap::<String, Counts>::new();
    let mut results = vec![];
    let mut edited = vec![];
    for case in cases {
        let format = case["format"].as_str().unwrap();
        let page = case["page"].as_str().unwrap();
        let source = case["source"].as_str().unwrap();
        assert_eq!(
            flow_intelligence::source::format(source),
            format,
            "{page} {}",
            case["number"]
        );
        let info = inspect(format, source).unwrap();
        let slots = info["edits"].as_array().unwrap();
        let mut ids = HashSet::new();
        let graph = model(format, source).unwrap();
        if let Some(ref d) = graph {
            check(d);
        }
        for (pos, e) in slots.iter().enumerate() {
            assert!(ids.insert(e["id"].as_str().unwrap()));
            let test_label = format!("FlowReview{pos}");
            let trial =
                edit(format, source, e["id"].as_str().unwrap(), &test_label).and_then(|next| {
                    let changed = inspect(format, &next)?;
                    let id = changed["edits"][pos]["id"]
                        .as_str()
                        .ok_or("수정 위치가 사라졌습니다.")?;
                    edit(format, &next, id, e["label"].as_str().unwrap())
                });
            assert_eq!(
                trial.as_deref(),
                Ok(source),
                "{page} {} slot {pos} kind {}",
                case["number"],
                e["kind"]
            );
            assert_eq!(
                edit(
                    format,
                    source,
                    e["id"].as_str().unwrap(),
                    e["label"].as_str().unwrap()
                )
                .unwrap(),
                source
            );
        }
        let mut roundtrip = false;
        let mut error = None;
        let mut target = None;
        if let Some(e) = slots.first() {
            target = Some(e["kind"].clone());
            let old = e["label"].as_str().unwrap();
            let test = "FlowReview";
            let trial = edit(format, source, e["id"].as_str().unwrap(), test).and_then(|changed| {
                if changed == source {
                    return Err("표시명 변경 누락".into());
                }
                let back = inspect(format, &changed)?;
                let key = back["edits"][0]["id"].as_str().ok_or("편집 항목 누락")?;
                if back["diagramType"] != info["diagramType"] {
                    return Err("유형 변경".into());
                }
                if let Some(before) = &graph {
                    let after = model(format, &changed)?.ok_or("그래프 누락")?;
                    if !before
                        .nodes
                        .iter()
                        .map(|x| &x.id)
                        .eq(after.nodes.iter().map(|x| &x.id))
                        || !before
                            .edges
                            .iter()
                            .map(|x| (&x.from, &x.to))
                            .eq(after.edges.iter().map(|x| (&x.from, &x.to)))
                    {
                        return Err("노드 식별자 또는 연결 변경".into());
                    }
                }
                if edit(format, &changed, key, old)? != source {
                    return Err("원문 복원 불일치".into());
                }
                edited.push(json!({"format":format,"page":page,"number":case["number"],"source":changed,"sha256":case["sha256"]}));
                Ok(())
            });
            roundtrip = trial.is_ok();
            error = trial.err();
        }
        for n in [
            &mut overall,
            by_format.entry(format.into()).or_default(),
            by_type.entry(format!("{format}/{page}")).or_default(),
        ] {
            n.total += 1;
            n.projected += usize::from(graph.is_some());
            n.editable += usize::from(!slots.is_empty());
            n.slots += slots.len();
            n.roundtrip += usize::from(roundtrip);
        }
        results.push(json!({"format":format,"page":page,"number":case["number"],"sha256":case["sha256"],"diagramType":info["diagramType"],"partial":info["partial"],"projected":graph.is_some(),"slots":slots.len(),"editable":!slots.is_empty(),"targetKind":target,"roundtrip":roundtrip,"error":error}));
    }
    let report = json!({"overall":overall,"byFormat":by_format,"byType":by_type,"results":results});
    println!("{}", report["overall"]);
    fs::create_dir_all("target").unwrap();
    fs::write(
        ".tools/corpus/edited.json",
        serde_json::to_vec(&edited).unwrap(),
    )
    .unwrap();
    fs::write(
        "target/official-edit-results.json",
        serde_json::to_string_pretty(&report).unwrap(),
    )
    .unwrap();
    assert_eq!(
        overall.editable, overall.roundtrip,
        "원문 복원 실패는 target/official-edit-results.json의 error 항목을 확인하세요."
    );
}

#[test]
fn styled_subgraphs_keep_ids_and_comments() {
    let s = "---\ntitle: 업무도\n---\nflowchart LR\n subgraph Sales[영업]\n a[\"검토; 계약\"]:::hot-->order{확정}-->|예|x1[저장]\n end\n classDef hot fill:#fee\n";
    let d = model("mermaid", s).unwrap().unwrap();
    assert_eq!(d.title, "업무도");
    assert_eq!(d.direction, "right");
    assert_eq!(d.nodes[1].id, "order");
    assert_eq!(d.nodes[2].id, "x1");
    assert_eq!(d.nodes[2].group.as_deref(), Some("Sales"));
    assert_eq!(d.edges[1].label, "예");
    assert_eq!(
        replace("mermaid", s, "검토; 계약", "검수"),
        s.replace("검토; 계약", "검수")
    );
}

#[test]
fn uml_relations_and_erd_fields_are_retained() {
    let class = "@startuml\nclass \"주문\" as Order {\n  +qty : Int\n}\nBase <|-- Order\nOrder *-- Item : 포함\n@enduml\n";
    let d = model("plantuml", class).unwrap().unwrap();
    assert_eq!(d.kind, Kind::Class);
    assert_eq!(d.nodes[0].details, ["+qty : Int"]);
    assert_eq!(d.edges[0].kind, "inherits");
    assert_eq!(d.edges[0].from, "Order");
    assert_eq!(d.edges[1].kind, "composition");
    assert_eq!(
        replace("plantuml", class, "주문", "발주"),
        class.replace("주문", "발주")
    );
    let erd = "erDiagram\n A ||--o{ B : owns\n B {\n string name\n }";
    let d = model("mermaid", erd).unwrap().unwrap();
    assert_eq!(d.edges[0].kind, "one_to_many");
    assert_eq!(d.nodes[1].details, ["string name"]);
    assert_eq!(
        replace("mermaid", erd, "owns", "소유"),
        erd.replace("owns", "소유")
    );
}

#[test]
fn chart_references_move_together_and_do_not_merge() {
    let s = "@startgantt\n[분석] requires 2 days\n[개발] starts at [분석]'s end\n@endgantt";
    assert_eq!(
        replace("plantuml", s, "분석", "검토"),
        s.replace("[분석]", "[검토]")
    );
    let v = inspect("plantuml", s).unwrap();
    assert_eq!(v["diagram"], serde_json::Value::Null);
    assert!(edit("plantuml", s, v["edits"][0]["id"].as_str().unwrap(), "개발").is_err());
}

#[test]
fn unrecognized_source_remains_outside_the_projection() {
    let v = inspect("plantuml", "@startregex\n[a-z]*\n@endregex").unwrap();
    assert!(v["diagram"].is_null());
    assert_eq!(v["partial"], true);
    assert!(edit("plantuml", "@startregex\n[a-z]*\n@endregex", "0", "text").is_err());
    assert!(model("unknown", "").is_err());
}
#[test]
fn plant_links_and_key_stereotypes_remain_intact() {
    let src = "@startuml\nclass Car [[https://example.com/test]]\nCar --> Wheel [[https://example.com/2]] : has\n@enduml";
    assert!(
        inspect("plantuml", src).unwrap()["edits"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let src = "@startgantt\n[Build] requires 2 days\n[Build] links to [[https://example.com/test]]\n@endgantt";
    assert_eq!(
        replace("plantuml", src, "Build", "Review"),
        src.replace("[Build]", "[Review]")
    );
    let src = "@startchen\nentity CAR {\n  id : INTEGER <<key>>\n}\n@endchen";
    assert_eq!(
        replace("plantuml", src, "id", "num"),
        src.replace("id :", "num :")
    );
}
#[test]
fn member_references_packages_and_creole_delimiters_are_not_labels() {
    let src = "@startuml\nclass A\nnote right of A::counter\n  설명\nend note\nA::counter --> B : 연결\n@enduml";
    for label in ["설명", "연결"] {
        assert_eq!(
            replace("plantuml", src, label, "변경"),
            src.replace(label, "변경")
        );
    }
    for src in [
        "@startmindmap\n*:**Creole**\n;\n@endmindmap",
        "@startuml\npackage foo {\n object baz\n}\n@enduml",
    ] {
        assert!(
            inspect("plantuml", src).unwrap()["edits"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn implicit_boundary_reference_is_preserved() {
    let input = "usecase-beta\nsystemBoundary \"Payment service\"\n  actor Clerk(\"Payment clerk\")\n  Authorize(\"Authorize payment\")\nend\nPayment_service@{ type: package }\nClerk --> Authorize";
    let data = inspect("mermaid", input).unwrap();
    assert!(
        data["edits"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["label"] != "Payment service")
    );
    let explicit = input
        .replace(
            "systemBoundary \"Payment service\"",
            "systemBoundary billing[\"Payment service\"]@{ type: package }",
        )
        .replace("Payment_service@{ type: package }\n", "");
    assert_eq!(
        replace("mermaid", &explicit, "Payment service", "결제 시스템"),
        explicit.replace("Payment service", "결제 시스템")
    );
}

#[test]
fn flow_fanout_palette_metadata_and_dashes() {
    let source = "flowchart LR\n A@{ shape: diam, label: \"승인, 여부\" }:::warn -->|예| B & C\n B & C -.-> D[(DB)]\n classDef warn fill:#fee,stroke:#111111,color:#333\n style D fill:#dbeafe\n";
    let d = model("mermaid", source).unwrap().unwrap();
    assert_eq!(d.nodes[0].kind, "decision");
    assert_eq!(d.nodes[0].label, "승인, 여부");
    assert_eq!(
        d.nodes[0].properties["flow.style"],
        "#ffeeee #111111 #333333"
    );
    assert_eq!(
        d.nodes[3].properties["flow.style"],
        "#dbeafe #159581 #263e59"
    );
    assert_eq!(d.edges.len(), 4);
    assert_eq!(d.edges[2].kind, "dependency");
    assert_eq!(
        replace("mermaid", source, "승인, 여부", "검토"),
        source.replace("승인, 여부", "검토")
    );
    assert_eq!(
        replace("mermaid", source, "예", "허용"),
        source.replace("|예|", "|허용|")
    );
}

#[test]
fn structural_models_keep_groups_ports_and_relationships() {
    let architecture = "architecture-beta\ngroup api(cloud)[API]\nservice db(database)[Database] in api\nservice srv(server)[Server] in api\nsrv:L --> R:db";
    let d = model("mermaid", architecture).unwrap().unwrap();
    assert_eq!(d.nodes[0].group.as_deref(), Some("api"));
    assert_eq!(d.edges[0].from, "srv");
    assert_eq!(d.nodes[0].kind, "database");
    let c4 = "C4Context\nPerson(user, \"사용자\")\nSystem_Boundary(sys, \"기관망\") {\nContainer(app, \"결재\", \"Rust\", \"접수, 승인\")\n}\nRel(user, app, \"신청\")";
    let d = model("mermaid", c4).unwrap().unwrap();
    assert_eq!(d.nodes[1].group.as_deref(), Some("sys"));
    assert_eq!(d.nodes[1].details, ["Rust", "접수, 승인"]);
    assert_eq!(d.edges[0].label, "신청");
    assert_eq!(
        replace("mermaid", c4, "기관망", "내부망"),
        c4.replace("기관망", "내부망")
    );
    let net = "@startnwdiag\nnetwork dmz {\n web [address = \"10.x.x.1\"];\n}\nnetwork office {\n web;\n db;\n}\n@endnwdiag";
    let d = model("plantuml", net).unwrap().unwrap();
    assert_eq!(d.nodes.iter().filter(|n| n.id == "web").count(), 1);
    assert_eq!(d.edges.iter().filter(|n| n.to == "web").count(), 2);
}

#[test]
fn plantuml_shorthand_state_scope_and_loops() {
    let usecase =
        "@startuml\n:담당자: as Clerk\n(결재 신청) as (U1)\nClerk --> (U1) : 요청\n@enduml";
    let d = model("plantuml", usecase).unwrap().unwrap();
    assert_eq!(d.nodes.len(), 2);
    assert_eq!(d.nodes[0].kind, "person");
    assert_eq!(d.edges[0].to, "U1");
    assert_eq!(
        replace("plantuml", usecase, "결재 신청", "결재 검토"),
        usecase.replace("결재 신청", "결재 검토")
    );
    let states =
        "stateDiagram-v2\n [*] --> S\n state S {\n  [*] --> a\n  a --> [*]\n }\n S --> [*]";
    let d = model("mermaid", states).unwrap().unwrap();
    assert_eq!(d.nodes.iter().filter(|n| n.kind == "start").count(), 2);
    assert_eq!(d.nodes.iter().filter(|n| n.kind == "end").count(), 2);
    let s = "@startuml\nstart\nwhile (재시도) is (예)\n:검토;\nendwhile (아니오)\nstop\n@enduml";
    let d = model("plantuml", s).unwrap().unwrap();
    assert_eq!(d.edges[2].to, d.nodes[1].id);
    assert_eq!(d.edges[3].label, "아니오");
    assert_eq!(
        replace("plantuml", s, "재시도", "재확인"),
        s.replace("재시도", "재확인")
    );
}

#[test]
fn unfinished_or_unrecognized_constructs_mark_the_projection_partial() {
    for (lang, source) in [
        ("mermaid", "flowchart TB\nA -->"),
        ("mermaid", "flowchart LR\nA[미완성"),
        ("mermaid", "classDiagram\nclass Order {\n+id"),
        ("plantuml", "@startuml\nstart\n:검토;"),
        (
            "plantuml",
            "@startuml\nstart\nwhile (반복)\n:검토;\n@enduml",
        ),
    ] {
        assert_eq!(inspect(lang, source).unwrap()["partial"], true, "{source}");
    }
}

#[test]
fn plantuml_family_detection_uses_message_and_declaration_syntax() {
    for (family, body) in [
        ("timing", "compact robust \"Queue\" as Q"),
        ("timing", "compact concise \"Idle\" as I"),
        ("timing", "analog \"V\" as A"),
        (
            "sequence",
            "entity User\nactor Admin\nAdmin -> User : Check",
        ),
        ("sequence", "[-> Server : Open\nServer ->] : OK"),
        (
            "sequence",
            "a -> b ++ : hello\nb -> c --++ : call\nc --> a -- : finish",
        ),
        ("class", "Order *-- Item"),
        ("usecase", "User --> (Checkout)"),
        ("object", "map Capital {\nUK => London\n}"),
    ] {
        let text = format!("@startuml\n{body}\n@enduml");
        assert_eq!(
            inspect("plantuml", &text).unwrap()["diagramType"],
            family,
            "{body}"
        );
    }
}

#[test]
fn agentflow_group_endpoints_have_distinct_panel_ids() {
    let source = "agentflow-beta TB\nflow writer[\"작성 담당\"]\n A[\"초안\"]\nend\nwriter --> review[\"검토\"]";
    let d = model("mermaid", source).unwrap().unwrap();
    assert_eq!(d.edges[0].from, "writer");
    assert_ne!(d.groups[0].id, "writer");
    assert_eq!(d.nodes[0].group.as_deref(), Some(d.groups[0].id.as_str()));
    assert_eq!(inspect("mermaid", source).unwrap()["partial"], true);
}

#[test]
fn caption_edits_preserve_link_targets_and_identifier_only_sources() {
    let src = "flowchart LR\nA --> B\nclick A \"https://example.com/path\" \"도움말\" _blank";
    let slots = inspect("mermaid", src).unwrap();
    assert_eq!(slots["edits"].as_array().unwrap().len(), 1);
    assert_eq!(
        replace("mermaid", src, "도움말", "안내"),
        src.replace("도움말", "안내")
    );
    for (lang, src) in [
        ("mermaid", "flowchart LR\nA --> B"),
        ("mermaid", "gitGraph\ncommit id: \"abc\""),
        (
            "plantuml",
            "@startuml\nclass Order\nclass Item\nOrder *-- Item\n@enduml",
        ),
    ] {
        assert!(
            inspect(lang, src).unwrap()["edits"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
#[test]
fn caption_edits_leave_grammar_refs_and_code_samples_alone() {
    let grammar = "@startebnf\nword = letter, \"and\", letter; (* \"comment\" *)\n@endebnf";
    assert_eq!(
        replace("plantuml", grammar, "and", "or"),
        grammar.replace("\"and\"", "\"or\"")
    );
    assert_eq!(
        inspect("plantuml", grammar).unwrap()["edits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let note = "@startuml\nclass A\nnote right of A\n 설명 문구\n <code>\n do not edit\n </code>\nend note\n@enduml";
    assert_eq!(
        replace("plantuml", note, "설명 문구", "설명 수정"),
        note.replace("설명 문구", "설명 수정")
    );
    assert_eq!(
        inspect("plantuml", note).unwrap()["edits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let state = "@startuml\nstate init as \"시작 상태\" <<start>>\n@enduml";
    assert_eq!(
        replace("plantuml", state, "시작 상태", "등록 시작"),
        state.replace("시작 상태", "등록 시작")
    );
}
