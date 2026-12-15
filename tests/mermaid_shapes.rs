use flow_intelligence::{foreign, parse, render, standalone};

#[test]
fn repeated_references_keep_legacy_shapes() {
    let source = r#"flowchart LR
A((원)) --> B(((이중 원))) --> C([시작])
C --> D{{준비}} --> E>예외] --> F{판단}
F --> G[/우측/] --> H[\좌측\] --> I[/기본\] --> J[\반전/]
J --> K[사각] --> L(둥근 사각) --> M[[절차]] --> N[(저장소)]
N --> A"#;
    let model = foreign::model("mermaid", source).unwrap().unwrap();
    let shapes: Vec<_> = model
        .nodes
        .iter()
        .map(|n| n.shape.as_deref().unwrap())
        .collect();
    assert_eq!(
        shapes,
        [
            "circle", "dbl-circ", "stadium", "hex", "odd", "diam", "lean-r", "lean-l", "trap-b",
            "trap-t", "rect", "rounded", "fr-rect", "cyl"
        ]
    );
    assert_eq!(model.nodes[3].kind, "task");
    assert_eq!(model.nodes[5].kind, "decision");
    assert_eq!(model.edges.len(), 14);
    let svg = standalone::render("mermaid", source).unwrap().svg;
    assert_eq!(svg.matches("<circle ").count(), 3);
    for node in &model.nodes {
        assert!(svg.contains(&format!(">{}</text>", node.label)));
    }
}

#[test]
fn shape_aliases_share_geometry_and_preserve_custom_colors() {
    for (legacy, name) in [
        ("((문구))", "circ"),
        ("(((문구)))", "double-circle"),
        ("([문구])", "pill"),
        ("{{문구}}", "hexagon"),
        (">문구]", "odd"),
        (r"[/문구\]", "trapezoid"),
        (r"[\문구/]", "inv-trapezoid"),
        (r"[\문구\]", "lean-left"),
        ("[/문구/]", "lean-right"),
        ("(문구)", "rounded"),
        ("[문구]", "rect"),
        ("{문구}", "diamond"),
        ("[[문구]]", "subroutine"),
        ("[(문구)]", "cylinder"),
    ] {
        let glyph = |decl: &str| {
            let source =
                format!("flowchart TD\n A{decl}\n style A fill:#abc,stroke:#234567,color:#fed");
            let svg = standalone::render("mermaid", &source).unwrap().svg;
            assert!(svg.contains("fill='#aabbcc' stroke='#234567'"), "{name}");
            assert!(svg.contains("fill='#ffeedd'>문구</text>"));
            svg.split_once("<title>문구</title>").unwrap().1.to_owned()
        };
        assert_eq!(
            glyph(legacy),
            glyph(&format!("@{{shape:{name}, label:\"문구\"}}")),
            "{name}"
        );
    }
}

#[test]
fn circle_bounds_and_label_edits_stay_consistent() {
    let source = "flowchart LR\n A@{shape: circle, label: \"A & B\"} --> B";
    let data = foreign::inspect("mermaid", source).unwrap();
    let id = data["edits"][0]["id"].as_str().unwrap();
    let changed = foreign::edit("mermaid", source, id, "승인 후 검토").unwrap();
    assert_eq!(changed, source.replace("A & B", "승인 후 검토"));
    let svg = standalone::render("mermaid", &changed).unwrap().svg;
    let attr = |k: &str| {
        svg.split_once(&format!("data-{k}=\""))
            .unwrap()
            .1
            .split('"')
            .next()
            .unwrap()
    };
    assert_eq!(attr("rx"), attr("ry"));
    assert!(svg.contains(&format!("<circle cx=\"0\" cy=\"0\" r=\"{}\"", attr("rx"))));
    let d = parse("flow \"기존 작업\" {\n task a \"확인\"\n}").unwrap();
    assert!(render(&d).contains("data-shape=\"\""));
}
