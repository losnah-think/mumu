use flow_intelligence::{Kind, analyze_flow, check, compare, parse, render};
const SAMPLE: &str = include_str!("../examples/purchase.flow");
const MIND: &str = include_str!("../examples/system.flow");
const SEQ: &str = include_str!("../examples/sequence.flow");

#[test]
fn purchase_has_one_deliberate_loop() {
    let p = analyze_flow(SAMPLE, "").unwrap();
    assert_eq!(p.diagram.nodes.len(), 6);
    assert_eq!(p.diagram.edges.len(), 6);
    assert_eq!(
        p.warnings.iter().map(|w| w.code).collect::<Vec<_>>(),
        ["cycle"]
    );
    assert!(p.svg.contains("구매팀 검토") && p.svg.contains("반려"));
}

#[test]
fn maps_and_participants() {
    let m = parse(MIND).unwrap();
    assert_eq!(m.kind, Kind::Mindmap);
    assert_eq!(m.nodes.len(), 11);
    assert_eq!(m.edges[2].from, "n1");
    let s = parse(SEQ).unwrap();
    assert_eq!(s.edges.len(), 4);
    assert!(check(&s).is_empty());
    assert!(render(&s).contains("결재 상신"));
}

#[test]
fn invalid_and_untrusted_input() {
    assert_eq!(
        parse("flow \"x\" {\n start a \"s\"\n a->없는노드\n}")
            .unwrap_err()
            .line,
        3
    );
    for bad in [
        "",
        "\u{feff} #빈 파일",
        "flow \"x\" {\n}",
        "flow \"x\" {\nstart a \"a\"\nstart a \"b\"\n}",
        "mindmap \"x\" {\n\"제목\" {\n}",
        "mindmap \"x\" {\n}\n}",
        "flow \"x\" {\ntask a \"abc\\n\"\n}",
        "flow \"x\" {\ntask a \"a\"\nsource a 0\n}",
        "flow \"x\" {\ntask a \"a\"\nposition a 50001 1\n}",
        "flow \"x\" {\ntask a \"a\"\na ->\n}",
    ] {
        assert!(parse(bad).is_err(), "{bad}");
    }
    assert!(parse(&" ".repeat(262145)).is_err());
    let s = render(&parse("flow \"<evil>\" {\ntask a \"<script>&\\\"\"\n}").unwrap());
    assert!(!s.contains("<script>") && !s.contains("<evil>") && s.contains("&lt;script&gt;"));
}

#[test]
fn review_and_diff() {
    let d = parse("flow \"x\" {\ndecision a \"반복\"\ntask b \"반복\"\na->a\na->a\n}").unwrap();
    let warnings = check(&d);
    for code in [
        "missing_start",
        "missing_end",
        "duplicate_label",
        "duplicate_edge",
        "cycle",
        "dead_end",
        "branch",
    ] {
        assert!(warnings.iter().any(|w| w.code == code), "{code}");
    }
    let before = parse(SAMPLE).unwrap();
    let v = SAMPLE
        .replace("구매팀 검토", "예산 검토")
        .replace("when \"승인\"", "when \"합의\"")
        .replace("반려 -> 요청", "반려 -> 완료");
    let after = parse(&v).unwrap();
    let changes = compare(&before, &after);
    assert_eq!(changes.len(), 4);
    assert!(changes.iter().any(|v| v.contains("합의")));
    assert!(check(&after).is_empty());
    assert!(compare(&before, &before).is_empty());
}

#[test]
fn coordinates_comments_and_sources() {
    let text = MIND.replace("\n}", "\n source n1 5\n position n1 -10 500 # 변경\n}");
    let m = parse(&text).unwrap();
    assert_eq!(m.nodes[1].source, Some(5));
    assert_eq!(m.nodes[1].pos, Some((-10, 500)));
    assert!(render(&m).contains("data-x=\"-10\""));
}

const CONTROL: &str = include_str!("../examples/advanced/approval.flow");

#[test]
fn a_prerequisite_is_checked_on_every_path_including_a_retry() {
    let inspect = |source: &str| {
        check(&parse(source).unwrap())
            .into_iter()
            .map(|w| w.code)
            .collect::<Vec<_>>()
    };
    assert_eq!(inspect(CONTROL), ["cycle"]);
    let changed = CONTROL
        .replace("require 발주 after 검토", "")
        .replace("#E4F3FF", "#CCFFFF");
    let delta = compare(&parse(CONTROL).unwrap(), &parse(&changed).unwrap());
    assert!(delta.iter().any(|s| s.contains("노드 색상")));
    assert!(delta.iter().any(|s| s.contains("필수 선행 단계")));
    let bypass = CONTROL.replace("요청 -> 검토", "요청 -> 발주\n  요청 -> 검토");
    assert!(inspect(&bypass).contains(&"bypassed_prerequisite"));
    let disconnected = CONTROL.replace("승인 -> 발주 when \"승인\"", "");
    assert!(inspect(&disconnected).contains(&"unverified_prerequisite"));
    for invalid in [
        "require 발주 after 발주",
        "require 발주 after 미등록",
        "require 발주 after 검토\n  require 발주 after 검토",
    ] {
        assert!(parse(&CONTROL.replace("require 발주 after 검토", invalid)).is_err());
    }
}

#[test]
fn explicit_style_survives_theme_and_exports() {
    let d = parse(&CONTROL.replace("direction left", "direction left\n  theme dark")).unwrap();
    let svg = render(&d);
    let drawio = flow_intelligence::drawio(&d);
    let ir = flow_intelligence::ir(&d);
    for color in ["#E4F3FF", "#185BA3", "#10284D"] {
        assert!(
            svg.contains(color) && drawio.contains(color) && ir.contains(color),
            "{color}"
        );
    }
    assert!(drawio.contains("fillColor=#E4F3FF"));
    for token in ["#E4F3FZ", "url(a)", "#123", "#FFFFFF;html=1"] {
        assert!(parse(&CONTROL.replace("#E4F3FF", token)).is_err());
    }
}

#[test]
fn literal_edits_preserve_record_keys_paths_and_format() {
    use flow_intelligence::foreign::{edit, inspect};
    for (lang, raw) in [
        (
            "mermaid",
            "eventmodeling\ntf 03 evt Cart.ItemAdded { description: string }",
        ),
        ("mermaid", "treeView-beta\n└── ItemAdded/ ## comment"),
        ("plantuml", "@startfiles\n/cart/ItemAdded\n@endfiles"),
        (
            "plantuml",
            "@startjson\n{\"key\": \"ItemAdded\", \"n\": 12}\n@endjson",
        ),
        (
            "plantuml",
            "@startyaml\ntitle: ItemAdded\ncount: 42\n@endyaml",
        ),
    ] {
        let data = inspect(lang, raw).unwrap();
        let first = &data["edits"][0];
        assert_eq!(first["label"], "ItemAdded", "{raw}");
        let next = edit(lang, raw, first["id"].as_str().unwrap(), "ItemRemoved").unwrap();
        assert_eq!(next, raw.replace("ItemAdded", "ItemRemoved"));
        assert!(edit(lang, raw, first["id"].as_str().unwrap(), "item\ncommand").is_err());
    }
}
