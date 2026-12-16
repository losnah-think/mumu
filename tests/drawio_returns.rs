use flow_intelligence::{
    drawio,
    drawio_import::{export, import, svg},
    parse,
};

const CAPITAL: &str = include_str!("../examples/advanced/capital.flow");

#[test]
fn numbered_returns_use_editable_cells_without_adding_logical_edges() {
    let d = parse(CAPITAL).unwrap();
    let xml = drawio(&d);
    let pills = xml.matches(r#"data-kind="mumu-return""#).count();
    assert_eq!(pills, 14);
    assert_eq!(xml.matches(r#"data-kind="mumu-destination""#).count(), 10);
    assert_eq!(xml.matches(r#"target="mumu:return:"#).count(), pills);
    assert_eq!(xml.matches(r#"id="mumu:destination:기안""#).count(), 1);
    assert_eq!(xml.matches(r#" edge="1""#).count(), d.edges.len());
    assert!(xml.contains("↩ 01  투자 품의서 작성"));
    for file in [export(CAPITAL).unwrap(), svg(CAPITAL).unwrap()] {
        let pages = import(&file).unwrap();
        assert_eq!(pages[0].flow, CAPITAL);
        assert!(pages[0].warnings.is_empty());
    }
    let imported = parse(&import(&xml).unwrap()[0].flow).unwrap();
    assert_eq!(imported.nodes.len(), d.nodes.len());
    assert_eq!(imported.edges.len(), d.edges.len());
    for (a, b) in imported.edges.iter().zip(&d.edges) {
        assert_eq!((&a.from, &a.to), (&b.from, &b.to));
    }
}

#[test]
fn editing_the_real_destination_keeps_the_rework_links() {
    let xml = export(CAPITAL).unwrap().replacen(
        r#"value="투자 품의서 작성""#,
        r#"value="투자안 &amp; 첨부 작성""#,
        1,
    );
    let page = &import(&xml).unwrap()[0];
    let d = parse(&page.flow).unwrap();
    assert!(
        d.nodes
            .iter()
            .any(|n| n.id == "기안" && n.label == "투자안 & 첨부 작성")
    );
    assert_eq!(d.edges.iter().filter(|e| e.to == "기안").count(), 6);
    assert!(!d.nodes.iter().any(|n| n.label.starts_with('↩')));
}

#[test]
fn changed_pills_and_rewired_edges_are_not_silently_restored() {
    let xml = export(CAPITAL).unwrap();
    let updated = xml.replacen("↩ 01  투자 품의서 작성", "새 검토 작업", 1);
    let page = &import(&updated).unwrap()[0];
    let d = parse(&page.flow).unwrap();
    let task = d.nodes.iter().find(|n| n.label == "새 검토 작업").unwrap();
    assert!(d.edges.iter().any(|e| e.to == task.id));
    assert!(page.warnings.iter().any(|s| s.contains("복귀")));
    let rewired = xml.replace(
        r#"target="mumu:return:edge:수요보완:기안:1""#,
        r#"target="설계""#,
    );
    let d = parse(&import(&rewired).unwrap()[0].flow).unwrap();
    assert!(
        d.edges
            .iter()
            .any(|e| e.from == "수요보완" && e.to == "설계")
    );
}

#[test]
fn direct_rejections_arrive_at_the_top_of_each_numbered_return() {
    let mut flow = String::from("flow \"재검토\" {\nstart s \"신청\"\ntask q0 \"작성\"\n");
    for i in 1..=6 {
        flow += &format!("decision q{i} \"{i}차 승인\"\n");
    }
    flow += "end q7 \"완료\"\ns -> q0 -> q1\n";
    for i in 1..=6 {
        flow += &format!(
            "q{i} -> q{} when \"승인\"\nq{i} -> q0 when \"반려\"\n",
            i + 1
        );
    }
    flow.push('}');
    let moved = flow.replace('}', "position q0 16 108\n}");
    for source in [flow, moved] {
        let xml = drawio(&parse(&source).unwrap());
        let edges: Vec<_> = xml
            .split("</mxCell>")
            .filter(|s| s.contains("target=\"mumu:return:"))
            .collect();
        assert_eq!(edges.len(), 6);
        for edge in edges {
            assert!(edge.contains("exitX=1;exitY=0.5;entryX=0.5;entryY=0;"));
            assert_eq!(edge.matches("<mxPoint ").count(), 1);
        }
        assert_eq!(xml.matches("↩ 01  작성").count(), 6);
    }
}
