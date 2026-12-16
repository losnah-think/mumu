use flow_intelligence::{parse, quality::audit, render};
use std::collections::{HashMap, HashSet};

const CAPITAL: &str = include_str!("../examples/advanced/capital.flow");
type Point = [i32; 2];

fn attr<'a>(tag: &'a str, name: &str) -> &'a str {
    tag.split_once(&format!(" {name}=\""))
        .map_or("", |(_, s)| s.split('"').next().unwrap())
}

fn numbers<const N: usize>(s: &str) -> [i32; N] {
    let mut values = s.split_whitespace();
    let coords = std::array::from_fn(|_| values.next().unwrap().parse().unwrap());
    assert!(values.next().is_none(), "unexpected path command in {s}");
    coords
}

// Diamond vertices and action side midpoints are the same four ports.
fn at_port(tag: &str, p: Point) -> bool {
    let [l, t, w, h] = numbers(attr(tag, "data-flow-box"));
    let (cx, cy) = (l + w / 2, t + h / 2);
    [[cx, t], [l + w, cy], [cx, t + h], [l, cy]].contains(&p)
}

fn path(tag: &str) -> Vec<Point> {
    let d = attr(tag, "d").strip_prefix('M').unwrap();
    assert!(!d.contains('M'), "disconnected path {d}");
    d.split('L').map(numbers).collect()
}

fn between(a: i32, b: i32, x: i32) -> bool {
    a.min(b) < x && x < a.max(b)
}

fn check(source: &str, count: usize) -> String {
    let d = parse(source).unwrap();
    let report = audit(&d, "showcase").unwrap();
    assert_eq!(report["passed"], true, "{} {report}", d.title);
    let svg = render(&d);
    assert!(!svg.contains("data-flow-return=") && !svg.contains("data-return-box="));
    let [_, _, w, _] = numbers(attr(&svg, "viewBox"));
    assert!(
        w < if count <= 24 { 1600 } else { 3200 },
        "{} {w}px",
        d.title
    );
    let mut nodes = HashMap::new();
    let mut labels = vec![];
    let mut routes = HashMap::new();
    let mut bridges = HashSet::<Point>::new();
    let mut joins = HashSet::<Point>::new();
    for tag in svg.split(['<', '>']) {
        if tag.starts_with("path ") && tag.contains("marker-end=") {
            let i = attr(tag, "data-flow-route").parse::<usize>().unwrap();
            assert_eq!(attr(tag, "data-flow-from"), d.edges[i].from);
            assert_eq!(attr(tag, "data-flow-to"), d.edges[i].to);
            assert!(routes.insert(i, path(tag)).is_none());
        } else if tag.contains(" data-id=") {
            nodes.insert(attr(tag, "data-id"), tag);
        } else if tag.contains(" data-flow-box=") {
            labels.push(numbers::<4>(attr(tag, "data-flow-box")));
        } else if tag.contains(" data-flow-bridge=") {
            assert!(bridges.insert(numbers(attr(tag, "data-flow-bridge"))));
        } else if tag.contains(" data-flow-join=") {
            assert!(joins.insert(numbers(attr(tag, "data-flow-join"))));
        }
    }
    assert_eq!(nodes.len(), d.nodes.len());
    assert_eq!(routes.len(), d.edges.len());
    assert_eq!(report["coverage"]["bridges"], bridges.len());
    assert_eq!(report["coverage"]["junctions"], joins.len());
    let mut approvals = 0;
    for (i, e) in d.edges.iter().enumerate() {
        let p = &routes[&i];
        assert!(
            at_port(nodes[e.from.as_str()], p[0]),
            "{} source {i}",
            d.title
        );
        assert!(
            at_port(nodes[e.to.as_str()], *p.last().unwrap()),
            "{} target {i}",
            d.title
        );
        assert!(
            p.windows(2)
                .all(|s| s[0][0] == s[1][0] || s[0][1] == s[1][1])
        );
        if e.label == "승인" {
            let [l, t, w, h] = numbers(attr(nodes[e.from.as_str()], "data-flow-box"));
            assert_eq!(p[0], [l + w / 2, t + h]);
            assert!(
                p.windows(2)
                    .all(|s| s[0][0] == s[1][0] && s[0][1] < s[1][1])
            );
            approvals += 1;
        }
    }
    assert_eq!(approvals, count);
    // The audit rejects unmarked crossings and shared runs outside a common tail.
    // Also check that drawn markers exist only where wires really meet.
    assert!(bridges.is_disjoint(&joins));
    for &[x, y] in bridges.union(&joins) {
        let (r, below) = if bridges.contains(&[x, y]) {
            (10, 3)
        } else {
            (4, 4)
        };
        assert!(
            labels.iter().all(|&[l, t, w, h]| x + r <= l
                || x - r >= l + w
                || y + below <= t
                || y - r >= t + h)
        );
    }
    for &[x, y] in &bridges {
        for (a, b, u, v) in [(0, 1, x, y), (1, 0, y, x)] {
            assert!(routes.values().any(|p| {
                p.windows(2)
                    .any(|s| s[0][b] == v && s[1][b] == v && between(s[0][a], s[1][a], u))
            }));
        }
    }
    for &q in &joins {
        let mut tails = routes.iter().filter_map(|(i, p)| {
            let k = p.windows(2).position(|s| {
                s[0] == q
                    || (0..2).any(|a| {
                        let b = 1 - a;
                        s[0][b] == q[b] && s[1][b] == q[b] && between(s[0][a], s[1][a], q[a])
                    })
            })?;
            Some((&d.edges[*i].to, &p[k + 1..]))
        });
        let first = tails.next().unwrap();
        assert_eq!(tails.next(), Some(first));
        assert!(tails.all(|tail| tail == first));
    }
    svg
}

