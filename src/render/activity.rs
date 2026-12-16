//! Vertical activity flows: keep the main path on one axis. Place exceptional
//! paths in free columns, starting with the deepest split on each path.
use super::*;

pub(super) fn enabled(d: &Diagram) -> bool {
    d.kind == Kind::Flow
        && d.direction == "down"
        && d.groups.is_empty()
        && d.nodes.iter().any(|n| n.kind == "decision")
        && d.nodes.iter().any(|n| n.pos.is_none())
        && d.nodes
            .iter()
            .all(|n| uml::mark(n).is_none() && n.shape.is_none())
}

pub(super) fn priority(text: &str) -> i8 {
    match text
        .trim()
        .trim_matches(['[', ']'])
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "승인" | "통과" | "예" | "허용" | "정상" | "성공" | "합격" | "충족" | "일치" | "yes"
        | "true" | "approved" | "approve" | "accepted" | "pass" | "ok" | "success" => -1,
        "반려" | "거부" | "거절" | "아니오" | "아니요" | "실패" | "불합격" | "불일치" | "부족"
        | "no" | "false" | "reject" | "rejected" | "denied" | "declined" | "fail" | "else" => 1,
        _ => 0,
    }
}

// Ignore only edges back into the active traversal. A previously finished
// destination can be a merge and must still wait for its longest incoming path.
fn visit(i: usize, next: &mut [Vec<usize>], state: &mut [u8]) {
    state[i] = 1;
    let mut forward = Vec::new();
    for j in std::mem::take(&mut next[i]) {
        if state[j] == 0 {
            visit(j, next, state);
        }
        if state[j] == 2 {
            forward.push(j);
        }
    }
    next[i] = forward;
    state[i] = 2;
}

pub(super) fn arrange(
    d: &Diagram,
    links: &[(usize, usize, &str)],
    boxes: &mut [Bounds],
    spacing: &[i32],
) {
    let n = boxes.len();
    let mut next = vec![vec![]; n];
    let mut incoming = vec![false; n];
    let mut gap = style::gap(d, "ink.nodeGap", 64);
    for &(a, b, text) in links {
        if d.nodes[b].kind == "start" {
            continue;
        }
        let decision = d.nodes[a].kind == "decision";
        let order = if decision { priority(text) } else { 0 };
        if decision {
            let label = Label::new(&guard(text), 160).styled(&d.nodes[a], "arrow.");
            gap = gap.max(label.w + 36 - boxes[b].rx);
        }
        next[a].push((order, b));
        incoming[b] = true;
    }
    let mut next: Vec<Vec<usize>> = next
        .into_iter()
        .map(|mut edges| {
            edges.sort_by_key(|&(p, _)| p);
            edges.into_iter().map(|(_, j)| j).collect()
        })
        .collect();
    let mut state = vec![0; n];
    let mut roots = Vec::new();
    for i in (0..n)
        .filter(|&i| d.nodes[i].kind == "start")
        .chain((0..n).filter(|&i| !incoming[i]))
        .chain(0..n)
    {
        if state[i] == 0 {
            roots.push(i);
            visit(i, &mut next, &mut state);
        }
    }

    let rows = layers(d, &next);
    let mut rank = vec![0; n];
    for (r, row) in rows.iter().enumerate() {
        for &i in row {
            rank[i] = r;
        }
    }
    // Keep a clear horizontal entrance for returns. If a prior branch
    // finishes on the exact same rank, finish it just above the return.
    let mut returns = vec![false; n];
    for &(a, b, _) in links {
        if rank[a] > rank[b] {
            returns[b] = true;
        }
    }
    let mut y = 0;
    for row in &rows {
        for returning in [false, true] {
            let nodes = row.iter().copied().filter(|&i| returns[i] == returning);
            let Some(h) = nodes.clone().map(|i| boxes[i].ry).max() else {
                continue;
            };
            let mut after = 0;
            for i in nodes {
                boxes[i].y = y + h;
                let final_node = d.nodes[i].kind == "end";
                after = after.max(spacing[i].max(if final_node { 62 } else { 0 }));
            }
            y += 2 * h + after;
        }
    }

    // A column stays reserved across gaps in a long vertical connector.
    // Include the split's own row so that its horizontal exit stays clear.
    let mut columns = vec![None; n];
    let mut loops = vec![];
    let mut used = vec![0; rows.len()];
    let mut widths = Vec::new();
    let mut pending: Vec<_> = roots.into_iter().rev().map(|i| (i, rank[i])).collect();
    while let Some((start, top)) = pending.pop() {
        let mut chain = vec![];
        let mut current = Some(start);
        while let Some(i) = current {
            if columns[i].is_some() {
                break;
            }
            chain.push(i);
            pending.extend(next[i].iter().skip(1).map(|&j| (j, rank[i])));
            current = next[i].first().copied();
        }
        let Some(&last) = chain.last() else { continue };
        if let Some(target) = links.iter().find_map(|&(a, b, _)| {
            (a == last && columns[b] == Some(0) && rank[b] < top).then_some(rank[b])
        }) {
            loops.push((target, top, chain.clone()));
        }
        let range = &mut used[top..=rank[last]];
        let column = *range.iter().max().unwrap();
        range.fill(column + 1);
        if column == widths.len() {
            widths.push(0);
        }
        for i in chain {
            columns[i] = Some(column);
            widths[column] = widths[column].max(boxes[i].rx);
        }
    }
    let mut centers = vec![0; widths.len()];
    for i in 1..widths.len() {
        centers[i] = centers[i - 1] + widths[i - 1] + gap + widths[i];
    }
    for (b, column) in boxes.iter_mut().zip(columns) {
        b.x = centers[column.unwrap()];
    }
    // Interleaved intervals A..B..A..B cannot be drawn on the same side
    // of the spine. Nested or disjoint intervals can stay on the right.
    loops.sort_by_key(|&(_, end, _)| end);
    let mut placed = vec![];
    for (start, end, chain) in loops {
        let mut conflicts = [0, 0];
        for &(a, b, side) in &placed {
            if a < start && start < b && b < end {
                conflicts[side] += 1;
            }
        }
        let left = conflicts[0] > conflicts[1];
        if left {
            for i in chain {
                boxes[i].x = -boxes[i].x;
            }
        }
        placed.push((start, end, usize::from(left)));
    }
}

