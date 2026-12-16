use flow_intelligence::{parse, quality::audit, render};
use std::collections::{HashMap, HashSet};

fn attr<'a>(tag: &'a str, name: &str) -> &'a str {
    tag.split_once(&format!(" {name}=\""))
        .map_or("", |(_, s)| s.split('"').next().unwrap())
}

fn rect(s: &str) -> [i32; 4] {
    let mut values = s.split_whitespace();
    std::array::from_fn(|_| values.next().unwrap().parse().unwrap())
}

fn check(source: &str, count: usize) {
    let d = parse(source).unwrap();
    let audit = audit(&d, "showcase").unwrap();
    assert_eq!(audit["passed"], true, "{} {audit}", d.title);
    let svg = render(&d);
    let [l, t, width, height] = rect(attr(&svg, "viewBox"));
    assert!(width < 1600, "{} {width}px", d.title);
    let mut nodes = HashMap::new();
    let mut pills = HashMap::new();
    let mut targets = HashMap::new();
    let mut numbers = HashSet::new();
    let mut paths = Vec::new();
    for tag in svg.split(['<', '>']) {
        if tag.starts_with("path ") && tag.contains("marker-end=") {
            paths.push(attr(tag, "d"));
        } else if !attr(tag, "data-id").is_empty() {
            nodes.insert(attr(tag, "data-id"), rect(attr(tag, "data-flow-box")));
        } else if !attr(tag, "data-return-box").is_empty() {
            let area @ [x, y, w, h] = rect(attr(tag, "data-return-box"));
            assert!(
                w > 0 && h > 0 && x >= l && y >= t && x + w <= l + width && y + h <= t + height
            );
            let number = attr(tag, "data-return-number");
            assert!(!number.is_empty());
            if let Ok(i) = attr(tag, "data-return-edge").parse::<usize>() {
                let dest = attr(tag, "data-flow-return");
                assert_eq!(dest, d.edges[i].to);
                assert!(pills.insert(i, (dest, number, area)).is_none());
            } else {
                let dest = attr(tag, "data-return-target");
                assert!(numbers.insert(number) && targets.insert(dest, number).is_none());
            }
        }
    }
    assert!(pills.len() >= count, "{}", d.title);
    assert_eq!(nodes.len(), d.nodes.len());
    assert_eq!(paths.len(), d.edges.len());
    let mapped: HashMap<_, _> = pills.values().map(|&(dest, n, _)| (dest, n)).collect();
    assert_eq!(mapped, targets);
    let mut ports = Vec::<(i32, i32)>::new();
    let mut approvals = 0;
    for (i, (path, e)) in paths.iter().zip(&d.edges).enumerate() {
        let coords: Vec<i32> = path
            .split_whitespace()
            .map(|s| s.trim_start_matches(['M', 'L', 'Q']).parse().unwrap())
            .collect();
        let &[x, y] = coords.last_chunk().unwrap();
        let id = format!("{} edge {i}", d.title);
        for &(a, b) in &ports {
            assert!((x - a).pow(2) + (y - b).pow(2) > 64, "{id}");
        }
        ports.push((x, y));
        let [u, v, w, h] = if let Some(&(dest, n, area)) = pills.get(&i) {
            assert_eq!(targets[dest], n);
            area
        } else {
            nodes[e.to.as_str()]
        };
        assert!((u..=u + w).contains(&x) && (v..=v + h).contains(&y), "{id}");
        if e.label == "승인" {
            let [a, b, c, _] = nodes[e.from.as_str()];
            assert_eq!(x, a + c / 2);
            assert!(y > b && coords.iter().step_by(2).all(|&p| p == x));
            assert!(!pills.contains_key(&i));
            approvals += 1;
        }
    }
    assert_eq!(approvals, count);
}

#[test]
fn capital_review_keeps_its_fourteen_approvals_and_return_destinations() {
    check(include_str!("../examples/advanced/capital.flow"), 14);
}

#[test]
fn settlement_returns_to_a_single_author_from_all_sixteen_corrections() {
    let flow = include_str!("../examples/advanced/settlement.flow");
    check(flow, 16);
    let svg = render(&parse(flow).unwrap());
    assert_eq!(svg.matches("data-flow-return=\"기안\"").count(), 16);
    assert_eq!(svg.matches("data-return-target=").count(), 1);
}

