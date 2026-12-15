use flow_intelligence::{Diagram, foreign, parse, source};

fn graph(raw: &str) -> Diagram {
    let d = parse(&foreign::to_flow(raw).unwrap().flow).unwrap();
    let view = d.view.as_ref().expect("typed view");
    assert_eq!(view.source(), raw);
    assert!(!view.partial, "{:?}", view.unresolved);
    for node in &d.nodes {
        assert!(view.records.iter().any(|r| r.line == node.line));
    }
    for edge in &d.edges {
        assert!(d.nodes.iter().any(|n| n.id == edge.from));
        assert!(d.nodes.iter().any(|n| n.id == edge.to));
    }
    d
}

#[test]
fn json_duplicate_keys_and_array_types() {
    let raw = "\u{feff}@startjson\r\n{\r\n \"x\": 1,\r\n \"x\": [true,\r\n null,\r\n \"\\\"{\\\":[]\"]\r\n}\r\n@endjson";
    let d = graph(raw);
    let view = d.view.as_ref().unwrap();
    assert_eq!(d.nodes.len(), 6);
    assert_eq!(d.edges.len(), 5);
    let names = d.nodes.iter().map(|n| n.kind.as_str()).collect::<Vec<_>>();
    assert_eq!(
        names,
        ["object", "number", "array", "boolean", "null", "string"]
    );
    assert_eq!(d.nodes[1].label, d.nodes[2].label);
    assert_ne!(d.nodes[1].id, d.nodes[2].id);
    assert_eq!(d.nodes[5].line, view.records[5].line);
    assert_eq!(d.nodes[5].properties["value"], "\"\\\"{\\\":[]\"");
}

#[test]
fn scalar_edit_preserves_yaml_ancestry() {
    let raw = "@startyaml\nusers:\n  - name: Alice\n    team: QA\n  - name: Jane\n@endyaml";
    let d = graph(raw);
    let view = d.view.as_ref().unwrap();
    let field = view.records[2]
        .fields
        .iter()
        .find(|field| field.value == "Alice")
        .unwrap();
    let result = source::edit(&foreign::to_flow(raw).unwrap().flow, &field.id, "Dana").unwrap();
    let after = parse(&result).unwrap();
    assert_eq!(after.nodes[2].properties["value"], "Dana");
    assert_eq!(after.nodes[1].kind, "object");
    assert_eq!(after.nodes[0].kind, "array");
    assert_eq!(after.edges[2].from, after.nodes[1].id);
    assert_eq!(after.edges[3].from, after.nodes[0].id);
}

#[test]
fn files_and_treeview_preserve_paths_and_notes() {
    let raw = "@startfiles\n/src/b\n/src/a\n<note>\n메모\n</note>\n@endfiles";
    let d = graph(raw);
    assert_eq!(d.nodes[0].label, "src");
    assert_eq!(d.nodes[1].label, "a");
    assert_eq!(d.nodes[1].line, d.view.as_ref().unwrap().records[2].line);
    assert_eq!(d.nodes[2].kind, "note");
    assert_eq!(d.edges[1].kind, "annotation");
    assert_eq!(d.edges[1].from, d.nodes[1].id);
    let d = graph("treeView-beta\n├── src/\n│   ├── main.rs ## entry point\n└── README.md");
    assert_eq!(d.nodes[1].details, ["entry point"]);
    assert_eq!(d.nodes[0].kind, "folder");
    assert_eq!(d.edges.len(), 1);
}

#[test]
fn grammar_links_alternatives_references_and_multiline_operands() {
    let d = graph("@startebnf\nS = A |\n  \"A\";\nA = { S };\n@endebnf");
    assert_eq!(d.edges.iter().filter(|e| e.kind == "references").count(), 2);
    assert!(d.nodes.iter().any(|n| n.kind == "repeat"));
    let literal = d
        .nodes
        .iter()
        .find(|n| n.kind == "literal" && n.label == "A")
        .unwrap();
    assert_eq!(literal.line, d.view.as_ref().unwrap().records[2].line);
    let d = graph("railroad-ebnf-beta\nword = letter+ ;\nletter = \"a\" | \"b\" ;");
    assert_eq!(d.edges.iter().filter(|e| e.kind == "references").count(), 1);
    let d = graph("@startregex\n(a|b)+[0-9]\n@endregex");
    assert!(
        d.nodes
            .iter()
            .any(|n| n.kind == "pattern" && n.label == "[0-9]")
    );
    assert_eq!(
        d.edges.iter().filter(|e| e.kind == "alternative").count(),
        2
    );
}
