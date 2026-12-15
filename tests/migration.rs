use flow_intelligence::{
    check, drawio_import, exchange, foreign, parse, render, source, standalone,
};

#[test]
fn drafts_keep_extracted_nodes_and_ordered_edges() {
    for text in [
        include_str!("../examples/compat/order.puml"),
        include_str!("../examples/compat/order.mmd"),
        include_str!("../examples/compat/review.puml"),
        include_str!("../examples/compat/review.mmd"),
        "flowchart LR\n  item1[동일] -->|입력| 7[동일]\n  7 --> A-B[완료]",
    ] {
        let lang = flow_intelligence::source::format(text);
        let original = foreign::model(lang, text).unwrap().unwrap();
        let value = exchange("foreign-flow", text).unwrap();
        let d = parse(value["flow"].as_str().unwrap()).unwrap();
        assert_eq!(original.nodes.len(), d.nodes.len());
        assert_eq!(original.edges.len(), d.edges.len());
        for (before, after) in original.nodes.iter().zip(&d.nodes) {
            assert_eq!(
                &before.id,
                after.properties.get("original_id").unwrap_or(&after.id)
            );
            assert_eq!(before.label, after.label);
        }
        for (before, after) in original.edges.iter().zip(&d.edges) {
            assert_eq!(before.label, after.label);
            for (a, b) in [(&before.from, &after.from), (&before.to, &after.to)] {
                let node = d.nodes.iter().find(|n| n.id == *b).unwrap();
                assert_eq!(a, node.properties.get("original_id").unwrap_or(b));
            }
        }
    }
}

#[test]
fn refuse_unresolvable_external_files_and_non_foreign_sources() {
    for text in [
        "@startuml\n!include other.puml\n@enduml",
        "flow 빈 예제:\n    업무",
    ] {
        assert!(foreign::to_flow(text).is_err(), "{text}");
    }
}

#[test]
fn structured_views_preserve_the_complete_source_and_svg_across_drawio() {
    for text in [
        "@startuml\nA -> B: 첫째\nnewpage\nB -> A: 둘째\n@enduml",
        "pie\n  \"A\" : 7",
        "\u{feff}pie title \"운영비\"\\현황\r\n\n    \"개발😀\" : 40\r\n    \"유지\" : 60",
        "pie title 비용\n  \"A\" : 7\n",
    ] {
        let page = foreign::to_flow(text).unwrap();
        let d = parse(&page.flow).unwrap();
        let view = d.view.as_ref().unwrap();
        assert_eq!(view.source(), text);
        assert_eq!(view.records.len(), text.lines().count());
        assert!(view.recovery.is_none());
        let original = standalone::render(source::format(text), text).unwrap();
        assert_eq!(render(&d), original.svg);
        assert_eq!(view.unsupported, original.unsupported);
        let xml = drawio_import::export(&page.flow).unwrap();
        assert_eq!(
            xml.matches(" vertex=\"1\"").count(),
            view.scene.shapes.len()
        );
        assert!(view.scene.shapes.len() > 1 && xml.contains("style=\"text;"));
        let restored = drawio_import::import(&xml).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].flow, page.flow);
        assert_eq!(
            exchange("view-source", &restored[0].flow).unwrap()["content"],
            text
        );
    }
}

#[test]
fn view_edit_targets_only_the_selected_literal_and_expires_previous_ids() {
    let text = "\u{feff}pie title 운영 비용\r\n    \"개발😀\" : 40\r\n    \"유지\" : 40";
    let flow = foreign::to_flow(text).unwrap().flow;
    let d = parse(&flow).unwrap();
    let view = d.view.as_ref().unwrap();
    let numbers: Vec<_> = view
        .records
        .iter()
        .flat_map(|r| &r.fields)
        .filter(|f| f.kind == "number")
        .collect();
    assert_eq!(numbers.len(), 2);
    assert_ne!(numbers[0].id, numbers[1].id);
    // The code editor uses UTF-16 offsets, even after a non-BMP label.
    let line: Vec<_> = flow
        .lines()
        .nth(view.records[1].line - 1)
        .unwrap()
        .encode_utf16()
        .collect();
    assert_eq!(
        String::from_utf16(&line[numbers[0].start..numbers[0].end]).unwrap(),
        "\"40\""
    );
    for invalid in [
        "",
        "NaN",
        "inf",
        "1e400",
        "값",
        "40\n새 행",
        "\0",
        "40\" eof",
    ] {
        assert!(
            source::edit(&flow, &numbers[0].id, invalid).is_err(),
            "{invalid:?}"
        );
    }
    let edited = source::edit(&flow, &numbers[0].id, "45").unwrap();
    let expected = text.replacen("40", "45", 1);
    assert_eq!(
        exchange("view-source", &edited).unwrap()["content"],
        expected
    );
    let svg = render(&parse(&edited).unwrap());
    assert_ne!(svg, render(&d));
    assert_eq!(svg, standalone::render("mermaid", &expected).unwrap().svg);
    assert!(source::edit(&edited, &numbers[1].id, "50").is_err());
}

