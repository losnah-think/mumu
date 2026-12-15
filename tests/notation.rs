use flow_intelligence::standalone::render;
#[test]
fn regex_has_branches_escape_text_and_repeat_routes() {
    let out = render(
        "plantuml",
        r#"@startregex
title 검증
^(a|[0-9])+\w?$
@endregex"#,
    )
    .unwrap();
    assert!(out.svg.contains("검증") && out.svg.contains("[0-9]") && out.svg.contains(r"\w"));
    assert!(out.svg.contains("q12") && out.svg.contains("q10") && out.svg.contains("ε"));
    let out = render("plantuml", "@startregex\n<abc>\n@endregex").unwrap();
    assert!(out.svg.contains("&lt;") && !out.svg.contains("<abc>"));
}
#[test]
fn syntax_diagrams_have_rule_labels_and_typed_terms() {
    for (lang, source) in [
        (
            "plantuml",
            "@startebnf\nword = letter, {letter | digit};\n@endebnf",
        ),
        (
            "mermaid",
            "railroad-ebnf-beta\nword = letter (letter | digit)* ;",
        ),
        ("mermaid", "railroad-abnf-beta\nword = 1*(letter / digit) ;"),
        ("mermaid", "railroad-peg-beta\nword <- (letter / digit)+ ;"),
        (
            "mermaid",
            "railroad-beta\nword = oneOrMore(choice(nonterminal(\"letter\"),nonterminal(\"digit\")));",
        ),
    ] {
        let svg = render(lang, source).unwrap().svg;
        for token in [">word<", ">letter<", ">digit<", "q12", "q10"] {
            assert!(svg.contains(token), "{source}, {token}");
        }
    }
}
#[test]
fn notation_refuses_unclosed_delimiters() {
    for source in [
        "@startregex\n(a|b\n@endregex",
        "@startregex\n[abc\n@endregex",
        "@startregex\na{3,1}\n@endregex",
        "@startebnf\nword = [value);\n@endebnf",
    ] {
        assert!(render("plantuml", source).is_err(), "{source}");
    }
}
#[test]
#[ignore = "requires .tools/corpus/examples.json"]
fn official_notation_examples() {
    let corpus: Vec<serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(".tools/corpus/examples.json").unwrap())
            .unwrap();
    let (mut total, mut ok) = (0, 0);
    for example in corpus {
        if !matches!(
            example["page"].as_str(),
            Some("ebnf" | "regex" | "railroad")
        ) {
            continue;
        }
        total += 1;
        match render(
            example["format"].as_str().unwrap(),
            example["source"].as_str().unwrap(),
        ) {
            Ok(out) => {
                assert!(out.svg.contains("<path"));
                ok += 1;
            }
            Err(msg) => {
                assert_eq!(example["page"], "ebnf", "{msg}");
                assert_eq!(example["number"], 16, "{msg}");
                assert!(msg.contains("ExplicitConstructorInvocation"), "{msg}");
                eprintln!("{} {} {msg}", example["page"], example["number"]);
            }
        }
    }
    println!("{ok}/{total}");
}

#[test]
fn comment_annotations_and_descriptive_regex_options_affect_rails() {
    let text = "@startebnf\n(* start *)\nitem = value (* field *), other;\n@endebnf";
    let page = render("plantuml", text).unwrap();
    assert!(page.unsupported.is_empty());
    assert!(page.svg.contains(">start<") && page.svg.contains(">field<"));
    assert_ne!(
        page.svg,
        render("plantuml", &text.replace("field", "name"))
            .unwrap()
            .svg
    );
    let regex = "@startregex\n!option language en\n!option useDescriptiveNames true\n(?=\\d)\\w+?\n@endregex";
    let page = render("plantuml", regex).unwrap();
    assert!(page.unsupported.is_empty());
    assert!(
        page.svg.contains(">Digit<")
            && page.svg.contains("positive lookahead")
            && page.svg.contains("lazy")
    );
    let jp = render("plantuml", &regex.replace("language en", "language ja")).unwrap();
    assert!(jp.svg.contains(">数字<"));
}