type Point = (i32, i32);

/// Spread paths arriving from the same direction across the available port.
/// The outermost return must land highest to avoid crossing inner returns.
fn fan(sources: &mut [usize], i: usize, boxes: &[Bounds], room: i32) -> (i32, i32) {
    sources.sort_by_key(|&k| (boxes[k].y, k));
    let n = sources.len() as i32;
    let index = sources.iter().position(|&k| k == i).unwrap_or(0) as i32;
    let stride = (room * 2 / (n - 1).max(1)).min(24);
    (index, ((n - 1) - 2 * index) * stride / 2)
}

pub(super) fn route(
    d: &Diagram,
    links: &[(usize, usize, &str)],
    boxes: &[Bounds],
    index: usize,
) -> Option<(Vec<Point>, Point)> {
    let (i, j, text) = links[index];
    let (a, b) = (boxes[i], boxes[j]);
    let decision = d.nodes[i].kind == "decision";
    let (start, end) = (a.y + a.ry, b.y - b.ry);
    let label_width = || {
        Label::new(&guard(text), 160)
            .styled(&d.nodes[i], "arrow.")
            .w
    };
    if a.y - a.ry > b.y + b.ry {
        let side = if a.x < b.x { -1 } else { 1 };
        let mut sources: Vec<_> = links
            .iter()
            .filter_map(|&(k, t, _)| {
                (t == j && boxes[k].y > b.y + b.ry && (boxes[k].x < b.x) == (side < 0)).then_some(k)
            })
            .collect();
        let diamond = d.nodes[j].kind == "decision"
            && links
                .iter()
                .any(|&(k, t, _)| k == j && (boxes[t].x - b.x).signum() == side);
        let (order, dy) = fan(&mut sources, i, boxes, if diamond { 9 } else { b.ry - 10 });
        let from = side * a.x + a.rx;
        let (tx, ty, rail) = if diamond {
            // The side vertex already carries a guard. Dock below that
            // vertex and outside the loops nested inside this return.
            let delta = (b.ry * 2 / 3 + dy).clamp(16, b.ry - 6);
            let outside = links
                .iter()
                .filter_map(|&(k, t, _)| {
                    let (s, v) = (boxes[k], boxes[t]);
                    (s.y > b.y && s.y < a.y && v.y > s.y && side * (v.x - s.x) > 0)
                        .then_some(side * v.x + v.rx)
                })
                .max()
                .unwrap_or(from);
            (
                b.x + side * b.rx * (b.ry - delta) / b.ry,
                b.y + delta,
                outside.max(from) + 24 + order * 16,
            )
        } else {
            let outside = boxes
                .iter()
                .filter(|v| v.y >= b.y && v.y <= a.y)
                .map(|v| side * v.x + v.rx)
                .max()
                .unwrap_or(from);
            (b.x + side * b.rx, b.y + dy, outside + 42 + order * 30)
        };
        let rail = side
            * if text.is_empty() {
                rail
            } else {
                rail.max(from + label_width() + 36 + order * 30)
            };
        let from = side * from;
        return Some((
            vec![(from, a.y), (rail, a.y), (rail, ty), (tx, ty)],
            ((from + rail) / 2, a.y),
        ));
    }
    if end <= start {
        return None;
    }
    if decision && (a.x - b.x).abs() > a.rx {
        let side = (b.x - a.x).signum();
        let from = a.x + side * a.rx;
        let mut sources: Vec<_> = links
            .iter()
            .filter_map(|&(k, t, _)| {
                (t == j
                    && d.nodes[k].kind == "decision"
                    && boxes[k].y < b.y
                    && (b.x - boxes[k].x).signum() == side)
                    .then_some(k)
            })
            .collect();
        let (_, dx) = fan(&mut sources, i, boxes, b.rx - 18);
        let to = b.x + side * dx;
        return Some((
            vec![(from, a.y), (to, a.y), (to, end)],
            ((from + to) / 2, a.y),
        ));
    }
    if a.x > b.x + b.rx && !decision {
        let to = b.x + b.rx;
        return Some((
            vec![(a.x, start), (a.x, b.y), (to, b.y)],
            ((a.x + to) / 2, b.y),
        ));
    }
    if decision
        && a.x == b.x
        && boxes
            .iter()
            .any(|v| v.y > start && v.y < end && (v.x - a.x).abs() < v.rx)
    {
        // Skip an extra approval on the left, away from its rejection port.
        let x = boxes
            .iter()
            .filter(|v| v.y >= a.y && v.y <= b.y && v.x == a.x)
            .map(|v| v.x - v.rx)
            .min()
            .unwrap_or(a.x - a.rx)
            - 40
            - label_width() / 2;
        return Some((
            vec![(a.x - a.rx, a.y), (x, a.y), (x, b.y), (b.x - b.rx, b.y)],
            (x, (a.y + b.y) / 2),
        ));
    }
    None
}