#[test]
fn view_validation_rejects_conflicting_headers_malformed_fields_and_extra_rows() {
    let flow = foreign::to_flow("pie\n  \"A\" : 7").unwrap().flow;
    let malformed = [
        flow.replace("mermaid", "plantuml"),
        flow.replace("mermaid", "flow"),
        flow.replace("pie:", "gantt:"),
        flow.replace("pie:", "pie"),
        flow.replace("    slice", "slice"),
        flow.replace("number \"7\"", "number"),
        flow.replace("number \"7\"", "number 7"),
        flow.replace("number \"7\"", r#"number "7\nextra""#),
        flow.replace("number \"7\"", r#"number "7\u0000""#),
        format!("{flow}    extra \"8\"\n"),
    ];
    for input in malformed {
        assert!(parse(&input).is_err(), "{input}");
    }
}

#[test]
fn native_previews_preserve_input_and_diagnose_invalid_syntax() {
    for (text, visible, valid) in [
        (
            "gantt\n  tickInterval 1week\n  weekday monday",
            "일정 데이터 없음",
            true,
        ),
        (
            "@startchart\n<style>\nbar {\nLineColor #223344\n}\n</style>\n@endchart",
            "데이터 계열 없음",
            true,
        ),
        (
            "@startebnf\nA = ( x, y;\nB = (x}, y);\n@endebnf",
            "괄호 누락",
            false,
        ),
        (
            "@startuml\nA -> B : 확인\n!assert 0\n@enduml",
            "단언 실패",
            false,
        ),
        (
            "@startuml\n!define osa https://raw.githubusercontent.com/Crashedmind/PlantUML-opensecurityarchitecture2-icons/master\n!include osa/User/all.puml\nlistsprites\n@enduml",
            "osa_user_audit",
            true,
        ),
    ] {
        let lang = source::format(text);
        assert_eq!(standalone::render(lang, text).is_ok(), valid);
        let native = standalone::preview(lang, text).unwrap();
        let page = foreign::to_flow(text).unwrap_or_else(|e| panic!("{text}: {e}"));
        let d = parse(&page.flow).unwrap();
        let view = d.view.as_ref().unwrap();
        assert_eq!(view.source(), text);
        assert_eq!(render(&d), native.svg);
        assert!(native.svg.contains(visible));
        assert!(view.recovery.is_none());
        assert_eq!(view.unsupported, native.unsupported);
        if !valid {
            assert!(view.unsupported.iter().any(|w| w.contains(visible)));
            assert!(!check(&d).is_empty());
        }
    }
    let external = "@startuml\n!include https://example.invalid/icons.puml\nlistsprites\n@enduml";
    assert!(standalone::preview("plantuml", external).is_err());
    assert!(foreign::to_flow(external).is_err());
}

#[test]
fn keep_explicit_line_breaks_empty_messages_and_custom_colors() {
    let source = "flow \"문서\" {\n task a \"접수\\n대기\"\n}";
    let d = parse(source).unwrap();
    assert_eq!(d.nodes[0].label, "접수\n대기");
    assert!(flow_intelligence::render(&d).contains("접수&#10;대기"));
    let xml = flow_intelligence::drawio_import::export(source).unwrap();
    assert!(xml.contains("접수&#xa;대기"));
    assert_eq!(
        flow_intelligence::drawio_import::import(&xml).unwrap()[0].flow,
        source
    );
    assert!(parse(&source.replace("접수\\n대기", "잘못된\\t문자")).is_err());
    let sequence = foreign::to_flow("@startuml\nA --> B\n@enduml").unwrap();
    let d = parse(&sequence.flow).unwrap();
    assert_eq!(d.edges[0].label, "");
    assert_eq!(d.edges[0].kind, "return");
    let flow = foreign::to_flow(
        "flowchart TD\n A[신청]-->B[완료]\n style A fill:#112233,stroke:#445566,color:#778899",
    )
    .unwrap();
    assert_eq!(
        parse(&flow.flow).unwrap().nodes[0].properties["flow.style"],
        "#112233 #445566 #778899"
    );
}

#[test]
fn shared_references_change_together_without_replacing_labels_or_comments() {
    for (before, after, key, collision) in [
        (
            "block\n  A space B\n  A-->B\n  %% A remains a comment",
            "block\n  Billing space B\n  Billing-->B\n  %% A remains a comment",
            "A",
            "B",
        ),
        (
            "gitGraph\n  commit\n  branch qa\n  commit\n  checkout main\n  merge qa",
            "gitGraph\n  commit\n  branch Billing\n  commit\n  checkout main\n  merge Billing",
            "qa",
            "main",
        ),
        (
            "flowchart LR\n  A-->B\n  B-->A\n  click A callback \"A\"",
            "flowchart LR\n  Billing-->B\n  B-->Billing\n  click Billing callback \"A\"",
            "A",
            "B",
        ),
    ] {
        let flow = foreign::to_flow(before).unwrap().flow;
        let view = parse(&flow).unwrap().view.unwrap();
        let id = &view
            .records
            .iter()
            .flat_map(|r| &r.fields)
            .find(|f| f.value == key)
            .unwrap()
            .id;
        let edited = source::edit(&flow, id, "Billing").unwrap();
        assert_eq!(parse(&edited).unwrap().view.unwrap().source(), after);
        assert!(
            source::changes(&flow, &edited)
                .unwrap()
                .iter()
                .any(|s| s.contains("Billing"))
        );
        assert!(source::edit(&flow, id, collision).is_err());
    }
}

#[test]
fn linked_rename_preserves_note_body_urls_and_keyword_literals() {
    let text = "@startuml\n:Foo:\nnote left of Foo [[https://example.org/Foo]]\nFoo stays in this note\nend note\nnote right of Foo\n[[https://example.org/Foo]]\nend note\n@enduml";
    for (source_text, name, changed) in [
        (
            text,
            "Foo",
            text.replace(":Foo:", ":Review:")
                .replace("of Foo", "of Review"),
        ),
        (
            "@startuml\n[Component] -left-> left\n[Component] -right-> right\n@enduml",
            "Component",
            "@startuml\n[Review] -left-> left\n[Review] -right-> right\n@enduml".into(),
        ),
    ] {
        let flow = foreign::to_flow(source_text).unwrap().flow;
        let find = |f: &str, key: &str| {
            parse(f)
                .unwrap()
                .view
                .unwrap()
                .records
                .into_iter()
                .flat_map(|r| r.fields)
                .find(|v| v.value == key)
                .unwrap()
                .id
        };
        let next = source::edit(&flow, &find(&flow, name), "Review").unwrap();
        assert_eq!(parse(&next).unwrap().view.unwrap().source(), changed);
        assert_eq!(
            source::edit(&next, &find(&next, "Review"), name).unwrap(),
            flow
        );
    }
}

#[test]
fn cli_edits_view_data_without_an_external_renderer() {
    let path = "examples/compat/budget.flow";
    let run = |args: &[&str]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_mumu"))
            .env("PATH", "")
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    let d: serde_json::Value = serde_json::from_str(&run(&["inspect", path])).unwrap();
    let id = d["diagram"]["view"]["records"][1]["fields"][1]["id"]
        .as_str()
        .unwrap();
    let next = run(&["edit", path, id, "45"]);
    let restored = run(&["view-source", path]);
    assert_eq!(
        parse(&next).unwrap().view.unwrap().source(),
        restored.replace("40", "45")
    );
    assert!(
        source::changes(&std::fs::read_to_string(path).unwrap(), &next)
            .unwrap()
            .iter()
            .any(|s| s.contains("45"))
    );
}
