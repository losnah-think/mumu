use flow_intelligence::standalone::render;
#[test]
fn custom_and_builtin_sprites_are_drawn_inline() {
    let src = "@startuml\nsprite $foo {\nF80\nFFF\n}\nA -> B : 문구 <$foo> <$foo{scale=3}> <$foo,scale=3.4,color=orange> <$oi-person>\n@enduml";
    let out = render("plantuml", src).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    assert_eq!(out.svg.matches("data-sprite=\"foo\"").count(), 3);
    for token in [
        "scale(3)",
        "scale(3.4)",
        "fill=\"orange\"",
        "fill-opacity=\"0.5333\"",
        "data-sprite=\"oi-person\"",
        "2014 Waybury",
        "문구",
    ] {
        assert!(out.svg.contains(token), "{token}");
    }
}
#[test]
fn registered_sprites_are_document_local() {
    for command in ["listsprite", "listsprites"] {
        let src = format!("@startuml\nsprite $foo {{\nFA\n}}\n{command}\n@enduml");
        let out = render("plantuml", &src).unwrap();
        assert_eq!(out.svg.matches("data-sprite=").count(), 224);
        assert!(out.svg.contains("$foo") && out.svg.contains("$oi-person"));
    }
    let missing = render("plantuml", "@startuml\nA -> B : <$foo>\n@enduml").unwrap();
    assert!(!missing.unsupported.is_empty() && !missing.svg.contains("data-sprite="));
}
#[test]
fn invalid_shapes_and_injected_values_are_never_markup() {
    for rows in ["zzz", "FA\nF", ""] {
        let src = format!("@startuml\nsprite $foo {{\n{rows}\n}}\nlistsprite\n@enduml");
        assert!(render("plantuml", &src).is_err());
    }
    let out = render(
        "plantuml",
        "@startuml\nA -> B : <$oi-person,color=url(bad)> <$oi-key,scale=NaN>\n@enduml",
    )
    .unwrap();
    assert!(!out.unsupported.is_empty());
    assert!(!out.svg.contains("data-sprite=") && !out.svg.contains("fill=\"url(bad)"));
}

#[test]
fn structural_sprite_stereotypes_keep_the_graph_renderer() {
    let archimate = r#"@startuml
sprite $bProcess jar:archimate/business-process
rectangle "Handle claim" as HC <<$bProcess>><<behavior>> #Business
rectangle "Capture Information" as CI <<$bProcess>><<behavior>> #Business
HC -right->> CI
@enduml"#;
    let component = r#"@startuml
sprite $businessProcess [2x2/16] {
FF
F0
}
rectangle "End to End" <<$businessProcess>> {
 rectangle "inner process 1" <<$businessProcess>> as src
 rectangle "inner process 2" <<$businessProcess>> as tgt
 src -> tgt
}
@enduml"#;
    for (src, a, b) in [
        (archimate, "Handle claim", "Capture Information"),
        (component, "inner process 1", "inner process 2"),
    ] {
        let out = render("plantuml", src).unwrap();
        assert!(!out.svg.contains("class=\"lifeline\""));
        assert!(out.svg.contains(a) && out.svg.contains(b), "{}", out.svg);
    }
}