#[test]
fn capital_keeps_real_endpoints_after_reordering_and_moving_a_correction() {
    let svg = check(CAPITAL, 14);
    let node = svg
        .split('<')
        .find(|s| attr(s, "data-id") == "면적조정")
        .unwrap();
    let x = attr(node, "data-x").parse::<i32>().unwrap() + 10;
    let y = attr(node, "data-y");
    let edited = CAPITAL
        .replace(
            "설계 -> 전력 when \"승인\"\n    설계 -> 면적조정 when \"반려\"",
            "설계 -> 면적조정 when \"반려\"\n    설계 -> 전력 when \"승인\"",
        )
        .replace('}', &format!("position 면적조정 {x} {y}\n}}"));
    let moved = check(&edited, 14);
    let tag = moved
        .split('<')
        .find(|s| attr(s, "data-id") == "면적조정")
        .unwrap();
    assert_eq!(attr(tag, "data-x"), x.to_string());
}

#[test]
fn switching_direction_keeps_the_original_edges() {
    let d = parse(&CAPITAL.replace("direction down", "direction right")).unwrap();
    let svg = render(&d);
    let x = |id: &str| {
        attr(
            svg.split('<').find(|s| attr(s, "data-id") == id).unwrap(),
            "data-x",
        )
        .parse::<i32>()
        .unwrap()
    };
    assert!(x("조사") < x("기안"));
    let arrows = svg
        .split('<')
        .filter(|s| s.starts_with("path ") && s.contains("marker-end="));
    assert_eq!(arrows.count(), d.edges.len());
}

#[test]
fn settlement_returns_to_a_single_author_from_all_sixteen_corrections() {
    let svg = check(include_str!("../examples/advanced/settlement.flow"), 16);
    let returns = svg
        .split('<')
        .filter(|s| attr(s, "data-flow-to") == "기안" && !attr(s, "data-flow-chain").is_empty());
    assert_eq!(returns.count(), 16);
    assert!(svg.contains("data-flow-join="));
}

