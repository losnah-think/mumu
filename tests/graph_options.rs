use flow_intelligence::standalone::render;
fn xy(svg: &str, id: &str, key: &str) -> i32 {
    let part = svg.split_once(&format!("data-id=\"{id}\"")).unwrap().1;
    part.split_once(&format!("data-{key}=\""))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
        .parse()
        .unwrap()
}
#[test]
fn mermaid_grid_uses_explicit_cells_and_gaps() {
    let s = "---\nconfig:\n  layout: grid\n  grid:\n    columnGap: 45\n    placements:\n      C: {row: 2, column: 2}\n---\nflowchart TB\nA@{row: 1, column: 1} --> B@{row: 1, column: 2}\nB --> C";
    let r = render("mermaid", s).unwrap();
    assert!(r.unsupported.is_empty(), "{:?}", r.unsupported);
    let svg = &r.svg;
    assert_eq!(xy(svg, "A", "y"), xy(svg, "B", "y"));
    assert!(xy(svg, "C", "y") > xy(svg, "B", "y"));
    assert_eq!(xy(svg, "B", "x"), xy(svg, "C", "x"));
    assert_eq!(
        xy(svg, "B", "x") - xy(svg, "A", "x"),
        xy(svg, "A", "rx") + xy(svg, "B", "rx") + 45
    );
    assert!(
        !render("mermaid", &s.replace("row: 1", "row: -1"))
            .unwrap()
            .unsupported
            .is_empty()
    );
}
#[test]
fn plant_styles_are_scoped_and_cannot_execute_css() {
    let text = "@startuml\nskinparam backgroundColor #123abc\nskinparam arrowColor orange\nskinparam class {\n BackgroundColor #a0a\n BorderColor blue\n FontColor black\n}\nclass A\nclass B\nA --> B\n@enduml";
    let result = render("plantuml", text).unwrap();
    for c in ["#123abc", "#ffa500", "#aa00aa", "#0000ff", "#000000"] {
        assert!(result.svg.contains(c), "{c} {}", result.svg);
    }
    let bad = render(
        "plantuml",
        &text.replace("#a0a", "url(https://example.invalid/x)"),
    )
    .unwrap();
    assert!(!bad.svg.contains("example.invalid") && !bad.unsupported.is_empty());
    let tree = "@startmindmap\n<style>\nmindmapDiagram {\n .green {\n BackgroundColor lightgreen\n }\n}\n</style>\n* Plan\n** Review <<green>>\n** Publish\n@endmindmap";
    assert_eq!(
        render("plantuml", tree)
            .unwrap()
            .svg
            .matches("#90ee90")
            .count(),
        1
    );
}
#[test]
fn mermaid_tree_colors_follow_depth() {
    let s = "---\nconfig:\n  mindmap:\n    colorBy: depth\n  themeVariables:\n    cScale1: '#456abc'\n---\nmindmap\n  root((Main))\n    a[A]\n    b[B]\n      c[C]\n";
    let r = render("mermaid", s).unwrap();
    assert_eq!(r.svg.matches("#456abc").count(), 2);
}

#[test]
fn mermaid_edge_identity_and_styles_do_not_make_nodes() {
    let text = "flowchart LR\nA route@--> B\nroute@{ animation: fast, step: 2 }\nlinkStyle 0 stroke:#347ade,stroke-width:3px";
    let out = render("mermaid", text).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for item in [
        "data-edge-id=\"route\"",
        "stroke=\"#347ade\"",
        "stroke-width=\"3\"",
        "dur=\"0.6s\"",
        ">2</text>",
    ] {
        assert!(out.svg.contains(item), "{item}");
    }
    assert_eq!(out.svg.matches(" data-id=").count(), 2);
    let unknown = render(
        "mermaid",
        &text.replace("fast", "url(http://example.invalid)"),
    )
    .unwrap();
    assert!(!unknown.unsupported.is_empty() && !unknown.svg.contains("example.invalid"));
}
#[test]
fn agent_roles_swimlanes_and_usecase_boundaries() {
    let agent=render("mermaid","agentflow LR\nflow check[Review]\nA[Request]@{ shape: input }\nB[Verify]@{ shape: tool }\nA --> B\nend").unwrap();
    assert!(agent.svg.contains("data-shape=\"fr-rect\"") && agent.svg.contains("Review"));
    let lanes=render("mermaid","swimlane-beta LR\nsubgraph sales [Sales]\nA([Start])\nend\nsubgraph Ops\nB{Ready?}\nend\nA --> B").unwrap();
    assert!(
        lanes.unsupported.is_empty() && lanes.svg.contains("Sales") && lanes.svg.contains("Ops")
    );
    let cases = render(
        "mermaid",
        "usecase-beta\nactor Admin\nCheckout ..> : include Payment\nAdmin --> Checkout",
    )
    .unwrap();
    assert!(cases.svg.contains("«include»") && cases.svg.contains("data-kind=\"person\""));
}

