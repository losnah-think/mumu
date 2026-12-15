use flow_intelligence::standalone::render;
#[test]
fn one_identity_per_host_and_separate_ports() {
    let s = "@startnwdiag\nnwdiag {\ngroup app {\ncolor = \"#ccffaa\";\nbox;\n}\nnetwork A {\nbox [address=\".42\"];\n}\nnetwork B {\nbox [address=\".3\"];\ndata [shape=database];\n}\n}\n@endnwdiag";
    let out = render("plantuml", s).unwrap();
    assert!(out.unsupported.is_empty());
    assert_eq!(out.svg.matches("class=\"network-bus\"").count(), 2);
    assert_eq!(out.svg.matches(">box</text>").count(), 1);
    for token in [".42", ".3", "#ccffaa", ">data</text>", ">app</text>"] {
        assert!(out.svg.contains(token));
    }
    let bad = render(
        "plantuml",
        &s.replace("#ccffaa", "url(https://example.invalid)"),
    )
    .unwrap();
    assert!(!bad.svg.contains("url(") && !bad.unsupported.is_empty());
}