#[test]
fn a_hold_branch_and_nested_review_have_their_own_exits() {
    let source = CAPITAL
        .replace("    조사 -> 기안", "    task 대기 \"사업 일정 재확인\"\n    decision 재심 \"보완 검토\"\n    조사 -> 기안")
        .replace("    설계 -> 전력", "    설계 -> 대기 when \"보류\"\n    대기 -> 기안\n    설계 -> 전력")
        .replace("    범위변경 -> 기안", "    범위변경 -> 재심\n    재심 -> 범위변경 when \"반려\"\n    재심 -> 사업 when \"통과\"");
    let svg = check(&source, 14);
    let edge = |from, to| {
        svg.split('<')
            .find(|s| attr(s, "data-flow-from") == from && attr(s, "data-flow-to") == to)
            .unwrap()
    };
    for (from, to, side) in [
        ("설계", "대기", -1),
        ("설계", "면적조정", 1),
        ("재심", "사업", 0),
        ("재심", "범위변경", 1),
    ] {
        let p = path(edge(from, to));
        assert_eq!((p[1][0] - p[0][0]).signum(), side);
    }
    // The private re-review stays within the originating approval row.
    let coord = |id: &str, key: &str| -> i32 {
        let tag = svg.split('<').find(|s| attr(s, "data-id") == id).unwrap();
        attr(tag, key).parse().unwrap()
    };
    let x = coord("범위변경", "data-x");
    let y = coord("범위변경", "data-y");
    assert_ne!(x, 0);
    assert_eq!(x, coord("재심", "data-x"));
    assert!(
        coord("보안", "data-y") < y
            && y < coord("재심", "data-y")
            && coord("재심", "data-y") < coord("소방", "data-y")
    );
    let pinned = source.replace('}', &format!("position 범위변경 {x} {y}\n}}"));
    let moved = check(&pinned, 14);
    let review = moved
        .split('<')
        .find(|s| attr(s, "data-id") == "재심")
        .unwrap();
    assert_eq!(attr(review, "data-x"), x.to_string());
    // Files saved before local review pairs may still pin the correction
    // in the component below the final step.
    let legacy = source.replace('}', "position 범위변경 0 3439\n}");
    let legacy = check(&legacy, 14);
    let review = legacy
        .split('<')
        .find(|s| attr(s, "data-id") == "재심")
        .unwrap();
    assert_eq!(attr(review, "data-x"), "0");
    assert_eq!(
        attr(edge("설계", "대기"), "data-flow-route"),
        attr(edge("대기", "기안"), "data-flow-chain")
    );
}

#[test]
fn long_approval_chains_reach_actual_destinations_with_marked_intersections() {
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
        let cases = [
            "A",
            "B",
            "C",
            "author",
            "direct",
            "shared",
            "prev",
            "mixed_prev",
            "cross",
            "cross_direct",
        ];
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
                // A direct return between two corrected ones used to break
                // alternation and create an avoidable crossing.
                if mode == "cross_direct" && i % 2 == 0 {
                    edges += &format!("q{i} -> q{} when \"반려\"\n", i.saturating_sub(n / 2));
                    continue;
                }
                if mode == "mixed_prev" && i == 9 {
                    edges += &format!("q{i} -> q8 when \"반려\"\n");
                    continue;
                }
                let dest = match mode {
                    "direct" => "q0".into(),
                    "shared" => "fix".into(),
                    _ => format!("r{i}"),
                };
                edges += &format!("q{i} -> {dest} when \"반려\"\n");
                if !matches!(mode, "shared" | "direct") {
                    let target = match mode {
                        "author" => 0,
                        "prev" | "mixed_prev" => i - 1,
                        "cross" | "cross_direct" => i.saturating_sub(n / 2),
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
            let chart = check(&source, n);
            let crossings = chart.matches("data-flow-bridge=").count();
            match mode {
                "author" | "direct" | "shared" | "prev" | "mixed_prev" | "cross"
                | "cross_direct" => {
                    assert_eq!(crossings, 0, "{n} {mode}")
                }
                // The span-only layout needed 22, 10 and 22 crossings.
                "A" | "B" | "C" if n == 24 => {
                    assert!(crossings <= [16, 7, 17][case], "{mode}: {crossings}")
                }
                _ => {}
            }
        }
    }
}

#[test]
fn aligned_side_decision_and_three_way_retry_clear_their_nodes() {
    let source = r#"flow "Retry" {
        start s "Start"
        decision gate "Gate"
        end done "Done"
        decision mode "Mode"
        task inspect "Inspect"
        decision split "Exception"
        task right "Adjust"
        task left "Correct"
        s -> gate
        gate -> done when "yes"
        gate -> mode when "no"
        mode -> inspect when "active"
        inspect -> split
        split -> gate when "retry"
        split -> right when "adjust"
        split -> left when "correct"
        right -> gate
        left -> gate
    }"#;
    let diagram = parse(source).unwrap();
    let report = audit(&diagram, "showcase").unwrap();
    assert_eq!(report["errors"], 0, "{report}");
    // The imported one-way decision still warrants a branch warning.
    let warnings: Vec<_> = report["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["severity"] == "warning")
        .map(|item| item["code"].as_str().unwrap())
        .collect();
    assert_eq!(warnings, ["branch"]);
    let svg = render(&diagram);
    let tag = |key, id| svg.split('<').find(|s| attr(s, key) == id).unwrap();
    let [x, y, w, h] = numbers(attr(tag("data-id", "mode"), "data-flow-box"));
    let route = path(tag("data-flow-from", "mode"));
    assert_eq!(route[0], [x + w / 2, y + h]);
    assert!(route[1][1] > route[0][1]);
}

