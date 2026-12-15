use flow_intelligence::{source, standalone};

#[test]
fn previews_stop_at_failed_assertions_and_keep_strict_validation() {
    let raw = "@startuml\nAlice -> Bob : Hello\n!assert %strpos(\"abcdef\", \"cd\")==3 : \"False <b>\"\nBob -> Alice : NEVER REACHED\n@enduml";
    assert!(
        standalone::render("plantuml", raw)
            .unwrap_err()
            .contains("거짓")
    );
    let preview = standalone::preview("plantuml", raw).unwrap();
    assert!(
        preview
            .unsupported
            .iter()
            .any(|s| s.contains("3행 · 전처리 단언 실패"))
    );
    assert!(preview.svg.contains("False &lt;b&gt;") && preview.svg.contains("Hello"));
    assert!(!preview.svg.contains("NEVER REACHED"));
    assert!(
        standalone::render("plantuml", &raw.replace("==3", "==2"))
            .unwrap()
            .svg
            .contains("NEVER REACHED")
    );
}

#[test]
fn offline_osa_catalog_rejects_unknown_sources() {
    let text = "@startuml\n!define logo https://raw.githubusercontent.com/Crashedmind/PlantUML-opensecurityarchitecture2-icons/master\n!include logo/Common.puml\n!include logo/Hardware/all.puml\n!include logo/User/all.puml\nlistsprites\n@enduml";
    let output = standalone::render("plantuml", text).unwrap();
    assert!(output.svg.contains("osa_user_audit") && output.svg.contains("osa_camera_web"));
    assert!(output.svg.contains("CC BY-SA") && !output.svg.contains("osa_server_web"));
    for unsafe_input in [
        text.replace("master", "masterX"),
        text.replace("Hardware", "../Hardware"),
        text.replace(
            "!include logo/Common.puml",
            "!include https://example.invalid/icons",
        ),
    ] {
        assert!(standalone::preview("plantuml", &unsafe_input).is_err())
    }
}

#[test]
fn weekly_axis_respects_first_weekday() {
    let raw = "gantt\ntickInterval 1week\nweekday monday\n";
    let out = standalone::render("mermaid", raw).unwrap();
    assert!(out.svg.contains("monday +1w") && out.svg.contains("일정 데이터 없음"));
    assert!(out.unsupported.is_empty());
    let scheduled = format!("{raw}Build : a, 2026-12-15, 15d");
    let out = standalone::render("mermaid", &scheduled).unwrap();
    assert!(out.svg.contains("2026-12-21") && out.svg.contains("2026-12-28"));
    assert!(standalone::render("mermaid", &scheduled.replace("monday", "notaday")).is_err());
    assert!(standalone::render("mermaid", &scheduled.replace("1week", "0week")).is_err());
}

#[test]
fn ebnf_preview_keeps_all_rules_and_exposes_syntax_issues() {
    let text = "@startebnf\nX = ( a, \";\", b;\nY = (x}, y);\nZ = \"}\";\n@endebnf";
    assert!(standalone::render("plantuml", text).is_err());
    let preview = standalone::preview("plantuml", text).unwrap();
    assert!(
        preview
            .unsupported
            .iter()
            .any(|w| w.contains("X · 닫는 괄호"))
    );
    assert!(
        preview
            .unsupported
            .iter()
            .any(|w| w.contains("Y · 반복 여는"))
    );
    assert!(preview.svg.contains(">Z</text>"));
}

#[test]
#[ignore = "requires the local migration corpus"]
fn original_preview_corpus() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".tools/corpus/examples.json");
    let examples: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for (page, i) in [
        ("gantt", 7),
        ("sprite", 10),
        ("ebnf", 16),
        ("preprocessing", 18),
        ("chart-diagram", 29),
    ] {
        let raw = examples
            .iter()
            .find(|e| e["page"] == page && e["number"] == i)
            .unwrap()["source"]
            .as_str()
            .unwrap();
        let lang = source::format(raw);
        let output = standalone::preview(lang, raw).unwrap_or_else(|e| panic!("{page} · {e}"));
        println!("{page} · {} · {:?}", output.svg.len(), output.unsupported);
        assert!(output.svg.starts_with("<svg"));
        if page == "sprite" {
            assert_eq!(output.svg.matches("data-sprite=\"osa_").count(), 74)
        }
        if page == "ebnf" {
            assert!(output.svg.contains(">RecordComponent</text>"))
        }
    }
}

#[test]
fn style_only_chart_uses_the_same_markers_and_styles_as_data() {
    let base = "@startchart\n<style>\nchartDiagram {\nbar {\nBackGroundColor #556677\nLineThickness 3\nLineColor #112233\n}\nscatter {\nMarkerColor #ff00aa\nMarkerShape triangle\nMarkerSize 14\n}\n}\n</style>\n@endchart";
    for text in [
        base.to_owned(),
        base.replace("@endchart", "bar [1,2]\nscatter [1,2]\n@endchart"),
    ] {
        let out = standalone::render("plantuml", &text).unwrap();
        for value in [
            "#556677",
            "#112233",
            "stroke-width=\"3\"",
            "#ff00aa",
            "<polygon",
        ] {
            assert!(out.svg.contains(value), "{value}");
        }
        assert!(out.unsupported.is_empty());
        assert!(
            standalone::render(
                "plantuml",
                &text.replace("#556677", "url(http://example.org)")
            )
            .is_err()
        );
    }
}
