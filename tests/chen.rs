use flow_intelligence::{foreign, standalone::render};

fn svg(text: &str) -> String {
    let out = render("plantuml", &format!("@startchen\n{text}\n@endchen")).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    out.svg
}
#[test]
fn chen_attributes_and_weak_participation() {
    let text = "entity \"Customer\" as A <<weak>> {\n Number : INTEGER <<key>>\n Name {\n First\n Last\n }\n Age <<derived>>\n Phone <<multi>>\n}\nrelationship Owns <<identifying>> {\n From : DATE\n}\nOwns =(1,N)= A";
    let out = svg(text);
    for marker in [
        ">Customer<",
        ">INTEGER<",
        ">First<",
        ">DATE<",
        "data-key=\"true\"",
        "stroke-dasharray=\"3 3\"",
        "stroke-dasharray=\"6 5\"",
        "stroke-width=\"6\"",
        ">(1,N)<",
        "data-chen=\"relationship\"",
    ] {
        assert!(out.contains(marker), "{marker}");
    }
    assert_eq!(out.matches("<ellipse ").count(), 8);
    assert_ne!(out, svg(&text.replace("Phone", "Mobile")));
    assert_ne!(out, svg(&format!("left to right direction\n{text}")));
}
#[test]
fn chen_subclasses_categories_and_duplicate_relations() {
    let base = "entity A {}\nentity B {}\nentity C {}";
    for tag in ["d", "o", "U"] {
        let out = svg(&format!("{base}\nA =>= {tag} {{ B, C }}"));
        assert_eq!(out.matches("data-subset=").count(), 2);
        assert!(out.contains(&format!(">{tag}<")));
    }
    assert_eq!(
        svg(&format!("{base}\nA ->- B")),
        svg(&format!("{base}\nB -<- A"))
    );
    let out = svg("entity A {}\nrelationship R {}\nR -1- A\nR -1- A");
    assert_eq!(out.matches(">1<").count(), 2);
}
#[test]
fn chen_style_and_invalid_inputs() {
    let out = svg(
        "<style>\n.alert {\nBackgroundColor red\nFontColor white\n}\n</style>\nentity A {\n Age<<alert>>\n}",
    );
    assert!(out.contains("fill=\"red\"") && out.contains("fill=\"white\">Age<"));
    for text in [
        "entity A {",
        "entity A {}\nA -N- Missing",
        "entity A {}\nentity A {}",
        "entity A {}\nrelationship R {}\nA -zero- R",
        "entity A {}\nentity B {}\nA ->- B\nB ->- A",
    ] {
        assert!(
            render("plantuml", &format!("@startchen\n{text}\n@endchen")).is_err(),
            "{text}"
        );
    }
}
#[test]
#[ignore = "requires downloaded examples"]
fn chen_official_examples() {
    let corpus: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(".tools/corpus/examples.json").unwrap()).unwrap();
    let (mut count, mut changed) = (0, 0);
    for e in corpus {
        let src = e["source"].as_str().unwrap();
        if !src.starts_with("@startchen") {
            continue;
        }
        let out = render("plantuml", src).unwrap_or_else(|error| panic!("{} {error}", e["number"]));
        assert!(
            out.unsupported.is_empty(),
            "{} {:?}",
            e["number"],
            out.unsupported
        );
        assert!(out.svg.contains("data-chen=\"entity\""));
        let info = foreign::inspect("plantuml", src).unwrap();
        if let Some(id) = info["edits"][0]["id"].as_str() {
            let new = foreign::edit("plantuml", src, id, "Changed").unwrap();
            let after = render("plantuml", &new).unwrap();
            assert_ne!(out.svg, after.svg, "{}", e["number"]);
            assert!(after.svg.contains("Changed"));
            changed += 1;
        }
        count += 1;
    }
    eprintln!("chen: {count} rendered, {changed} edits");
    assert!(count > 0);
}