#[test]
fn seven_outputs_share_diamond_vertices_without_sharing_lines() {
    let mut source = String::from(
        "flow \"Dispatch\" {\n start s \"Open\"\n decision d \"Route\"\n task j \"Merge\"\n end z \"Done\"\n s -> d\n j -> z\n",
    );
    for i in 1..=7 {
        source.push_str(&format!(
            " task t{i} \"Region {i}\"\n d -> t{i} when \"area {i}\"\n t{i} -> j\n"
        ));
    }
    source.push('}');
    let diagram = parse(&source).unwrap();
    let report = audit(&diagram, "showcase").unwrap();
    assert_eq!(report["passed"], true, "{report}");
    let svg = render(&diagram);
    let diamond = svg.split('<').find(|s| attr(s, "data-id") == "d").unwrap();
    let mut routes = HashSet::new();
    for tag in svg.split('<').filter(|s| s.contains("data-flow-route=")) {
        let index = attr(tag, "data-flow-route").parse::<usize>().unwrap();
        assert!(routes.insert(index));
        let edge = &diagram.edges[index];
        assert_eq!(attr(tag, "data-flow-from"), edge.from);
        assert_eq!(attr(tag, "data-flow-to"), edge.to);
        let points = path(tag);
        if edge.from == "d" {
            assert!(at_port(diamond, points[0]));
        }
        if edge.to == "d" {
            assert!(at_port(diamond, *points.last().unwrap()));
        }
    }
    assert_eq!(routes.len(), 16);
    assert!(!svg.contains("data-flow-bridge="));
    let repeated = parse(&source.replace("area 2", "area 1")).unwrap();
    let report = audit(&repeated, "showcase").unwrap();
    assert_eq!(report["passed"], false);
    assert!(
        report["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "branch")
    );
}

#[test]
fn bidirectional_retry_and_parallel_steps_keep_separate_tracks() {
    let source = r#"flow "Review" {
        start s "Open"
        task a "Review"
        task b "Record"
        decision d "More work?"
        task t "Revise"
        end z "Archive"
        s -> a
        s -> b
        a -> d
        d -> t when "yes"
        t -> d
        d -> z when "no"
        b -> z
    }"#;
    let diagram = parse(source).unwrap();
    let report = audit(&diagram, "showcase").unwrap();
    assert_eq!(report["passed"], true, "{report}");
    assert_eq!(report["coverage"]["bridges"], 0);
    let svg = render(&diagram);
    assert_eq!(svg.matches("data-flow-route=").count(), 7);
    let leg = |a: &str, b: &str| {
        path(
            svg.split('<')
                .find(|s| attr(s, "data-flow-from") == a && attr(s, "data-flow-to") == b)
                .unwrap(),
        )
    };
    assert_ne!(&leg("d", "t")[0], leg("t", "d").last().unwrap());
}

#[test]
fn multiple_switches_reduce_crossings_without_expanding_either_axis() {
    let mut source =
        String::from("flow \"구매 승인\" {\nstart s \"구매 요청\"\ntask q0 \"품의서 작성\"\n");
    let mut edges = String::from("s -> q0 -> q1\n");
    for i in 1..=36 {
        let target = (31 * i / (i % 6 + 1) + 17) % i;
        source += &format!("decision q{i} \"{i}차 결재\"\ntask r{i} \"{i}차 보완\"\n");
        edges += &format!(
            "q{i} -> q{} when \"승인\"\nq{i} -> r{i} when \"반려\"\nr{i} -> q{target}\n",
            i + 1
        );
    }
    source += &format!("end q37 \"발주 완료\"\n{edges}}}");
    let svg = check(&source, 36);
    // One switch per destination produced 25 intersections at 928 x 7188.
    let [_, _, width, height] = numbers(attr(&svg, "viewBox"));
    assert!(width <= 928 && height <= 7188, "{width} x {height}");
    let crossings = svg.matches("data-flow-bridge=").count();
    assert!(crossings <= 22, "{crossings}");
    assert_eq!(svg, render(&parse(&source).unwrap()));
}
