use flow_intelligence::{
    drawio,
    drawio_import::{export, import, svg},
    parse,
};
use std::collections::{HashMap, HashSet};

const CAPITAL: &str = include_str!("../examples/advanced/capital.flow");
const SETTLEMENT: &str = include_str!("../examples/advanced/settlement.flow");

fn attribute<'a>(s: &'a str, key: &str) -> &'a str {
    s.split_once(&format!(" {key}=\""))
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

#[test]
fn each_rejection_and_return_connects_real_editable_cells() {
    for (source, count) in [(CAPITAL, 14), (SETTLEMENT, 16)] {
        let d = parse(source).unwrap();
        let xml = drawio(&d);
        assert_eq!(xml.matches(r#" vertex="1""#).count(), d.nodes.len());
        assert_eq!(xml.matches(r#" edge="1""#).count(), d.edges.len());
        for helper in ["mumu:return:", "mumu:destination:", "data-return-", "↩"] {
            assert!(!xml.contains(helper));
        }
        let edges = xml
            .split("</mxCell>")
            .filter(|s| s.contains(r#" edge="1""#));
        let bounds: HashMap<_, _> = xml
            .split("</mxCell>")
            .filter(|s| s.contains(r#" vertex="1""#))
            .map(|s| {
                let top: i32 = attribute(s, "y").parse().unwrap();
                let height: i32 = attribute(s, "height").parse().unwrap();
                (attribute(s, "id"), (top, top + height))
            })
            .collect();
        let corrections: HashSet<_> = d
            .edges
            .iter()
            .filter(|e| e.label == "반려")
            .map(|e| &e.to)
            .collect();
        let mut returns = 0;
        let mut arrivals = HashSet::new();
        for (cell, edge) in edges.zip(&d.edges) {
            assert_eq!(attribute(cell, "source"), edge.from);
            assert_eq!(attribute(cell, "target"), edge.to);
            let style = attribute(cell, "style");
            assert!(style.contains("jumpStyle=arc;jumpSize=12;"));
            assert!(style.contains("exitPerimeter=0;entryPerimeter=0;"));
            // These are the exact vertices of a diamond and the midpoints of a task.
            for port in ["entry", "exit"] {
                let relative = |axis| {
                    style
                        .split_once(&format!("{port}{axis}="))
                        .unwrap()
                        .1
                        .split(';')
                        .next()
                        .unwrap()
                };
                assert!(
                    matches!(
                        (relative('X'), relative('Y')),
                        ("0.5", "0" | "1") | ("0" | "1", "0.5")
                    ),
                    "{style}"
                );
            }
            if edge.label == "승인" {
                assert!(style.contains("exitX=0.5;exitY=1;entryX=0.5;entryY=0;"));
                let len = f64::from(bounds[edge.to.as_str()].0 - bounds[edge.from.as_str()].1);
                let x = if cell.contains(r#"<mxGeometry relative="1" x=""#) {
                    attribute(cell, "x").parse().unwrap()
                } else {
                    0.
                };
                let distance = (x + 1.) * len / 2.;
                assert!((distance - 30_f64.min(len / 2.)).abs() < 0.01, "{cell}");
            }
            let turns: Vec<_> = cell
                .split("<mxPoint")
                .skip(1)
                .map(|p| {
                    let x: i32 = attribute(p, "x").parse().unwrap();
                    let y: i32 = attribute(p, "y").parse().unwrap();
                    assert!(x >= 0 && y >= 0);
                    (x, y)
                })
                .collect();
            for segment in turns.windows(2) {
                assert!(segment[0].0 == segment[1].0 || segment[0].1 == segment[1].1);
            }
            if corrections.contains(&edge.from) {
                returns += 1;
                assert!(
                    turns.len() >= 2,
                    "missing return waypoints on {}",
                    edge.from
                );
                let entry = style.split_once("entryX=").unwrap().1;
                arrivals.insert((&edge.to, entry, *turns.last().unwrap()));
            }
        }
        assert_eq!(returns, count);
        if source == SETTLEMENT {
            // Joined routes still have their own complete path to the real task.
            assert!(arrivals.len() < returns);
            assert!(arrivals.iter().all(|(to, _, _)| to.as_str() == "기안"));
        }
        let imported = parse(&import(&xml).unwrap()[0].flow).unwrap();
        assert_eq!(imported.nodes.len(), d.nodes.len());
        assert_eq!(imported.edges.len(), d.edges.len());
        for (a, b) in imported.edges.iter().zip(&d.edges) {
            assert_eq!((&a.from, &a.to), (&b.from, &b.to));
        }
        for file in [export(source).unwrap(), svg(source).unwrap()] {
            let pages = import(&file).unwrap();
            assert_eq!(pages[0].flow, source);
            assert!(pages[0].warnings.is_empty());
        }
    }
    let small = drawio(&parse(include_str!("../examples/purchase.flow")).unwrap());
    assert!(!small.contains("jumpStyle="));
}

#[test]
fn long_return_labels_stay_near_the_step_that_sent_them_back() {
    let mut direct = String::from("flow \"반려\" {\nstart s \"시작\"\ntask q0 \"기안\"\n");
    for i in 1..=8 {
        direct += &format!("decision q{i} \"{i}차 결재\"\n");
    }
    direct += "end q9 \"완료\"\ns -> q0 -> q1\n";
    for i in 1..=8 {
        direct += &format!(
            "q{i} -> q{} when \"승인\"\nq{i} -> q0 when \"반려\"\n",
            i + 1
        );
    }
    direct.push('}');
    let resubmit = SETTLEMENT.replace("대표보완 -> 기안", "대표보완 -> 기안 when \"재상신\"");
    for (source, from) in [(direct, "q8"), (resubmit, "대표보완")] {
        let xml = drawio(&parse(&source).unwrap());
        let cell = xml
            .split("</mxCell>")
            .find(|c| {
                c.contains(&format!("source=\"{from}\""))
                    && c.contains("jumpStyle=arc;")
                    && !c.contains("[승인]")
            })
            .unwrap();
        let x: f64 = attribute(cell, "x").parse().unwrap();
        assert!((-1.0..-0.6).contains(&x), "{cell}");
    }
}

// Legacy d4da4be files stored a numbered destination and a separate return shape.
const LEGACY: &str = r#"<mxfile><diagram name="결재"><mxGraphModel><root>
<mxCell id="0"/><mxCell id="1" parent="0"/>
<mxCell id="a" vertex="1" parent="1" value="기안"/>
<mxCell id="b" vertex="1" parent="1" value="수정"/>
<mxCell id="mumu:destination:a" data-kind="mumu-destination" vertex="1" parent="a" value="01"/>
<mxCell id="mumu:return:edge:b:a:1" data-kind="mumu-return" data-return-name="기안" vertex="1" parent="1" value="↩ 01  기안"/>
<mxCell id="edge:b:a:1" edge="1" source="b" target="mumu:return:edge:b:a:1" parent="1"/>
</root></mxGraphModel></diagram></mxfile>"#;

#[test]
fn legacy_returns_recover_the_original_target_and_preserve_user_edits() {
    let xml = LEGACY.replace(r#"value="기안""#, r#"value="기안 수정""#);
    let d = parse(&import(&xml).unwrap()[0].flow).unwrap();
    assert_eq!(d.nodes.len(), 2);
    assert_eq!(d.nodes[0].label, "기안 수정");
    assert_eq!(d.edges.len(), 1);
    assert_eq!(d.edges[0].to, "a");
    let changed = LEGACY.replace("↩ 01  기안", "추가 확인");
    let page = &import(&changed).unwrap()[0];
    let d = parse(&page.flow).unwrap();
    let task = d.nodes.iter().find(|n| n.label == "추가 확인").unwrap();
    assert_eq!(d.edges[0].to, task.id);
    assert!(page.warnings.iter().any(|s| s.contains("복귀")));
}