#[test]
fn plant_styles_apply_to_the_right_objects() {
    let source = "@startuml\nskinparam componentStyle uml1\nskinparam component {\n BackgroundColor<< static lib >> DarkKhaki\n FontName Courier\n FontSize 19\n Shadowing true\n}\n[Gateway] <<static lib>>\n[Database]\n@enduml";
    let out = render("plantuml", source).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    assert_eq!(out.svg.matches("#bdb76b").count(), 1);
    for flag in [
        "font-family=\"Courier\"",
        "font-size=\"19\"",
        "filter=\"url(#flow-shadow)\"",
        "y=\"-14\" width=\"20\"",
    ] {
        assert!(
            out.svg
                .split(" data-id=")
                .skip(1)
                .all(|node| node.contains(flag)),
            "{flag}"
        );
    }
    let bad = render(
        "plantuml",
        &source.replace("Courier", "url(https://example.invalid/font)"),
    )
    .unwrap();
    assert!(!bad.svg.contains("example.invalid") && !bad.unsupported.is_empty());
}
#[test]
fn plant_condition_merge_and_inheritance_thresholds() {
    let source = "@startuml\nskinparam conditionEndStyle hline\n:A;\nif (decision) then (yes)\n:B;\nelse (no)\n:D;\nendif\n:C;\n@enduml";
    let join = render("plantuml", source).unwrap();
    assert!(
        join.unsupported.is_empty()
            && join.svg.contains("data-kind=\"merge\"")
            && join.svg.contains("width=\"104\"")
    );
    assert!(
        !render("plantuml", &source.replace("hline", "unsupported"))
            .unwrap()
            .unsupported
            .is_empty()
    );
    let source = "@startuml\nskinparam groupInheritance 2\nA <|-- B\nA <|-- C\nA <|-- D\n@enduml";
    for (threshold, count) in [("2", 1), ("4", 3)] {
        let out = render("plantuml", &source.replace('2', threshold)).unwrap();
        assert_eq!(
            out.svg
                .matches("marker-end=\"url(#flow-triangle)\"")
                .count(),
            count
        );
    }
}

#[test]
fn agentflow_rank_and_peer_spacing() {
    let source = "---\nconfig:\n  agentflow:\n    nodeSpacing: 75\n    rankSpacing: 91\n---\nagentflow TB\nA[Review] --> B[Save]\nA --> C[Decline]";
    let out = render("mermaid", source).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    let s = &out.svg;
    assert_eq!(
        (xy(s, "B", "x") - xy(s, "C", "x")).abs(),
        xy(s, "B", "rx") + xy(s, "C", "rx") + 75
    );
    assert_eq!(
        xy(s, "B", "y") - xy(s, "A", "y"),
        xy(s, "B", "ry") + xy(s, "A", "ry") + 91
    );
}

#[test]
fn inert_plant_links_preserve_labels_and_do_not_load_targets() {
    let source = "@startuml\nskinparam hyperlinkColor red\nskinparam hyperlinkUnderline 5\nstart\n:[[file:///secret{hidden tooltip} Read docs]];\n:[[https://example.invalid]];\nstop\n@enduml";
    let out = render("plantuml", source).unwrap();
    for flag in [
        "Read docs",
        "↗",
        "fill=\"#ff0000\"",
        "text-decoration-thickness=\"5px\"",
    ] {
        assert!(out.svg.contains(flag), "{flag}");
    }
    for omitted in ["example.invalid", "secret", "hidden tooltip", "href="] {
        assert!(!out.svg.contains(omitted));
    }
    let class=render("plantuml","@startuml\nclass A [[https://example.invalid]]\nclass B\nA -- B : [[search{some explanation} More info]]\n@enduml").unwrap();
    assert!(
        class.svg.contains("More info")
            && class.svg.contains("data-flow-link=\"inert\"")
            && !class.svg.contains("example.invalid")
    );
}

#[test]
fn business_roles_cards_and_ignored_page_breaks() {
    let out = render(
        "plantuml",
        "@startuml\nactor/ Client\nusecase/ Verify\nClient --> Verify\n@enduml",
    )
    .unwrap();
    assert!(
        out.svg.contains("data-business=\"actor\"")
            && out.svg.contains("data-business=\"usecase\"")
    );
    let cards = render("plantuml", "@startuml\ncard A\ncard B\nA --> B\n@enduml").unwrap();
    assert_eq!(cards.svg.matches("data-kind=\"card\"").count(), 2);
    assert!(cards.unsupported.is_empty());
    let page = render(
        "plantuml",
        "@startuml\nignore newpage\nA -> B : before\nnewpage ignoredTitle\nB -> A : after\n@enduml",
    )
    .unwrap();
    assert_eq!(page.svg.matches("<svg ").count(), 1);
    assert!(
        page.svg.contains("before")
            && page.svg.contains("after")
            && !page.svg.contains("ignoredTitle")
    );
}
