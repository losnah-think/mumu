use flow_intelligence::{Kind, check, compare, parse, render};

const ARCH: &str = include_str!("../examples/presets/architecture.flow");
const BPMN: &str = include_str!("../examples/presets/bpmn.flow");

#[test]
fn all_presets_parse_and_have_connected_samples() {
    for (kind, source) in [
        (Kind::Erd, include_str!("../examples/presets/erd.flow")),
        (Kind::Class, include_str!("../examples/presets/class.flow")),
        (Kind::C4, include_str!("../examples/presets/c4.flow")),
        (Kind::Architecture, ARCH),
        (Kind::Ml, include_str!("../examples/presets/ml.flow")),
        (Kind::Sysml, include_str!("../examples/presets/sysml.flow")),
        (Kind::Bpmn, BPMN),
        (
            Kind::Network,
            include_str!("../examples/presets/network.flow"),
        ),
        (
            Kind::Swimlane,
            include_str!("../examples/presets/swimlane.flow"),
        ),
    ] {
        let diagram = parse(source).unwrap();
        assert_eq!(diagram.kind, kind);
        assert_eq!(
            serde_json::to_value(kind).unwrap(),
            source.split_whitespace().next().unwrap()
        );
        assert!(
            diagram
                .nodes
                .iter()
                .all(|n| diagram.edges.iter().any(|e| e.from == n.id || e.to == n.id))
        );
        assert!(check(&diagram).is_empty(), "{kind:?} {:?}", check(&diagram));
        assert!(compare(&diagram, &diagram).is_empty());
        let svg = render(&diagram);
        for node in &diagram.nodes {
            assert!(svg.contains(&format!("data-id=\"{}\"", node.id)));
        }
    }
}

#[test]
fn revision_preserves_and_compares_typed_metadata() {
    let base = parse(ARCH).unwrap();
    let analysis = &base.nodes[2];
    assert_eq!(analysis.owner.as_deref(), Some("분석 운영팀"));
    assert_eq!(analysis.group.as_deref(), Some("전용"));
    assert_eq!(analysis.properties["environment"], "production");
    assert_eq!(base.groups[1].kind, "group");
    let changed = ARCH
        .replace("as async", "as sync")
        .replace("production", "test")
        .replace("분석 운영팀", "서비스팀")
        .replace("전용 환경", "격리 환경")
        .replace(
            "\n}",
            "\n theme dark\n field 분석 \"CPU\"\n shape 분석 \"mxgraph.networks.server\"\n}",
        );
    let updated = parse(&changed).unwrap();
    let diff = compare(&base, &updated);
    for what in [
        "관계",
        "그룹",
        "담당자",
        "테마",
        "세부 항목",
        "도형",
        "속성",
    ] {
        assert!(diff.iter().any(|v| v.contains(what)), "{what} {diff:?}");
    }
}

#[test]
fn sequence_and_class_edges_have_types() {
    let s=parse("sequence \"메시지\" {\nactor A \"기관\"\nobject B \"결재\"\nA -> B \"신청\" as async\nB -> A \"회신\" as return\n}").unwrap();
    assert_eq!(s.edges[1].kind, "return");
    let c=parse("class \"구성\" {\nclass A \"물품\"\nclass B \"항목\"\nclass C \"기록\"\nA -> B -> C as inherits\n}").unwrap();
    assert_eq!(c.edges.len(), 2);
    assert!(c.edges.iter().all(|e| e.kind == "inherits"));
}

#[test]
fn invalid_kind_property_shape_and_reference_are_rejected_at_their_lines() {
    for bad in [
        "router b \"라우터\"",
        "a -> a as inherits",
        "task t \"단계\" in 없는그룹",
        "group a \"중복\"",
        "field b \"미등록\"",
        "shape a \"mxgraph.networks.server;image=http://example.org\"",
        "shape a \"mxgraph.\\u003Cx\\u003E\"",
        "shape a \"mxgraph..server\"",
        "property a __proto__ \"금지\"",
        "property a owner \"예약어\"",
        "theme neon",
    ] {
        let input = format!("flow \"검사\" {{\n task a \"작업\"\n {bad}\n}}");
        assert_eq!(parse(&input).unwrap_err().line, 3, "{bad}");
    }
    for repeated in [
        "owner a \"A\"",
        "shape a \"mxgraph.networks.server\"",
        "theme default",
        "property a 팀 \"A\"",
    ] {
        let input = format!("flow \"검사\" {{\n task a \"작업\"\n {repeated}\n {repeated}\n}}");
        assert_eq!(parse(&input).unwrap_err().line, 4);
    }
    let too_many = "field a \"x\"\n".repeat(25);
    assert!(parse(&format!("erd \"확장\" {{\n table a \"구매\"\n{too_many}}}")).is_err());
}

#[test]
fn bpmn_notes_never_create_process_paths_and_swimlanes_need_owners() {
    let notes = BPMN.replace(
        "\n}",
        "\n data 증빙 \"영수증\"\n 증빙 -> 지급 as association\n}",
    );
    assert!(check(&parse(&notes).unwrap()).is_empty());
    let broken = BPMN.replace("지급 -> 완료", "지급 -> 완료 as message");
    assert!(
        check(&parse(&broken).unwrap())
            .iter()
            .any(|w| w.code == "dead_end")
    );
    let lanes = parse("swimlane \"인계\" {\nstart A \"접수\"\nend B \"처리\"\nA -> B\n}").unwrap();
    assert!(check(&lanes).iter().any(|w| w.code == "missing_lane"));
}

#[test]
fn preserves_as_identifier_and_enforces_chain_limit() {
    let seq = parse(
        "sequence \"이름\" {\nactor A \"발신자\"\nactor as \"접수자\"\nA -> as \"신청\"// 비고\n}",
    )
    .unwrap();
    assert_eq!(seq.edges[0].to, "as");
    let chain = |n| {
        format!(
            "flow \"검사\" {{\ntask as \"단계\"\nas{} as normal\n}}",
            " -> as".repeat(n)
        )
    };
    assert_eq!(parse(&chain(512)).unwrap().edges.len(), 512);
    assert!(parse(&chain(513)).is_err());
}
