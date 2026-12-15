//! A service's named port fixes both the attachment point and the first segment.
//! Explicit alignments become equivalence classes before the axis ranks are solved.
use super::*;
use std::collections::{HashSet, VecDeque};

const BAD: &str = "아키텍처 서비스, 그룹 또는 포트 선언을 확인하세요.";
const INK: &str = "#234263";
type Point = (i32, i32);
struct Part<'a> {
    id: &'a str,
    parent: &'a str,
    label: &'a str,
    icon: &'a str,
    junction: bool,
}
#[derive(Copy, Clone)]
struct Port {
    node: usize,
    group: bool,
    delta: Point,
}
impl Port {
    fn parse(ids: &HashMap<&str, usize>, id: &str, side: &str) -> Result<Self, String> {
        let (id, group) = id
            .strip_suffix("{group}")
            .map_or((id, false), |v| (v, true));
        let node = *ids
            .get(id)
            .ok_or("선언되지 않은 서비스 또는 접합점입니다.")?;
        let delta = match side {
            "L" => (-1, 0),
            "R" => (1, 0),
            "T" => (0, -1),
            "B" => (0, 1),
            _ => return Err(BAD.into()),
        };
        Ok(Self { node, group, delta })
    }
}
struct Link {
    a: Port,
    b: Port,
    backward: bool,
    forward: bool,
}

#[derive(Default)]
struct Axis {
    equal: Vec<(usize, usize)>,
    ordered: Vec<(usize, usize)>,
    adjacent: Vec<(usize, usize)>,
}
impl Axis {
    fn constraint(&mut self, i: usize, j: usize, start: i32, end: i32) {
        match (start - end).signum() {
            1 => self.ordered.push((i, j)),
            -1 => self.ordered.push((j, i)),
            _ => self.adjacent.push((i, j)),
        }
    }
    fn solve(&self, n: usize) -> (Vec<i32>, bool) {
        let mut group: Vec<_> = (0..n).collect();
        for &(a, b) in &self.equal {
            let (u, v) = (group[a], group[b]);
            if u != v {
                for g in &mut group {
                    if *g == v {
                        *g = u;
                    }
                }
            }
        }
        let mut children = vec![vec![]; n];
        let mut indegree = vec![0; n];
        let mut fixed = vec![false; n];
        for &(a, b) in &self.ordered {
            let (u, v) = (group[a], group[b]);
            children[u].push(v);
            indegree[v] += 1;
            fixed[u] = true;
            fixed[v] = true;
        }
        let mut q: VecDeque<_> = (0..n).filter(|&i| indegree[i] == 0).collect();
        let mut coord = vec![0; n];
        while let Some(u) = q.pop_front() {
            for &v in &children[u] {
                coord[v] = coord[v].max(coord[u] + 2);
                indegree[v] -= 1;
                if indegree[v] == 0 {
                    q.push_back(v);
                }
            }
        }
        let mut neighbours = vec![vec![]; n];
        for &(a, b) in &self.adjacent {
            neighbours[group[a]].push(group[b]);
            neighbours[group[b]].push(group[a]);
        }
        for i in 0..n {
            if fixed[i] || neighbours[i].is_empty() {
                continue;
            }
            let known = neighbours[i]
                .iter()
                .filter(|&&j| fixed[j])
                .map(|&j| coord[j]);
            if let (Some(min), Some(max)) = (known.clone().min(), known.max()) {
                coord[i] = (min + max) / 2;
                fixed[i] = true;
            }
        }
        (
            group.iter().map(|&g| coord[g]).collect(),
            indegree.iter().any(|&i| i > 0),
        )
    }
}

fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
}
fn part(mut rest: &str, junction: bool) -> Result<Part<'_>, String> {
    let end = rest.find(['(', '[', ' ', '\t']).unwrap_or(rest.len());
    let id = &rest[..end];
    if !valid(id) {
        return Err(BAD.into());
    }
    rest = rest[end..].trim_start();
    let mut icon = "";
    let mut label = id;
    if let Some(s) = rest.strip_prefix('(') {
        (icon, rest) = s.split_once(')').ok_or(BAD)?;
        rest = rest.trim_start();
    }
    if let Some(s) = rest.strip_prefix('[') {
        (label, rest) = s.rsplit_once(']').ok_or(BAD)?;
        label = label.trim().trim_matches('"');
    }
    let parent = if rest.trim().is_empty() {
        ""
    } else {
        let parent = rest.trim().strip_prefix("in ").ok_or(BAD)?.trim();
        if !valid(parent) {
            return Err(BAD.into());
        }
        parent
    };
    Ok(Part {
        id,
        parent,
        label,
        icon,
        junction,
    })
}

fn symbol(p: &mut Page, icon: &str, x: i32, y: i32, small: bool) -> bool {
    let (name, shape) = match icon {
        "cloud" => (
            "cloud",
            r#"<path d="M-15 10a8 8 0 0 1-2-16a12 12 0 0 1 23-3a10 10 0 1 1 7 19Z"/>"#,
        ),
        "internet" => (
            "internet",
            r#"<circle r="17"/><ellipse rx="8" ry="17"/><path d="M-17 0H17M-14 -9H14M-14 9H14"/>"#,
        ),
        "database" => (
            "database",
            r#"<path d="M-16 -12V12a16 6 0 0 0 32 0V-12Z"/><ellipse cy="-12" rx="16" ry="6"/><path d="M-16 0a16 6 0 0 0 32 0" fill="none"/>"#,
        ),
        "disk" => (
            "disk",
            r#"<path d="M-20 5L-15 -15H15L20 5V14H-20Z"/><path d="M-20 5H20M-15 10H-9M11 10H15"/>"#,
        ),
        "server" => (
            "server",
            r#"<path d="M-19 -15H19V-2H-19ZM-19 2H19V15H-19Z"/><path d="M-14 -9H-6M-14 9H-6M11 -9H14M11 9H14"/>"#,
        ),
        _ => (
            "service",
            r#"<rect x="-16" y="-14" width="32" height="28" rx="4"/><path d="M-10 -5H10M-10 4H6"/>"#,
        ),
    };
    let scale = if small { "0.57" } else { "1" };
    write!(p.body,r##"<g data-icon="{name}" transform="translate({x} {y}) scale({scale})" fill="#e3f4fa" stroke="#1f6282" stroke-width="2" stroke-linejoin="round">{shape}</g>"##).unwrap();
    !icon.is_empty() && icon != name
}

fn head(p: &mut Page, (x, y): Point, (u, v): Point) {
    write!(
        p.body,
        r#"<path d="M{x} {y}l{} {}l{} {}Z" fill="{INK}"/>"#,
        u * 11 - v * 5,
        v * 11 + u * 5,
        v * 10,
        -u * 10
    )
    .unwrap();
}

fn route(p: &mut Page, start: Point, end: Point, edge: &Link) {
    let (x, y) = start;
    let (a, b) = end;
    let (u, v) = edge.a.delta;
    let (h, k) = edge.b.delta;
    let (x1, y1, x2, y2) = (x + u * 18, y + v * 18, a + h * 18, b + k * 18);
    let (mx, my) = ((x1 + x2) / 2, (y1 + y2) / 2);
    write!(p.body,r#"<path stroke="{INK}" stroke-width="2" fill="none" stroke-linejoin="round" d="M{x} {y}L{x1} {y1}"#).unwrap();
    match (u != 0, h != 0) {
        (true, true) if u == h => write!(
            p.body,
            "H{}V{y2}",
            if u > 0 { x1.max(x2) } else { x1.min(x2) }
        ),
        (true, true) => write!(p.body, "H{mx}V{y2}"),
        (false, false) if v == k => write!(
            p.body,
            "V{}H{x2}",
            if v > 0 { y1.max(y2) } else { y1.min(y2) }
        ),
        (false, false) => write!(p.body, "V{my}H{x2}"),
        (true, false) => write!(p.body, "H{x2}"),
        (false, true) => write!(p.body, "V{y2}"),
    }
    .unwrap();
    write!(p.body, r#"L{x2} {y2}L{a} {b}"/>"#).unwrap();
    if edge.backward {
        head(p, start, (u, v));
    }
    if edge.forward {
        head(p, end, (h, k));
    }
}
pub(super) fn draw(_: &str, lines: &[&str]) -> ResultSvg {
    let (mut ids, mut groups) = (HashMap::new(), HashMap::new());
    let mut services = Vec::new();
    let mut frames = Vec::new();
    let mut edges = Vec::new();
    let (mut x_axis, mut y_axis) = (Axis::default(), Axis::default());
    let mut pending = vec![];
    let mut partial = false;
    let mut title = "";
    for line in lines {
        let s = line.split_once("%%").map_or(*line, |t| t.0).trim();
        if s.is_empty() {
            continue;
        }
        let (tag, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let rest = rest.trim();
        match tag {
            "group" | "service" | "junction" => {
                let item = part(rest, tag == "junction")?;
                if ids.contains_key(item.id) || groups.contains_key(item.id) {
                    return Err("그룹과 서비스 이름은 서로 달라야 합니다.".into());
                }
                if tag == "group" {
                    groups.insert(item.id, frames.len());
                    frames.push(item);
                } else {
                    ids.insert(item.id, services.len());
                    services.push(item);
                }
            }
            "title" => title = rest,
            "align" => {
                let mut parts = rest.split_whitespace();
                let (same, spread) = match parts.next() {
                    Some("row") => (&mut y_axis, &mut x_axis),
                    Some("column") => (&mut x_axis, &mut y_axis),
                    _ => return Err(BAD.into()),
                };
                let members = parts
                    .map(|id| ids.get(id).copied().ok_or(BAD))
                    .collect::<Result<Vec<_>, _>>()?;
                if members.len() < 2
                    || members.iter().collect::<HashSet<_>>().len() != members.len()
                {
                    return Err(BAD.into());
                }
                for pair in members.windows(2) {
                    same.equal.push((pair[0], pair[1]));
                    spread.ordered.push((pair[0], pair[1]));
                }
            }
            _ if s.contains(':') => pending.push(s),
            _ => partial = true,
        }
    }
    if services.is_empty() {
        return Err(BAD.into());
    }
    for s in pending {
        let (id, tail) = s.split_once(':').ok_or(BAD)?;
        let (spec, target) = tail.rsplit_once(':').ok_or(BAD)?;
        let spec = spec.split_whitespace().collect::<String>();
        let (left, right) = spec.split_once("--").ok_or(BAD)?;
        let backward = left.ends_with('<');
        let forward = right.starts_with('>');
        let a = Port::parse(&ids, id.trim(), left.strip_suffix('<').unwrap_or(left))?;
        let b = Port::parse(
            &ids,
            target.trim(),
            right.strip_prefix('>').unwrap_or(right),
        )?;
        x_axis.constraint(a.node, b.node, a.delta.0, b.delta.0);
        y_axis.constraint(a.node, b.node, a.delta.1, b.delta.1);
        edges.push(Link {
            a,
            b,
            backward,
            forward,
        });
    }
    let (xs, bad_x) = x_axis.solve(services.len());
    let (ys, bad_y) = y_axis.solve(services.len());
    partial |= bad_x || bad_y;
    let mut ancestry = vec![];
    for frame in &frames {
        let mut top = frame;
        let mut depth = 0;
        while !top.parent.is_empty() {
            top = &frames[*groups.get(top.parent).ok_or(BAD)?];
            depth += 1;
            if depth > 32 {
                return Err("그룹 순환 또는 과도한 중첩입니다.".into());
            }
        }
        ancestry.push(depth);
    }
    let max_depth = ancestry.iter().copied().max().unwrap_or(0) + 1;
    let w = services
        .iter()
        .chain(&frames)
        .map(|s| measure(s.label) + 52)
        .max()
        .unwrap()
        .max(142);
    let pitch = w + 110 + max_depth * 48;
    let row = 160 + max_depth * 68;
    let mut points: Vec<Point> = vec![];
    let mut occupied = HashSet::new();
    let mut bounds = vec![(i32::MAX, i32::MAX, 0, 0); frames.len()];
    for (i, item) in services.iter().enumerate() {
        let mut x = xs[i];
        let y = ys[i];
        while occupied.contains(&(x, y)) {
            x += 2;
        }
        for u in x - 1..=x + 1 {
            for v in y - 1..=y + 1 {
                occupied.insert((u, v));
            }
        }
        if x != xs[i] && x_axis.equal.iter().any(|&(a, b)| a == i || b == i) {
            partial = true;
        }
        if (x as i64 + 1) * pitch as i64 > 99000 || (y as i64 + 1) * row as i64 > 117000 {
            return Err("아키텍처 도면 범위를 초과했습니다.".into());
        }
        let cx = (x + 1) * pitch / 2;
        let cy = (y + 1) * row / 2 + max_depth * 18 + if title.is_empty() { 0 } else { 36 };
        points.push((cx, cy));
        let mut parent = item.parent;
        let mut level = 1;
        while !parent.is_empty() {
            let index = *groups.get(parent).ok_or(BAD)?;
            let (l, t, r, b) = &mut bounds[index];
            *l = (*l).min(cx - w / 2 - level * 23);
            *r = (*r).max(cx + w / 2 + level * 23);
            *t = (*t).min(cy - 42 - level * 45);
            *b = (*b).max(cy + 42 + level * 20);
            level += 1;
            parent = frames[index].parent;
        }
    }
    let mut p = Page::default();
    p.label(20, 28, title, INK);
    let mut order: Vec<_> = (0..frames.len()).collect();
    order.sort_by_key(|&i| ancestry[i]);
    for i in order {
        let (l, t, r, b) = bounds[i];
        if r <= l || b <= t {
            partial = true;
            continue;
        }
        let f = &frames[i];
        write!(p.body, r#"<g data-group="{}">"#, escape(f.id)).unwrap();
        p.rect(
            l,
            t,
            r - l,
            b - t,
            if ancestry[i] % 2 == 0 {
                "#f2f8fc"
            } else {
                "#f9fafc"
            },
            "#83abc9",
        );
        partial |= symbol(&mut p, f.icon, l + 23, t + 21, true);
        p.label(l + 43, t + 26, f.label, INK);
        p.body.push_str("</g>");
    }
    let position = |port: Port| -> Result<Point, String> {
        let (x, y) = points[port.node];
        let item = &services[port.node];
        let (u, v) = port.delta;
        if port.group {
            let (l, t, r, b) = bounds[*groups
                .get(item.parent)
                .ok_or("그룹 포트를 사용하려면 서비스가 그룹에 속해야 합니다.")?];
            Ok((
                if u < 0 {
                    l
                } else if u > 0 {
                    r
                } else {
                    x
                },
                if v < 0 {
                    t
                } else if v > 0 {
                    b
                } else {
                    y
                },
            ))
        } else {
            Ok((
                x + u * if item.junction { 5 } else { w / 2 },
                y + v * if item.junction { 5 } else { 42 },
            ))
        }
    };
    for edge in &edges {
        route(&mut p, position(edge.a)?, position(edge.b)?, edge);
    }
    for (item, &(x, y)) in services.iter().zip(&points) {
        write!(
            p.body,
            r#"<g data-service="{}" data-x="{x}" data-y="{y}">"#,
            escape(item.id)
        )
        .unwrap();
        if item.junction {
            write!(p.body, r#"<circle cx="{x}" cy="{y}" r="6" fill="{INK}"/>"#).unwrap();
            p.bound(x + 6, y + 6);
            p.labels += 1;
        } else {
            p.rect(x - w / 2, y - 42, w, 84, "#ffffff", "#7aa7bf");
            partial |= symbol(&mut p, item.icon, x, y - 12, false);
            p.label(x - measure(item.label) / 2, y + 28, item.label, INK);
        }
        p.body.push_str("</g>");
    }
    p.finish(if partial{"추가 아이콘 팩, 빈 그룹, 충돌하는 배치 조건 또는 미지원 지시문이 있어 기본 기호와 배치를 사용했습니다."}else{""})
}
