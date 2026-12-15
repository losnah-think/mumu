use flow_intelligence::standalone::render;
fn full(lang: &str, text: &str) -> String {
    let result = render(lang, text).unwrap();
    assert!(result.unsupported.is_empty(), "{:?}", result.unsupported);
    result.svg
}
#[test]
fn git_history_tracks_parent_links_tags_and_orientation() {
    let text = "gitGraph LR:\ncommit id: \"root\"\nbranch develop\ncommit id: \"feature\" type: REVERSE\ncheckout main\nmerge develop id: \"done\" tag: \"v2\"";
    let svg = full("mermaid", text);
    assert_eq!(svg.matches("data-parent=").count(), 3);
    assert!(
        svg.contains("data-branch=\"develop\"")
            && svg.contains(">v2</text>")
            && svg.contains("M-4 -4L4 4")
    );
    assert_ne!(svg, full("mermaid", &text.replace("LR:", "BT:")));
    assert_ne!(svg, full("mermaid", &text.replace("v2", "v3")));
}
#[test]
fn ordered_json_highlights_only_specified_paths() {
    let text = "@startjson\n#highlight \"z\" / \"0\" / \"name\"\n{\"z\":[{\"name\":\"Kim\"}],\"a\":null}\n@endjson";
    let svg = full("plantuml", text);
    assert!(svg.find(">z<").unwrap() < svg.find(">a<").unwrap());
    assert!(svg.contains("#ffedb4") && svg.contains("Kim"));
    assert!(
        !full(
            "plantuml",
            &text
                .lines()
                .filter(|s| !s.starts_with('#'))
                .collect::<Vec<_>>()
                .join("\n")
        )
        .contains("#ffedb4")
    );
    assert_ne!(svg, full("plantuml", &text.replace("Kim", "Park")));
    assert!(render("plantuml", "@startjson\n{bad}\n@endjson").is_err());
}
#[test]
fn wardley_shapes_move_with_coordinates_and_unknown_options_warn() {
    let text = "wardley-beta\nanchor person [0.9,0.2]\ncomponent portal [0.5,0.4] (build)\nperson -> portal";
    let svg = full("mermaid", text);
    assert!(svg.contains("data-source-type=\"build\"") && svg.contains(">portal<"));
    assert_ne!(svg, full("mermaid", &text.replace("0.5", "0.1")));
    assert_ne!(svg, full("mermaid", &text.replace("build", "buy")));
    assert!(
        !render("mermaid", &text.replace("build", "unknown"))
            .unwrap()
            .unsupported
            .is_empty()
    );
}
#[test]
fn venn_distinguishes_region_fill_from_unsupported_area_scaling() {
    let text = "venn-beta\nset A\nset B\nunion A,B[Both]\nstyle A fill:#82050a";
    let svg = full("mermaid", text);
    assert!(svg.contains("#82050a") && svg.contains("Both"));
    assert_ne!(svg, full("mermaid", &text.replace("Both", "Shared")));
    assert!(
        !render("mermaid", &text.replace("set A", "set A:8"))
            .unwrap()
            .unsupported
            .is_empty()
    );
}
#[test]
fn salt_draws_checkbox_state_and_options() {
    let text = "@startsalt\n{+\n[X] Check | (X) Radio\n^Menu^^ Open^^ Close^\n}\n@endsalt";
    let svg = full("plantuml", text);
    assert!(svg.contains("data-control=\"checkbox\"") && svg.contains("data-control=\"radio\""));
    assert_eq!(svg.matches("data-checked=\"true\"").count(), 2);
    assert!(svg.contains(">Open<") && svg.contains(">Close<"));
    assert_ne!(svg, full("plantuml", &text.replace("[X]", "[]")));
    assert_ne!(svg, full("plantuml", &text.replace("Check", "Save")));
}
#[test]
#[ignore = "requires downloaded examples"]
fn specialty_corpus() {
    let examples: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(".tools/corpus/examples.json").unwrap()).unwrap();
    let mut counts = std::collections::BTreeMap::new();
    let mut errors = Vec::new();
    for e in &examples {
        let page = e["page"].as_str().unwrap();
        let text = e["source"].as_str().unwrap();
        if !text.trim_start().starts_with("@startsalt")
            && !matches!(
                page,
                "gitgraph"
                    | "c4"
                    | "requirementDiagram"
                    | "architecture"
                    | "treeView"
                    | "files-diagram"
                    | "json"
                    | "yaml"
                    | "salt"
                    | "kanban"
                    | "wardley"
                    | "venn"
                    | "cynefin"
                    | "eventmodeling"
                    | "ishikawa"
            )
        {
            continue;
        }
        if text.trim_start().starts_with("@startuml") {
            continue;
        }
        let lang = e["format"].as_str().unwrap();
        let stat = counts.entry(page).or_insert([0; 3]);
        stat[0] += 1;
        match render(lang, text) {
            Ok(out) => {
                stat[1] += usize::from(out.unsupported.is_empty());
                let edits = flow_intelligence::foreign::inspect(lang, text).unwrap();
                if let Some(id) = edits["edits"][0]["id"].as_str() {
                    let next =
                        flow_intelligence::foreign::edit(lang, text, id, "FlowReview").unwrap();
                    match render(lang, &next) {
                        Ok(new) if new.svg != out.svg => stat[2] += 1,
                        _ => errors.push(format!("unchanged/failed {} {}", page, e["number"])),
                    }
                }
            }
            Err(msg) => errors.push(format!("{} {} {msg}", page, e["number"])),
        }
    }
    eprintln!("{counts:?}");
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn event_cards_follow_declaration_and_explicit_parents() {
    let text = "eventmodeling\nrf 03 evt Added\nrf 09 evt Removed\ntf 01 rmo Cart [[details]] ->> 03 ->> 09\ndata details {\ncount: number\n}";
    let svg = full("mermaid", text);
    assert!(svg.find(">Added<").unwrap() < svg.find(">Cart<").unwrap());
    assert!(svg.contains(">count: number<"));
    assert_ne!(svg, full("mermaid", &text.replace(" ->> 09", "")));
    assert_ne!(svg, full("mermaid", &text.replace("number", "string")));
    assert!(render("mermaid", &text.replace("->> 09", "->> 99")).is_err());
}
#[test]
fn kanban_keeps_indentation_metadata_and_confusion_is_a_separate_region() {
    let text =
        "kanban\n  todo[To do]\n    task[Review]@{ticket: EX-31, assigned: 'Kim'}\n  done[Done]";
    let svg = full("mermaid", text);
    assert!(svg.contains(">Review  #EX-31  @Kim<") && svg.contains(">Done<"));
    assert_ne!(svg, full("mermaid", &text.replace("Kim", "Lee")));
    let text = "cynefin-beta\n complex\n   \"Research\"\n complicated\n confusion\n   \"Unsorted\"\n complex --> complicated : \"Evidence\"";
    let svg = full("mermaid", text);
    assert!(svg.contains(">Unsorted<") && svg.contains("Evidence") && svg.contains("<path"));
}
#[test]
fn two_measured_sets_have_scaled_circles_and_styled_region_text() {
    let text = "venn-beta\nset A:20\nset B:12\nunion A,B[Both]:3\nstyle A,B color:#333";
    let svg = full("mermaid", text);
    assert!(svg.contains("r=\"152\"") && svg.contains("fill=\"#333\">Both<"));
    assert_ne!(svg, full("mermaid", &text.replace("12", "15")));
}
#[test]
fn creole_attributes_safe_formula_layout_and_salt_scale() {
    let text =
        "@startcreole\n<color:red>Alert</color>\n<back:#fff>Here</back>\n~~Wave~~\n@endcreole";
    let svg = full("plantuml", text);
    assert!(svg.contains("fill=\"red\">Alert<") && svg.contains("q2 -3"));
    let text = "@startlatex\n\\frac{\\sqrt{a}}{b^2}\n@endlatex";
    let svg = full("plantuml", text);
    assert!(svg.contains(">√<") && svg.matches("<path").count() >= 2);
    let text = "@startsalt\nscale 2\ntitle Example\n{+\n[Save]\n}\n@endsalt";
    let svg = full("plantuml", text);
    assert!(svg.contains("scale(2)") && svg.contains(">Example<"));
    assert_ne!(svg, full("plantuml", &text.replace("scale 2", "scale 1")));
}
#[test]
fn salt_preserves_password_literals_and_isolates_non_form_styles() {
    let text = "@startsalt\n{+\n<b>Sign in\nPassword | \"****    \"\n[OK]}\n@endsalt";
    let svg = full("plantuml", text);
    assert!(svg.contains(">****<") && svg.contains(">Sign in<") && svg.contains(">OK<"));
    let text = text.replace(
        "{+",
        "<style>\ntitle {\n FontSize 32\n}\n</style>\n@startsalt\ntitle Login\n{+",
    );
    let out = render("plantuml", &text).unwrap();
    assert!(
        out.svg.contains(">Login<") && out.svg.contains(">****<") && !out.unsupported.is_empty()
    );
}

