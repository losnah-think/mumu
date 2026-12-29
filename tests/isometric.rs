use flow_intelligence::{compare, drawio, drawio_import, exchange, icons, ir, parse, render};

const SAMPLES: &[&str] = &[
    include_str!("../examples/advanced/review.flow"),
    include_str!("../examples/advanced/procurement.flow"),
    include_str!("../examples/presets/architecture.flow"),
    include_str!("../examples/presets/bpmn.flow"),
    include_str!("../examples/presets/class.flow"),
    include_str!("../examples/presets/erd.flow"),
    include_str!("../examples/presets/network.flow"),
    include_str!("../examples/presets/swimlane.flow"),
    include_str!("../examples/easy/delivery.flow"),
    include_str!("../examples/easy/messages.flow"),
    include_str!("../examples/easy/topics.flow"),
];

fn tilted(flow: &str) -> String {
    let flow = flow.trim_end();
    match flow.strip_suffix('}') {
        Some(body) => format!("{body}    dimension 2.5d\n}}\n"),
        None => format!("{flow}\n    dimension 2.5d\n"),
    }
}

/// Every positioned node with the geometry that dragging and routing rely on.
fn placed(svg: &str) -> Vec<&str> {
    let mut nodes: Vec<_> = svg
        .split("<g data-flow-box=\"")
        .skip(1)
        .map(|s| s.split_once(" transform=").map_or("", |(attrs, _)| attrs))
        .filter(|s| s.contains(" data-id="))
        .collect();
    nodes.sort_unstable();
    nodes
}

fn well_formed(svg: &str) {
    let mut reader = quick_xml::Reader::from_str(svg);
    loop {
        match reader.read_event().unwrap() {
            quick_xml::events::Event::Eof => break,
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                assert!(e.attributes().all(|a| a.is_ok()));
            }
            _ => (),
        }
    }
}

#[test]
fn both_views_share_positions_routes_and_quality_results() {
    for flow in SAMPLES {
        let flat = parse(&flow.replace("    dimension 2.5d\n", "")).unwrap();
        let tilt = parse(&tilted(flow)).unwrap();
        assert!(!flat.isometric && tilt.isometric);
        let (a, b) = (render(&flat), render(&tilt));
        assert!(!a.contains("data-flow-plane") && b.contains("data-flow-plane"));
        assert_eq!(placed(&a), placed(&b), "{}", flat.title);
        for part in [" data-flow-route=", " marker-end=", "data-flow-label="] {
            assert_eq!(a.matches(part).count(), b.matches(part).count(), "{part}");
        }
        assert_eq!(b.matches("class=\"face\"").count(), placed(&b).len());
        assert!(!b.contains("NaN") && !b.contains("inf"));
        well_formed(&b);
        let audit =
            |f: &str| exchange("showcase", &serde_json::json!([f, []]).to_string()).unwrap();
        let (mut x, mut y) = (
            audit(&flow.replace("    dimension 2.5d\n", "")),
            audit(&tilted(flow)),
        );
        for value in [&mut x, &mut y] {
            value.as_object_mut().unwrap().remove("sourceSha256");
        }
        assert_eq!(x["diagnostics"], y["diagnostics"]);
        assert_eq!(x["passed"], y["passed"]);
    }
}

#[test]
fn every_illustration_draws_once_and_is_shared_by_reference() {
    let listed = exchange("icons", "").unwrap();
    let count = |set: usize| listed[set]["icons"].as_array().unwrap().len();
    assert_eq!(
        [count(0), count(1)],
        [icons::ICONS.len(), icons::LOGOS.len()]
    );
    let names: std::collections::BTreeSet<_> = icons::all().map(|i| i.name).collect();
    assert_eq!(names.len(), icons::all().count());
    for icon in icons::all() {
        well_formed(&icon.svg());
        let name = icon.name;
        let flow = format!(
            "flow 확인:\n    a = 첫 단계\n    b = 다음 단계\n    icon a \"{name}\"\n    icon b \"{name}\"\n"
        );
        for flow in [flow.clone(), tilted(&flow)] {
            let svg = render(&parse(&flow).unwrap());
            well_formed(&svg);
            assert_eq!(
                svg.matches(&format!("<g id=\"flow-icon-{name}\">")).count(),
                1
            );
            assert_eq!(
                svg.matches(&format!("href=\"#flow-icon-{name}\"")).count(),
                2
            );
        }
    }
}

#[test]
fn unsupported_icons_and_views_are_rejected_on_their_line() {
    for (flow, line, message) in [
        (
            "flow 확인:\n    a = 단계\n    icon a \"<svg>\"\n",
            3,
            "아이콘 이름",
        ),
        (
            "flow 확인:\n    a = 단계\n    icon b \"server\"\n",
            3,
            "먼저 선언",
        ),
        (
            "flow 확인:\n    a = 단계\n    icon a \"server\"\n    icon a \"cloud\"\n",
            4,
            "한 번만",
        ),
        (
            "flow \"확인\" {\n decision a \"승인\"\n icon a \"stamp\"\n}",
            3,
            "조건",
        ),
        (
            "bpmn \"확인\" {\n start a \"신청\"\n icon a \"person\"\n}",
            3,
            "조건과 이벤트",
        ),
        (
            "timeline 확인:\n    dimension 2.5d\n    2026-01-01 시작\n",
            2,
            "시간 도표",
        ),
    ] {
        let error = parse(flow).unwrap_err();
        assert_eq!(error.line, line, "{flow}");
        assert!(error.error.contains(message), "{}", error.error);
    }
}

#[test]
fn steps_that_start_with_the_new_words_stay_steps() {
    let d =
        parse("flow 화면 개편:\n    dimension 검토\n    icon 등록 요청\n    end 완료\n").unwrap();
    assert_eq!(d.nodes.len(), 3);
    assert_eq!(d.nodes[1].label, "icon 등록 요청");
    assert!(!d.isometric);
}

#[test]
fn comparison_and_exports_keep_the_icon() {
    let flow = include_str!("../examples/easy/delivery.flow");
    let d = parse(flow).unwrap();
    let plain = parse(
        &flow
            .replace("    dimension 2.5d\n", "")
            .replace("    icon 배송 \"truck\"\n", ""),
    )
    .unwrap();
    assert_eq!(
        compare(&plain, &d),
        ["보기 변경 · 2D → 2.5D", "아이콘 변경 · 배송"]
    );

    let model: serde_json::Value = serde_json::from_str(&ir(&d)).unwrap();
    assert_eq!(model["metadata"]["dimension"], "2.5d");
    assert_eq!(model["nodes"][0]["properties"]["flow.icon"], "person");

    let xml = drawio(&d);
    assert_eq!(
        xml.matches("image=data:image/svg+xml,").count(),
        d.nodes.len()
    );
    let pages = drawio_import::import(&drawio_import::export(flow).unwrap()).unwrap();
    assert_eq!(pages[0].flow, flow);
}
