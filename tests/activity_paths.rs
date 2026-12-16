use flow_intelligence::{parse, quality::audit, render};
use std::collections::{HashMap, HashSet};

type Point = (i32, i32);

// Include the control vertex of each Q elbow to recover the original
// orthogonal legs, independent of the renderer's corner radius.
fn points(path: &str) -> Vec<Point> {
    let mut values = path
        .split_whitespace()
        .map(|v| v.trim_start_matches(['M', 'L', 'Q']).parse().unwrap());
    std::iter::from_fn(|| Some((values.next()?, values.next().unwrap()))).collect()
}

fn check_routes(source: &str) -> String {
    let d = parse(source).unwrap();
    let svg = render(&d);
    let routes: Vec<_> = svg
        .split("<path ")
        .skip(1)
        .map(|part| part.split_once('>').unwrap().0)
        .filter(|tag| tag.contains("marker-end="))
        .map(|tag| {
            let d = tag.split_once(" d=\"").unwrap().1;
            points(d.split_once('"').unwrap().0)
        })
        .collect();
    assert_eq!(routes.len(), d.edges.len());

    let endpoint = |i: usize, p| {
        let edge = &d.edges[i];
        if routes[i].first() == Some(&p) {
            Some(&edge.from)
        } else if routes[i].last() == Some(&p) {
            Some(&edge.to)
        } else {
            None
        }
    };
    let coords = |key: &str| -> HashSet<Point> {
        svg.split(&format!(" {key}=\""))
            .skip(1)
            .map(|s| {
                let (x, y) = s.split('"').next().unwrap().split_once(' ').unwrap();
                (x.parse().unwrap(), y.parse().unwrap())
            })
            .collect()
    };
    let dots = coords("data-flow-join");
    let arcs = coords("data-flow-bridge");
    let mut occupied = HashMap::<Point, Vec<(usize, usize)>>::new();
    let mut expanded = Vec::new();
    for (i, route) in routes.iter().enumerate() {
        let mut pixels = vec![route[0]];
        for pair in route.windows(2) {
            let ((x, y), (u, v)) = (pair[0], pair[1]);
            assert!(x == u || y == v);
            let (dx, dy) = (u - x, v - y);
            for k in 1..=dx.abs() + dy.abs() {
                pixels.push((x + k * dx.signum(), y + k * dy.signum()));
            }
        }
        for (p, id) in [
            (route[0], &d.edges[i].from),
            (*route.last().unwrap(), &d.edges[i].to),
        ] {
            let tag = svg.split_once(&format!("data-id=\"{id}\"")).unwrap().1;
            let attr = |s: &str| {
                tag.split_once(&format!("data-{s}=\""))
                    .unwrap()
                    .1
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<i32>()
                    .unwrap()
            };
            let (x, y, w, h) = (attr("x"), attr("y"), attr("rx"), attr("ry"));
            assert!(
                [(x + w, y), (x - w, y), (x, y - h), (x, y + h)].contains(&p),
                "{id} {p:?}"
            );
        }
        expanded.push(pixels);
    }
    // Only an explicitly marked merge can share a run. From the dot
    // onward every pixel must agree, including the final arrow tip.
    for (i, path) in expanded.iter().enumerate() {
        let mut merged = HashSet::new();
        for (k, &p) in path.iter().enumerate() {
            let others = occupied.entry(p).or_default();
            for &(j, m) in others.iter() {
                if merged.contains(&j)
                    || endpoint(i, p).is_some_and(|id| endpoint(j, p) == Some(id))
                {
                    continue;
                }
                if dots.contains(&p) && d.edges[i].to == d.edges[j].to {
                    assert_eq!(path[k..], expanded[j][m..]);
                    merged.insert(j);
                } else {
                    assert!(arcs.contains(&p), "edges {i} and {j} intersect at {p:?}");
                }
            }
            others.push((i, k));
        }
    }
    let report = audit(&d, "showcase").unwrap();
    assert_eq!(report["passed"], true, "{report}");
    svg
}

#[test]
fn procurement_uses_separate_corridors_for_rework_and_payment_corrections() {
    let svg = check_routes(include_str!("../examples/advanced/procurement.flow"));
    assert!(
        svg == include_str!("../docs/procurement.svg").trim_end(),
        "Refresh docs/procurement.svg with mumu render examples/advanced/procurement.flow"
    );
}

#[test]
fn two_reviews_can_return_to_the_same_task() {
    check_routes(
        r#"flow "결재 보완" {
    start 요청 "요청 접수"
    task 검토 "견적 확인"
    decision 팀장 "팀장 결재"
    decision 본부장 "본부장 결재"
    task 보완 "견적 보완"
    task 수정 "수량 수정"
    end 완료 "발주 완료"
    요청 -> 검토 -> 팀장
    팀장 -> 본부장 when "승인"
    팀장 -> 보완 when "반려"
    보완 -> 검토
    본부장 -> 완료 when "승인"
    본부장 -> 수정 when "반려"
    수정 -> 검토
}"#,
    );
}

#[test]
fn a_direct_rejection_does_not_retrace_the_submission_edge() {
    check_routes(
        r#"flow "반려 후 재검토" {
    start 요청 "요청"
    task 검토 "검토"
    decision 결재 "결재"
    end 발주 "발주"
    요청 -> 검토 -> 결재
    결재 -> 발주 when "승인"
    결재 -> 검토 when "반려"
}"#,
    );
}

#[test]
fn interleaved_rejections_return_to_the_correct_review() {
    let svg = check_routes(include_str!("../examples/advanced/review.flow"));
    assert!(svg == include_str!("../docs/review.svg").trim_end());
}

#[test]
fn two_to_four_approvals_can_return_to_any_earlier_reviewer() {
    use std::fmt::Write;
    // Each of the n reviewers can send a revision to the author or to
    // any preceding reviewer. Exhaust all 2! + 3! + 4! return patterns.
    for n in 2..=4 {
        for mut pattern in 0..(1..=n).product::<usize>() {
            let mut source =
                String::from("flow \"지출 결재\" {\nstart s \"접수\"\ntask q0 \"기안\"\n");
            for i in 1..=n {
                writeln!(
                    source,
                    "decision q{i} \"{i}차 결재\"\ntask r{i} \"{i}차 반려 보완\""
                )
                .unwrap();
            }
            writeln!(source, "end q{} \"지급 확정\"\ns -> q0 -> q1", n + 1).unwrap();
            for i in 1..=n {
                writeln!(source, "q{i} -> q{} when \"승인\"", i + 1).unwrap();
                writeln!(
                    source,
                    "q{i} -> r{i} when \"반려\"\nr{i} -> q{}",
                    pattern % i
                )
                .unwrap();
                pattern /= i;
            }
            source.push('}');
            check_routes(&source);
        }
    }
}

#[test]
fn three_reviewers_can_share_one_correction_task() {
    check_routes(
        r#"flow "공통 반려함" {
    direction down
    start 시작 "접수"
    task 신청서 "신청서 작성"
    decision 팀장 "팀장 결재"
    decision 재무 "재무 결재"
    decision 본부장 "본부장 결재"
    task 보완 "보완"
    end 완료 "지급 완료"
    시작 -> 신청서 -> 팀장
    팀장 -> 재무 when "승인"
    팀장 -> 보완 when "반려"
    재무 -> 본부장 when "승인"
    재무 -> 보완 when "반려"
    본부장 -> 완료 when "승인"
    본부장 -> 보완 when "반려"
    보완 -> 신청서
}"#,
    );
}
