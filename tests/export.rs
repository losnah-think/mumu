use flow_intelligence::{drawio, drawio_import, ir, parse};

#[test]
fn typed_diagram_has_real_cells_and_semantic_ids() {
    let d = parse(include_str!("../examples/presets/architecture.flow")).unwrap();
    let xml = drawio(&d);
    assert_eq!(
        xml.matches(" vertex=\"1\"").count(),
        d.groups.len() + d.nodes.len()
    );
    assert_eq!(xml.matches("relative=\"1\"").count(), d.edges.len());
    assert!(xml.contains("parent=\"group:전용\""));
    let model: serde_json::Value = serde_json::from_str(&ir(&d)).unwrap();
    assert_eq!(model["schema"], "drawio-skill/diagram-ir/v1");
    assert_eq!(model["nodes"][2]["properties"]["owner"], "분석 운영팀");
    assert_eq!(model["edges"][1]["kind"], "async");
    assert_eq!(model["edges"][1]["target"], "분석");
}

#[test]
fn parallel_edges_and_data_are_not_markup() {
    let d = parse(
        r#"flow "A & B" {
      start a "<script>"
      end b "닫기"
      a -> b when "편집 \"1\""
      a -> b when "편집 2"
      source b 9
    }"#,
    )
    .unwrap();
    let out = drawio(&d);
    assert!(!out.contains("<script>"));
    for expected in [
        "&lt;script&gt;",
        "A &amp; B",
        "&quot;1&quot;",
        "edge:a:b:1",
        "edge:a:b:2",
        "source_line",
    ] {
        assert!(out.contains(expected));
    }
}

fn cell<'a>(xml: &'a str, id: &str) -> &'a str {
    xml.split_once(&format!(r#"<mxCell id="{id}""#))
        .unwrap()
        .1
        .split_once("</mxCell>")
        .unwrap()
        .0
}

#[test]
fn return_path_stays_outside_the_review_step() {
    let xml = drawio(&parse(include_str!("../examples/purchase.flow")).unwrap());
    let edge = cell(&xml, "edge:반려:요청:1");
    assert!(edge.contains("entryX=1") && edge.contains("exitX=1"));
    assert_eq!(edge.matches("<mxPoint ").count(), 2);
}

#[test]
fn approval_and_rejection_use_different_ports_and_round_trip() {
    let source = include_str!("../examples/purchase.flow");
    let xml = drawio_import::export(source).unwrap();
    let approved = cell(&xml, "edge:승인:발주:1");
    assert!(approved.contains(r#"value="[승인]""#));
    assert!(approved.contains("exitX=0.5;exitY=1;entryX=0.5;entryY=0;"));
    assert!(!approved.contains("<mxPoint "));
    let rejected = cell(&xml, "edge:승인:반려:1");
    assert!(rejected.contains(r#"value="[반려]""#));
    assert!(rejected.contains("exitX=1;exitY=0.5;entryX=0.5;entryY=0;"));
    assert!(rejected.contains(r#"<mxGeometry relative="1" x="-"#));
    assert_eq!(rejected.matches("<mxPoint ").count(), 1);

    let attr = |id, name| -> i32 {
        cell(&xml, id)
            .split_once(&format!(r#" {name}=""#))
            .unwrap()
            .1
            .split_once('"')
            .unwrap()
            .0
            .parse()
            .unwrap()
    };
    let x = attr("반려", "x") + attr("반려", "width") / 2;
    let y = attr("승인", "y") + attr("승인", "height") / 2;
    assert!(rejected.contains(&format!(r#"<mxPoint x="{x}" y="{y}"/>"#)));
    assert_eq!(drawio_import::import(&xml).unwrap()[0].flow, source);
}

#[test]
fn approval_shortcut_does_not_cross_the_extra_review() {
    let xml = drawio(
        &parse(
            r#"flow "review" {
        start a "Request"
        decision b "Amount"
        decision c "Extra review"
        end d "Done"
        end e "Rejected"
        a -> b
        b -> c when "[high]"
        b -> d when "[low]"
        c -> d when "approved"
        c -> e when "rejected"
    }"#,
        )
        .unwrap(),
    );
    let shortcut = cell(&xml, "edge:b:d:1");
    assert!(shortcut.contains(r#"value="[low]""#));
    assert!(shortcut.contains("exitX=0;exitY=0.5;entryX=0;entryY=0.5;"));
    assert!(!shortcut.contains(r#"<mxPoint x="-"#));
    assert_eq!(shortcut.matches("<mxPoint ").count(), 2);
}

#[test]
fn manually_positioned_decisions_keep_their_free_ports() {
    let xml = drawio(&parse(include_str!("../examples/commerce/rules.flow")).unwrap());
    let rejection = cell(&xml, "edge:pay:free:1");
    assert!(rejection.contains("edgeStyle=orthogonalEdgeStyle;"));
    assert!(!rejection.contains("exitX="));
    assert!(rejection.contains(r#"value="[declined]""#));
}

#[test]
fn repeated_entries_share_a_terminal_segment_at_the_side_midpoint() {
    let source = r#"flow "rework" {
        start s "Submit"
        task a "Check"
        decision b "Team"
        decision c "Finance"
        decision d "Director"
        task r "Revise"
        task t "Review"
        end e "Done"
        s -> a -> b
        b -> c when "yes"
        b -> r when "no"
        c -> d when "yes"
        c -> r when "no"
        d -> e when "yes"
        d -> t when "no"
        t -> a
        r -> a
    }"#;
    let d = parse(source).unwrap();
    let xml = drawio(&d);
    for (first, second, port) in [
        ("edge:c:r:1", "edge:b:r:1", "entryX=1;entryY=0.5;"),
        ("edge:t:a:1", "edge:r:a:1", "entryX=0;entryY=0.5;"),
    ] {
        let tails = [first, second].map(|id| {
            let edge = cell(&xml, id);
            assert!(edge.contains("entryPerimeter=0;") && edge.contains(port));
            edge.rsplit_once("<mxPoint ").unwrap().1
        });
        assert_eq!(tails[0], tails[1]);
    }
    // Guards belong to their own approach, before the two wires share a trunk.
    for id in ["edge:b:r:1", "edge:c:r:1"] {
        assert!(cell(&xml, id).contains(r#"<mxGeometry relative="1" x="-0."#));
    }
    assert_eq!(
        flow_intelligence::render(&d)
            .matches("data-flow-join=")
            .count(),
        2
    );
}