fn service_position(svg: &str, name: &str) -> (i32, i32) {
    let (_, s) = svg
        .split_once(&format!("data-service=\"{name}\" data-x=\""))
        .unwrap();
    let (x, s) = s.split_once("\" data-y=\"").unwrap();
    (
        x.parse().unwrap(),
        s.split_once('"').unwrap().0.parse().unwrap(),
    )
}
#[test]
fn architecture_ports_align_and_arrowheads_follow_port_sides() {
    let src = "architecture-beta\nservice a(database)[A]\nservice b(database)[B]\nservice server(server)[Target]\na:R --> L:server\nb:R --> L:server\nalign column a b";
    let svg = full("mermaid", src);
    let (x, y) = service_position(&svg, "a");
    let (u, v) = service_position(&svg, "b");
    let (cx, cy) = service_position(&svg, "server");
    assert_eq!(x, u);
    assert!(y < cy && cy < v && x < cx);
    assert!(svg.contains(&format!("M{} {y}L{} {y}", x + 71, x + 89)));
    assert_ne!(svg, full("mermaid", &src.replace("-->", "--")));
    assert_ne!(svg, full("mermaid", &src.replace("Target", "Source")));
    assert!(render("mermaid", &src.replace("b:R", "b:Z")).is_err());
    let nested = "architecture-beta\ngroup api(cloud)[Network]\nservice web(server)[Web] in api\nservice disk(disk)[Backup]\nweb{group}:B --> T:disk";
    assert_ne!(
        full("mermaid", nested),
        full("mermaid", &nested.replace("{group}", ""))
    );
}
#[test]
fn requirement_features_change_geometry_and_style() {
    let src = "requirementDiagram\ndirection LR\nfunctionalRequirement checkout:::urgent {\nid: 2\ntext: **pay** now\nrisk: high\nverifymethod: analysis\n}\nelement bank {\ntype: test suite\n}\nclassDef urgent fill:#fed,stroke-width:4px\nbank - satisfies -> checkout";
    let svg = full("mermaid", src);
    for word in [
        "functionalRequirement",
        "fill=\"#fed\"",
        "stroke-width=\"4\"",
        "font-weight=\"bold\"",
        ">satisfies<",
        "risk: high",
    ] {
        assert!(svg.contains(word), "{word}");
    }
    assert_ne!(svg, full("mermaid", &src.replace("LR", "TB")));
    assert_ne!(svg, full("mermaid", &src.replace("pay", "save")));
    assert_eq!(
        svg,
        full(
            "mermaid",
            &src.replace(
                "bank - satisfies -> checkout",
                "checkout <- satisfies - bank"
            )
        )
    );
    assert!(render("mermaid", &src.replace("risk: high", "risk: invalid")).is_err());
}
#[test]
fn c4_dynamic_styles_relations_and_boundaries() {
    let src = "C4Dynamic\nPerson(user, \"Guest\")\nSystem_Boundary(b, \"Portal\") {\nContainer(web, \"App\", \"Rust\", \"Read, write\")\n}\nRel(user,web,\"Visit\",\"HTTP\")\nUpdateRelStyle(user,web,$textColor=\"red\",$offsetX=\"15\")";
    let svg = full("mermaid", src);
    for text in [
        "Portal",
        "Read, write",
        "1. Visit · HTTP",
        "fill=\"red\"",
        "data-c4-id=\"web\"",
    ] {
        assert!(svg.contains(text), "{text}");
    }
    assert_ne!(svg, full("mermaid", &src.replace("15", "24")));
    assert_ne!(svg, full("mermaid", &src.replace("Visit", "Sign in")));
}
