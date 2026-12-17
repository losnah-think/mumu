use flow_intelligence::{foreign, standalone};

fn svg(source: &str) -> String {
    let lang = if source.starts_with('@') {
        "plantuml"
    } else {
        "mermaid"
    };
    let actual = foreign::inspect(lang, source).unwrap();
    assert_eq!(actual["partial"], false, "{source}");
    standalone::render(lang, source).unwrap().svg
}

#[test]
fn er_arrows_preserve_optionality_direction_and_non_identifying_relations() {
    let out = svg(
        "erDiagram\nCUSTOMER ||--o{ ORDER : places\nORDER }o..o| INVOICE : billed\nPRODUCT }|--|| ORDER : covers",
    );
    for mark in ["er-one", "er-many", "er-opt-one", "er-opt-many"] {
        assert!(out.contains(&format!("url(#flow-{mark})")), "{out}");
        assert_eq!(out.matches(&format!(r#"id="flow-{mark}""#)).count(), 1);
    }
    assert!(out.contains("stroke-dasharray=\"7 4\""));
    let compact = svg("erDiagram\nID1||--o{ID2 : label");
    assert!(compact.contains("marker-end=\"url(#flow-er-opt-many)\""));
}

#[test]
fn class_multiplicities_and_stereotypes_are_separate_from_arrows() {
    let out =
        svg("classDiagram\nclass Team\n<<interface>> Team\nTeam \"1\" --> \"0..*\" Member : joins");
    assert_eq!(out.matches("class=\"multiplicity\"").count(), 2);
    assert!(out.contains(">0..*</text>"));
    assert!(out.contains(">«interface»</text>"));
    assert!(!out.contains("url(#flow-diamond)"));
}

#[test]
fn state_and_activity_control_nodes_are_not_business_tasks() {
    let state = svg(
        "stateDiagram-v2\nstate ready <<choice>>\n[*] --> ready\nready --> Paid : yes\nPaid --> [*]",
    );
    assert!(state.contains("M0 -19L20"));
    assert!(state.contains("r=\"14\""));
    assert!(state.contains("r=\"9\""));
    let activity = svg(
        "@startuml\nstart\nfork\n:문서 검토;\nfork again\n:결재 검토;\nend fork\nstop\n@enduml",
    );
    assert_eq!(activity.matches("width=\"104\" height=\"12\"").count(), 2);
    assert!(activity.contains("문서 검토"));
    let cases = svg(
        "@startuml\nswitch (단계)\ncase (A)\n:등록;\ncase (B)\n:폐기;\nendswitch\nstop\n@enduml",
    );
    assert!(cases.contains(">A</text>") && cases.contains(">B</text>"));
}

#[test]
fn flow_decorations_have_distinct_geometry_and_styles() {
    let out = svg(
        "flowchart LR\nA --o B\nB x--x C\nC ==> D\nstyle A fill:red,stroke-width:4px,stroke-dasharray:5 5",
    );
    assert!(out.contains("url(#flow-circle)"));
    assert_eq!(out.matches("url(#flow-cross)").count(), 2);
    assert!(out.contains("stroke-width=\"3.8\""));
    assert!(out.contains("fill='#ff0000'"));
    assert!(out.contains("stroke-width=\"4\" stroke-dasharray=\"5 5\""));
    let unsafe_style =
        "flowchart LR\nA --> B\nstyle A fill:url(https://example.invalid),stroke-width:0px";
    let out = standalone::render("mermaid", unsafe_style).unwrap();
    assert!(!out.svg.contains("example.invalid"));
    assert!(!out.unsupported.is_empty());
}

#[test]
fn component_actors_visibility_and_use_cases() {
    let out = svg("@startuml\nactor Clerk\nClerk --> (검토)\n@enduml");
    assert!(out.contains("<ellipse "));
    assert!(out.contains("M0 15V31"));
    let shown =
        svg("@startuml\ncomponent A\ncomponent B\ncomponent C\nA -- B\nhide @unlinked\n@enduml");
    assert!(shown.contains("data-id=\"A\""));
    assert!(!shown.contains("data-id=\"C\""));
}

#[test]
fn plant_trees_preserve_sides_and_work_breakdown_orientation() {
    let tree = svg("@startmindmap\n* root\n**[#orange] right\nleft side\n** left\n@endmindmap");
    let x = |label: &str| {
        tree.split_once(&format!("data-flow-label=\"{label}\""))
            .unwrap()
            .1
            .split_once("data-x=\"")
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .parse::<i32>()
            .unwrap()
    };
    assert!(x("left") < x("root") && x("root") < x("right"));
    assert!(tree.contains("fill='#ffa500'"));
    let tree = svg("@startwbs\n* 관리\n** 개발\n** 기획\n@endwbs");
    assert!(tree.contains("H") && tree.contains("V"));
}

#[test]
fn compact_er_and_multiline_activity_keep_literal_label_edits() {
    for (lang, text, label) in [
        ("mermaid", "erDiagram\nUser||--o{Order : places", "places"),
        (
            "mermaid",
            "erDiagram\nUser 1 to zero or more Order : places",
            "places",
        ),
        (
            "plantuml",
            "@startuml\nstart\n:Items\n* 승인\n* 검토;\nstop\n@enduml",
            "승인",
        ),
    ] {
        let info = foreign::inspect(lang, text).unwrap();
        let id = info["edits"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["label"] == label)
            .unwrap()["id"]
            .as_str()
            .unwrap();
        assert_eq!(
            foreign::edit(lang, text, id, "변경").unwrap(),
            text.replace(label, "변경")
        );
    }
}

#[test]
fn activity_aliases_and_bars_link_existing_nodes() {
    let source = "@startuml\n(*) --> ===F===\n--> \"first\" as A\nA --> ===J===\n===F=== --> \"second\"\n--> ===J===\n--> (*)\n@enduml";
    let out = svg(source);
    let model = foreign::model("plantuml", source).unwrap().unwrap();
    assert_eq!((model.nodes.len(), model.edges.len()), (6, 6));
    assert_eq!(out.matches("width=\"104\" height=\"12\"").count(), 2);
    assert_eq!(out.matches("data-flow-label=\"first\"").count(), 1);
}

#[test]
fn activity_split_backward_and_break_have_correct_exits() {
    let source = "@startuml\nstart\nsplit\n:입력;\nsplit again\n:조회;\nend split\nwhile (반복)\nif (끝) then\nbreak\nendif\n:지정;\nbackward:재시도;\nendwhile\nstop\n@enduml";
    let out = svg(source);
    assert!(out.contains("재시도"));
    let model = foreign::model("plantuml", source).unwrap().unwrap();
    let has = |from: &str, to: &str| {
        let id = |label: &str| &model.nodes.iter().find(|n| n.label == label).unwrap().id;
        model
            .edges
            .iter()
            .any(|e| &e.from == id(from) && &e.to == id(to))
    };
    for pair in [
        ("시작", "입력"),
        ("시작", "조회"),
        ("입력", "반복"),
        ("조회", "반복"),
        ("지정", "재시도"),
        ("재시도", "반복"),
        ("끝", "종료"),
    ] {
        assert!(has(pair.0, pair.1), "{pair:?}");
    }
}

#[test]
fn decorated_class_links_render_both_ends_and_validated_color() {
    let out = svg("classDiagram\nA <|--|> B\nB --() Service");
    assert!(out.contains("marker-start=\"url(#flow-triangle)\""));
    assert!(out.contains("marker-end=\"url(#flow-triangle)\""));
    assert!(out.contains("cy=\"23\" r=\"18\""));
    let out = svg("@startuml\nclass A\nclass B\nA -[#red,dotted,thickness=4]-> B\n@enduml");
    assert!(out.contains("stroke=\"#ff0000\" stroke-width=\"4\""));
    assert!(out.contains("stroke-dasharray=\"3 5\""));
}

#[test]
fn multiline_styled_actions_and_connectors_render_distinct_shapes() {
    let out = svg(
        "@startuml\nstart\n:신청서\n제출; <<#hotpink>>\n#blue:(A)\n:작업; <<procedure>>\nstop\n@enduml",
    );
    assert!(out.contains("fill='#ff69b4'") && out.contains("fill='#0000ff'"));
    assert!(out.contains("제출"));
}

#[test]
fn block_grid_keeps_merged_columns_spaces_and_nested_connections() {
    let source = "block-beta\ncolumns 3\nA:2 B\nspace:2 C\nblock:inner:3\ncolumns 2\nD E\nend\nA-- \"전달\" -->C\ninner-->B\nclassDef blue fill:#ccf,stroke:#456,stroke-width:3px\nclass D blue";
    let out = standalone::render("mermaid", source).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    let attr = |id: &str, key: &str| {
        let node = out.svg.split_once(&format!("data-id=\"{id}\"")).unwrap().1;
        node.split_once(&format!("data-{key}=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .parse::<i32>()
            .unwrap()
    };
    assert!(attr("A", "rx") > 2 * attr("B", "rx"));
    assert_eq!(attr("B", "x"), attr("C", "x"));
    assert_eq!(attr("D", "y"), attr("E", "y"));
    assert!(attr("inner", "rx") > attr("D", "rx"));
    assert!(!out.svg.contains("data-id=\"space\""));
    assert!(out.svg.contains("전달") && out.svg.contains("fill='#ccccff'"));
    assert_eq!(out.svg.matches("marker-end=\"url(#flow-tip)\"").count(), 2);
}

#[test]
fn block_arrow_direction_and_invalid_grid_rules() {
    let source = "block\ncolumns 2\nA<[\"Next\"]>(right) B<[\"결과\"]>(x,down)";
    let out = standalone::render("mermaid", source).unwrap();
    assert!(out.unsupported.is_empty());
    assert_eq!(out.svg.matches("fill=\"#dcebf9\"").count(), 2);
    assert!(out.svg.contains("결과"));
    for invalid in [
        "block\ncolumns 0\nA",
        "block\ncolumns 2\nx:3",
        "block\nblock:group\nA",
        "block\nA\nend",
        "block\ncolumns 2147483647\nA",
        "block\nA<[\"T\"]>(wrong)",
    ] {
        assert!(standalone::render("mermaid", invalid).is_err(), "{invalid}");
    }
    let partial = standalone::render("mermaid", "block\nA\nstyle A fill#abc").unwrap();
    assert!(!partial.unsupported.is_empty());
}

#[test]
fn empty_splits_do_not_multiply_implicit_edges() {
    let src = format!(
        "@startuml\nstart\n{}:작업;\nstop\n@enduml",
        "split\nsplit again\nend split\n".repeat(48)
    );
    let d = foreign::model("plantuml", &src).unwrap().unwrap();
    assert_eq!(d.edges.len(), 2);
    assert_eq!(foreign::inspect("plantuml", &src).unwrap()["partial"], true);
}

#[test]
fn nested_composite_state_renders_edited_description() {
    let s = "stateDiagram-v2\n[*] --> Active\nActive: 처리 중\nstate Active {\n[*] --> Verify\nVerify --> [*]\nVerify: 검증\n}";
    let info = foreign::inspect("mermaid", s).unwrap();
    let after = foreign::edit(
        "mermaid",
        s,
        info["edits"][0]["id"].as_str().unwrap(),
        "확인 중",
    )
    .unwrap();
    let rendered = svg(&after);
    assert!(
        rendered.contains("uml-container")
            && rendered.contains("확인 중")
            && rendered.contains("검증")
    );
    assert!(!rendered.contains("처리 중"));
    assert_ne!(svg(s), rendered);
}

#[test]
fn deployment_ports_and_notes_remain_attached_to_their_targets() {
    let s = "@startuml\nnode Server {\ncomponent Gateway {\nportin incoming\nportout outgoing\ncomponent Worker\nincoming --> Worker\nWorker --> outgoing\n}\n}\nnote right of Server\n전용 서버\nend note\n@enduml";
    let out = svg(s);
    assert_eq!(out.matches("class=\"uml-container\"").count(), 2);
    assert!(out.contains("class=\"note-anchor\""));
    assert_eq!(out.matches(">전용 서버</text>").count(), 1);
    let property = |id: &str, k: &str| {
        out.split_once(&format!("data-id=\"{id}\""))
            .unwrap()
            .1
            .split_once(&format!("data-{k}=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
            .parse::<i32>()
            .unwrap()
    };
    assert_eq!(
        property("incoming", "x"),
        property("Gateway", "x") - property("Gateway", "rx")
    );
    assert_eq!(
        property("outgoing", "x"),
        property("Gateway", "x") + property("Gateway", "rx")
    );
}

#[test]
fn uml_scoped_aliases_qualifiers_and_repeated_partitions_edit_safely() {
    let source = "@startuml\nrectangle \"Model A\" <<Concept>> as model {\ncomponent \"Service\" as srv\n}\n@enduml";
    let rendered = svg(source);
    assert!(rendered.contains("«Concept»") && rendered.contains("Service"));
    let qualifier = svg("@startuml\nclass A\nclass B\nA [계정] - B\n@enduml");
    assert!(qualifier.contains("class=\"qualifier\"") && qualifier.contains("계정"));
    let groups = "@startuml\npartition 담당자 {\nstart\n:작성;\n}\npartition 검토팀 {\n:검토;\n}\npartition 담당자 {\nstop\n}\n@enduml";
    let info = foreign::inspect("plantuml", groups).unwrap();
    let id = info["edits"][0]["id"].as_str().unwrap();
    assert_eq!(
        foreign::edit("plantuml", groups, id, "작성자").unwrap(),
        groups.replace("담당자", "작성자")
    );
    assert!(foreign::edit("plantuml", groups, id, "검토팀").is_err());
}
