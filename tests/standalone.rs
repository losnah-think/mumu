use flow_intelligence::{source, standalone};
use serde_json::{Value, json};

#[test]
fn four_regression_documents_keep_their_conditions() {
    for sample in [
        include_str!("../examples/compat/order.mmd"),
        include_str!("../examples/compat/order.puml"),
        include_str!("../examples/compat/review.mmd"),
        include_str!("../examples/compat/review.puml"),
    ] {
        let data = source::original_preview(sample, "").unwrap();
        let svg = data["svg"].as_str().unwrap();
        for label in ["구매 요청", "승인", "반려", "data-flow-box="] {
            assert!(svg.contains(label), "{sample} · {label}");
        }
        assert_eq!(data["engine"], "rust");
    }
}
#[test]
fn refuses_malformed_and_out_of_process_references() {
    for sample in [
        "flowchart TD\n A[broken",
        "flowchart LR\n A -->",
        "flowchart LR\n subgraph X\n A --> B",
        "@startuml\nAlice -> Bob",
        "@startuml\n!include ./a.txt\n@enduml",
        "@startuml\n!includeurl https://example.invalid/test\n@enduml",
        "@startuml\n!$a = %getenv(\"TOKEN\")\n@enduml",
        "not-a-diagram\nA --> B",
    ] {
        assert!(source::original_preview(sample, "").is_err(), "{sample}");
    }
}
#[test]
fn handles_multiple_pages_and_escapes_markup() {
    let out = standalone::render(
        "plantuml",
        "@startuml\nA -> B: <script>alert(0)</script>\nnewpage\nB -> A: 결과\n@enduml",
    )
    .unwrap();
    assert_eq!(out.svg.matches("<svg ").count(), 3);
    assert!(out.svg.contains("결과"));
    assert!(!out.svg.contains("<script"));
}
#[test]
#[ignore = "requires the public corpus"]
fn rust_corpus() {
    use std::fs;
    let mut cases: Vec<Value> =
        serde_json::from_slice(&fs::read(".tools/corpus/examples.json").unwrap()).unwrap();
    fs::create_dir_all("target/rust-svg").unwrap();
    for (index, case) in cases.iter_mut().enumerate() {
        let text = case.as_object_mut().unwrap().remove("source").unwrap();
        let text = text.as_str().unwrap();
        let lang = case["format"].as_str().unwrap().to_owned();
        let info = source::inspect(text).unwrap();
        let edits = info["edits"].as_array().unwrap();
        case["type"] = info["diagramType"].clone();
        case["projected"] = json!(info["diagram"].is_object());
        case["slots"] = json!(edits.len());
        let run = || -> Result<Value, String> {
            let output = standalone::render(&lang, text)?;
            if !output.svg.starts_with("<svg ")
                || !output.svg.contains("viewBox=")
                || !output.svg.ends_with("</svg>")
                || output.svg.contains("<script")
                || output.svg.contains("<foreignObject")
            {
                return Err("잘못된 SVG".into());
            }
            fs::write(format!("target/rust-svg/{index}.svg"), &output.svg).unwrap();
            let mut changed = false;
            let mut restored = false;
            let mut error = None;
            if let Some(slot) = edits.first() {
                let mut test = || -> Result<(), String> {
                    let next = flow_intelligence::foreign::edit(
                        &lang,
                        text,
                        slot["id"].as_str().unwrap(),
                        "FlowReview",
                    )?;
                    let review = source::inspect(&next)?;
                    let id = review["edits"][0]["id"].as_str().ok_or("편집 위치 소실")?;
                    restored = flow_intelligence::foreign::edit(
                        &lang,
                        &next,
                        id,
                        slot["label"].as_str().unwrap(),
                    )? == text;
                    let after = standalone::render(&lang, &next)?;
                    fs::write(format!("target/rust-svg/{index}.edited.svg"), &after.svg).unwrap();
                    changed = after.svg != output.svg;
                    Ok(())
                };
                error = test().err();
            }
            let hits = edits
                .iter()
                .filter(|e| output.svg.contains(e["label"].as_str().unwrap()))
                .count();
            Ok(
                json!({"unsupported":output.unsupported,"changed":changed,"restored":restored,"editError":error,"labels":hits,"bytes":output.svg.len()}),
            )
        };
        case["output"] = run().unwrap_or_else(|e| json!({"error":e}));
    }
    fs::create_dir_all("target").unwrap();
    fs::write(
        "target/rust-results.json",
        serde_json::to_vec_pretty(&cases).unwrap(),
    )
    .unwrap();
}

