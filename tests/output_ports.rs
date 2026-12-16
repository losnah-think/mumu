use flow_intelligence::{check, parse, quality::audit, render};
use serde_json::json;

fn flow(kind: &str, paths: &str) -> String {
    format!(
        r#"flow "Order dispatch" {{
    start request "Receive"
    decision route "{kind}"
    task a "Place"
    task b "Notify"
    end finish "Close"
    request -> route
    {paths}
    a -> finish
    b -> finish
}}"#
    )
}

#[test]
fn disconnected_and_shared_outputs_preserve_real_edges_and_are_recomputed() {
    let src = flow("IF", "route -> a when \"true\"\n route -> b when \"true\"");
    let d = parse(&src).unwrap();
    let before = serde_json::to_value(&d).unwrap();
    let report = audit(&d, "showcase").unwrap();
    assert_eq!(report["passed"], true, "{report}");
    let outputs = &report["outputPorts"][0];
    assert_eq!(outputs["node"], "route");
    assert_eq!(outputs["line"], 3);
    assert_eq!(
        outputs["ports"],
        json!([
            {"name":"true","targets":["a","b"]}, {"name":"false","targets":[]}
        ])
    );
    let svg = render(&d);
    assert!(svg.contains("data-flow-output=\"T ×2 · F ×0\""));
    assert_eq!(
        svg.split('<')
            .filter(|tag| tag.starts_with("path ") && tag.contains("marker-end="))
            .count(),
        d.edges.len()
    );
    assert_eq!(svg.matches("data-flow-label=\"true\"").count(), 2);
    assert_eq!(serde_json::to_value(&d).unwrap(), before);
    let edited = parse(&src.replace("b when \"true\"", "b when \"false\"")).unwrap();
    assert!(!render(&edited).contains("data-flow-output="));
    assert!(
        audit(&edited, "showcase")
            .unwrap()
            .get("outputPorts")
            .is_none()
    );
}

#[test]
fn typed_ports_preserve_indices_and_do_not_guess_a_destination() {
    for (kind, paths, summary) in [
        ("if", "route -> a when \"false\"\n a -> b", "true 미연결"),
        ("12 if", "route -> b when \"true\"\n b -> a", "false 미연결"),
        ("switch", "route -> a\n a -> b", "연결 출력 1개"),
        (
            "Compare",
            "route -> a when \"out 1\"\n route -> b when \"out 1\"\n route -> finish when \"out 3\"",
            "out 1 ×2",
        ),
    ] {
        let d = parse(&flow(kind, paths)).unwrap();
        let report = audit(&d, "showcase").unwrap();
        assert_eq!(report["outputPorts"][0]["summary"], summary, "{report}");
        assert!(!check(&d).iter().any(|w| w.code == "branch"));
        assert!(render(&d).contains(&format!("data-flow-output=\"{summary}\"")));
        if kind == "Compare" {
            assert_eq!(
                report["outputPorts"][0]["ports"][1],
                json!({"name":"out 3","targets":["finish"]})
            );
        }
    }
}

#[test]
fn missing_business_guards_and_duplicate_wires_still_fail_review() {
    for (kind, paths) in [
        ("승인 여부", "route -> a when \"true\"\n a -> b"),
        ("What if", "route -> a when \"false\"\n a -> b"),
        (
            "결재",
            "route -> a when \"승인\"\n route -> b when \"승인\"",
        ),
        ("switch", "route -> a\n route -> b"),
        (
            "if",
            "route -> a when \"true\"\n route -> a when \"true\"\n a -> b",
        ),
        ("if", "route -> a when \"maybe\"\n a -> b"),
    ] {
        let d = parse(&flow(kind, paths)).unwrap();
        assert!(check(&d).iter().any(|w| w.code == "branch"), "{kind}");
        assert_eq!(audit(&d, "showcase").unwrap()["passed"], false);
        assert!(!render(&d).contains("data-flow-output="));
    }
}