#[test]
fn a_hold_branch_and_nested_review_have_their_own_exits() {
    let source = include_str!("../examples/advanced/capital.flow")
        .replace("    조사 -> 기안", "    task 대기 \"사업 일정 재확인\"\n    decision 재심 \"보완 검토\"\n    조사 -> 기안")
        .replace("    설계 -> 전력", "    설계 -> 대기 when \"보류\"\n    대기 -> 기안\n    설계 -> 전력")
        .replace("    범위변경 -> 기안", "    범위변경 -> 재심\n    재심 -> 범위변경 when \"반려\"\n    재심 -> 사업 when \"통과\"");
    check(&source, 14);
    let d = parse(&source).unwrap();
    let svg = render(&d);
    for (from, label, side) in [
        ("설계", "보류", -1),
        ("재심", "통과", 0),
        ("재심", "반려", 1),
    ] {
        let i = d
            .edges
            .iter()
            .position(|e| e.from == from && e.label == label)
            .unwrap();
        let tag = svg
            .split('<')
            .find(|s| attr(s, "data-return-edge") == i.to_string())
            .unwrap();
        let [x, _, w, _] = rect(attr(tag, "data-return-box"));
        assert_eq!((x + w / 2).signum(), side);
    }
}

#[test]
fn moving_a_task_onto_a_return_reference_is_reported() {
    let source = include_str!("../examples/advanced/capital.flow");
    let svg = render(&parse(source).unwrap());
    let tag = svg
        .split('<')
        .find(|t| t.contains("data-flow-return="))
        .unwrap();
    let [x, y, w, h] = rect(attr(tag, "data-return-box"));
    let moved = source.replace(
        '}',
        &format!("position 발주 {} {}\n}}", x + w / 2, y + h / 2),
    );
    let report = audit(&parse(&moved).unwrap(), "showcase").unwrap();
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["code"] == "return_overlap" && v["node"] == "기안"),
        "{report}"
    );
}

#[test]
fn long_approval_chains_fit_without_crossings_or_crowded_ports() {
    // Each number selects a prior reviewer or the original author (0).
    let mixed = [
        [
            0, 1, 1, 0, 2, 3, 1, 0, 5, 0, 1, 5, 7, 6, 8, 8, 16, 7, 3, 12, 14, 0, 8, 7,
        ],
        [
            0, 0, 2, 2, 2, 0, 6, 4, 7, 7, 2, 4, 6, 7, 14, 13, 6, 17, 0, 4, 9, 9, 5, 9,
        ],
        [
            0, 1, 2, 1, 4, 1, 1, 5, 7, 2, 7, 7, 8, 9, 1, 10, 16, 5, 12, 8, 7, 14, 9, 11,
        ],
    ];
    for n in [12usize, 16, 24, 100] {
        let cases = ["A", "B", "C", "author", "direct", "shared", "prev", "cross"];
        for (case, mode) in cases.into_iter().enumerate() {
            if n > mixed[0].len() && case < mixed.len() {
                continue;
            }
            let mut source =
                format!("flow \"{n} {mode}\" {{\nstart s \"구매 요청\"\ntask q0 \"품의서 작성\"\n");
            let mut edges = String::from("s -> q0 -> q1\n");
            for i in 1..=n {
                source += &format!("decision q{i} \"{i}차 결재\"\n");
                edges += &format!("q{i} -> q{} when \"승인\"\n", i + 1);
                let dest = match mode {
                    "direct" => "q0".into(),
                    "shared" => "fix".into(),
                    _ => format!("r{i}"),
                };
                edges += &format!("q{i} -> {dest} when \"반려\"\n");
                if !matches!(mode, "shared" | "direct") {
                    let target = match mode {
                        "author" => 0,
                        "prev" => i - 1,
                        "cross" => i.saturating_sub(n / 2),
                        _ => mixed[case][i - 1],
                    };
                    source += &format!("task r{i} \"{i}차 보완\"\n");
                    edges += &format!("r{i} -> q{target}\n");
                }
            }
            if mode == "shared" {
                source += "task fix \"공통 보완\"\n";
                edges += "fix -> q0\n";
            }
            source += &format!("end q{} \"발주 완료\"\n{edges}}}", n + 1);
            check(&source, n);
        }
    }
}