#[test]
fn titles_notes_wrapped_edges_and_incomplete_inputs() {
    let chart = standalone::render("mermaid", "classDiagram\ntitle: 구매 절차\nclass A\nclass B\nnote for A \"특수 <정보>\"\nA --> B : FlowReview").unwrap();
    for label in ["구매 절차", "특수 &lt;정보&gt;", "FlowReview"] {
        assert!(
            chart.svg.contains(&format!("data-flow-label=\"{label}\"")),
            "{label}"
        );
    }
    for text in [
        "flowchart TD\nA[틀림)",
        "flowchart TD\nA[\"잘못된 문구]",
        "graph XY\nA --> B",
    ] {
        assert!(standalone::render("mermaid", text).is_err());
    }
}

#[test]
fn internal_declarations_and_assertions() {
    for mode in ["", "detailed"] {
        let text = format!("@startjson\n%get_all_stdlib({mode})\n@endjson");
        let result = standalone::render("plantuml", &text).unwrap();
        assert!(result.svg.contains("archimate") && !result.unsupported.is_empty());
    }
    let ok = "@startuml\nAlice -> Bob: hello\n!assert %strpos(\"가나다라\", \"다\")==2 : \"index\"\n@enduml";
    assert!(standalone::render("plantuml", ok).is_ok());
    assert!(
        standalone::render("plantuml", &ok.replace("==2", "==3"))
            .unwrap_err()
            .contains("거짓")
    );
}

#[test]
fn embedded_json_and_display_captions_are_visible() {
    for (lang, text, labels) in [
        (
            "plantuml",
            "@startuml\nclass A\njson J {\n  \"obj\": {\n  \"name\":\"구매\"\n  },\n  \"state\":\"결재\"\n}\n@enduml",
            vec!["구매", "결재"],
        ),
        (
            "plantuml",
            "@startuml\n(*) --> \"요청\"\nIf \"승인\" then\n--> [진행] \"처리\"\nelse\n--> \"반려\"\nEndif\n-->(*)\n@enduml",
            vec!["진행", "처리", "반려"],
        ),
        (
            "mermaid",
            "---\ntitle: 일정변경\n---\ngitGraph\ncommit",
            vec!["일정변경"],
        ),
        (
            "mermaid",
            "flowchart TB\nA --> B\nclick A callback \"담당부서\"",
            vec!["담당부서"],
        ),
        (
            "plantuml",
            "@startgantt\nProject starts the 20th of september 2018\n2018/09/21 to 2018/09/30 are named [휴무]\n[준공] happens 40 days after start\n@endgantt",
            vec!["휴무", "준공"],
        ),
    ] {
        let result = standalone::render(lang, text).unwrap();
        for label in labels {
            assert!(result.svg.contains(label), "{label} {text}");
        }
    }
}

#[test]
fn visible_title_and_special_relation_labels() {
    let chart = "---\ntitle: 기본 이름\n---\ngantt\ntitle 일정표\n구매 : a, 2024-04-01, 2d";
    let info = source::inspect(chart).unwrap();
    assert_eq!(info["edits"][0]["label"], "일정표");
    let s = "@startuml\nleft to right direction\nf10 0--0 b10 : \"연결\"\n@enduml";
    assert!(
        standalone::render("plantuml", s)
            .unwrap()
            .svg
            .contains("연결")
    );
}
