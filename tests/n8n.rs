use flow_intelligence::{exchange, n8n, parse};

const WORKFLOW: &str = r#"{
 "nodes": [
   {"name":"A","type":"n8n-nodes-base.manualTrigger"},
   {"name":"internal-note","type":"n8n-nodes-base.stickyNote"},
   {"name":"X","type":"n8n-nodes-base.if","parameters":{"expression":"private"}},
   {"name":"Y","type":"n8n-nodes-base.code","parameters":{"code":"private"}},
   {"name":"Z","type":"n8n-nodes-base.set","credentials":{"id":"private"}}
 ],
 "connections": {
   "X":{"main":[null,[{"type":"main","node":"Y","index":0},{"type":"main","node":"Z","index":0}]]},
   "A":{"main":[[{"type":"main","node":"X","index":0}]]}
 }
}"#;

#[test]
fn direct_and_wrapped_exports_project_only_ordered_control_paths() {
    let flow = n8n::import(WORKFLOW).unwrap();
    let wrapped = format!("{{\"workflow\":{WORKFLOW}}}");
    assert_eq!(exchange("n8n", &wrapped).unwrap()["content"], flow);
    assert!(!flow.contains("private"));
    assert!(!flow.contains("note"));
    let d = parse(&flow).unwrap();
    assert_eq!(d.nodes.len(), 4);
    assert_eq!(d.nodes[1].kind, "decision");
    assert_eq!(d.nodes[1].label, "02 if");
    let edges: Vec<_> = d
        .edges
        .iter()
        .map(|e| (e.from.as_str(), e.to.as_str(), e.label.as_str()))
        .collect();
    assert_eq!(
        edges,
        [
            ("n2", "n3", "false"),
            ("n2", "n4", "false"),
            ("n1", "n2", "")
        ]
    );
}

#[test]
fn malformed_or_unsupported_exports_do_not_create_partial_diagrams() {
    for invalid in [
        WORKFLOW.replace("\"name\":\"A\"", "\"name\":\"Y\""),
        WORKFLOW.replace("\"node\":\"Z\"", "\"node\":\"private\""),
        WORKFLOW.replace("\"main\":[null", "\"other\":[null"),
        WORKFLOW.replace("\"name\":\"Y\"", "\"disabled\":true,\"name\":\"Y\""),
        WORKFLOW.replace("nodes-base.if", "nodes-base.if\\nprivate"),
        WORKFLOW.replace("\"index\":0", "\"index\":-1"),
        "{}".into(),
    ] {
        let error = exchange("n8n", &invalid).unwrap_err();
        assert!(!error.contains("private"));
    }
}
