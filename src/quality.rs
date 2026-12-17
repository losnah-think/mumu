//! Local .flow checks. Inspect the paths the renderer actually emits rather
//! than assuming the line between two node centers is the route.
use crate::{Diagram, Edge, Kind, Node, check, render};
use petgraph::unionfind::UnionFind;
use quick_xml::{Reader, events::Event};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

pub fn audit(d: &Diagram, profile: &str) -> Result<Value, String> {
    run(d, profile, None)
}

/// Lines must use the same normalization and indexing as document::extract.
/// The report contains reference numbers and outcomes, never the source lines.
pub fn audit_with_lines(d: &Diagram, profile: &str, lines: &[String]) -> Result<Value, String> {
    run(d, profile, Some(lines))
}

fn issue(level: &str, code: &str, line: usize, message: impl Into<String>, fix: &str) -> Value {
    json!({"severity":level,"code":code,"line":line,"message":message.into(),"fix":fix})
}
fn node(mut v: Value, n: &Node) -> Value {
    v["node"] = json!(n.id);
    if let Some(line) = n.source {
        v["source"] = json!(line)
    }
    v
}
fn edge(mut v: Value, d: &Diagram, i: usize) -> Value {
    let e = &d.edges[i];
    v["edge"] = json!(i);
    v["from"] = json!(e.from);
    v["to"] = json!(e.to);
    v
}

fn run(d: &Diagram, profile: &str, lines: Option<&[String]>) -> Result<Value, String> {
    if !matches!(profile, "standard" | "showcase") {
        return Err("품질 기준은 standard 또는 showcase입니다.".into());
    }
    if let Some(view) = &d.view {
        return Ok(view.audit(d, profile));
    }
    if d.nodes.len() > 256 || d.edges.len() > 512 || d.groups.len() > 64 {
        return Err("Flow 문법의 모델 크기를 초과했습니다.".into());
    }
    let mut out = vec![];
    let mut ids = HashMap::new();
    let mut groups = HashSet::new();
    if d.nodes.is_empty() || d.title.trim().is_empty() {
        out.push(issue(
            "error",
            "empty_diagram",
            1,
            "제목이나 노드가 없습니다.",
            "제목과 한 개 이상의 노드를 선언하세요.",
        ));
    }
    for g in &d.groups {
        if g.id.is_empty() || !groups.insert(g.id.as_str()) {
            out.push(issue(
                "error",
                "group_id",
                1,
                format!("구역 ID ‘{}’가 유효하지 않습니다.", g.id),
                "고유한 구역 ID를 지정하세요.",
            ));
        }
    }
    for (i, n) in d.nodes.iter().enumerate() {
        if n.id.is_empty()
            || groups.contains(n.id.as_str())
            || ids.insert(n.id.as_str(), i).is_some()
        {
            out.push(node(
                issue(
                    "error",
                    "node_id",
                    n.line,
                    "노드 ID가 비어 있거나 중복됩니다.",
                    "구역과 노드 전체에서 고유한 ID를 사용하세요.",
                ),
                n,
            ));
        }
        if n.label.trim().is_empty()
            || n.pos
                .is_some_and(|(x, y)| x.unsigned_abs() > 50000 || y.unsigned_abs() > 50000)
        {
            out.push(node(
                issue(
                    "error",
                    "invalid_node",
                    n.line,
                    "노드명 또는 위치가 유효하지 않습니다.",
                    "이름과 position 값을 확인하세요.",
                ),
                n,
            ));
        }
        if n.group.as_deref().is_some_and(|id| !groups.contains(id)) {
            out.push(node(
                issue(
                    "error",
                    "unknown_group",
                    n.line,
                    "선언되지 않은 구역입니다.",
                    "group 또는 lane을 선언하고 in 대상 ID를 확인하세요.",
                ),
                n,
            ));
        }
    }
    let mut connected = UnionFind::<usize>::new(d.nodes.len());
    for (i, e) in d.edges.iter().enumerate() {
        if let (Some(&a), Some(&b)) = (ids.get(e.from.as_str()), ids.get(e.to.as_str())) {
            connected.union(a, b);
        } else {
            out.push(edge(
                issue(
                    "error",
                    "unknown_endpoint",
                    e.line,
                    "존재하지 않는 노드에 연결했습니다.",
                    "출발·도착 ID가 선언된 노드와 일치하는지 확인하세요.",
                ),
                d,
                i,
            ));
        }
    }
    let structurally_valid = out.is_empty();
    let components = connected.into_labeling();
    let count = components.iter().collect::<HashSet<_>>().len();
    let sources = d.nodes.iter().filter(|n| n.source.is_some()).count();
    let owners = d
        .nodes
        .iter()
        .filter(|n| n.owner.as_ref().is_some_and(|v| !v.trim().is_empty()))
        .count();
    let mut verified = 0;
    for n in &d.nodes {
        if let Some(index) = n.source {
            if let Some(lines) = lines {
                if let Some(text) = index.checked_sub(1).and_then(|row| lines.get(row)) {
                    if text.contains(&n.label) && time_matches(n, text) {
                        verified += 1;
                    } else {
                        out.push(node(
                            issue(
                                "error",
                                "source_mismatch",
                                n.line,
                                "인용한 원문 행에서 이름 또는 시간 값을 찾지 못했습니다.",
                                "이름과 시각·구간·단위가 있는 실제 행을 인용하세요.",
                            ),
                            n,
                        ));
                    }
                } else {
                    out.push(node(
                        issue(
                            "error",
                            "source_out_of_range",
                            n.line,
                            "인용 행이 원문 범위를 벗어났습니다.",
                            "추출 원문에서 1부터 시작하는 행 번호를 다시 확인하세요.",
                        ),
                        n,
                    ));
                }
            }
        } else if sources > 0 || lines.is_some() {
            out.push(node(
                issue(
                    "warning",
                    "missing_source",
                    n.line,
                    "원문 행이 지정되지 않았습니다.",
                    "근거가 있다면 source 노드ID 원문행을 지정하세요.",
                ),
                n,
            ));
        }
        if (owners > 0
            || n.properties
                .get("environment")
                .is_some_and(|v| v == "production"))
            && n.owner.as_ref().is_none_or(|s| s.trim().is_empty())
            && !matches!(
                n.kind.as_str(),
                "start" | "end" | "external" | "client" | "person"
            )
        {
            out.push(node(
                issue(
                    "recommendation",
                    "missing_owner",
                    n.line,
                    "담당 조직이 지정되지 않았습니다.",
                    "운영 담당자를 확인한 뒤 owner 지시문에 기록하세요.",
                ),
                n,
            ));
        }
    }
    let mut marks = (0, 0);
    if structurally_valid {
        if count > 1 && !matches!(d.kind, Kind::Timeline | Kind::Waterfall) {
            let mut seen = HashSet::new();
            for (n, group) in d.nodes.iter().zip(&components) {
                if seen.insert(group) && seen.len() > 1 {
                    out.push(node(issue("warning","disconnected",n.line,format!("‘{}’부터 별도의 연결망이 시작됩니다.",n.label),"관계 누락 여부를 확인하고 독립적인 처리라면 별도 페이지로 나눌 수 있습니다."),n));
                }
            }
        }
        semantics(d, &mut out);
        marks = composition(d, &mut out)?;
    }
    let count_level = |level: &str| out.iter().filter(|item| item["severity"] == level).count();
    let errors = count_level("error");
    let warnings = count_level("warning");
    let mut report = json!({
        "profile":profile,"passed":errors==0&&(profile=="standard"||warnings==0),
        "errors":errors,"warnings":warnings,"recommendations":count_level("recommendation"),
        "coverage":{"nodes":d.nodes.len(),"edges":d.edges.len(),"components":count,"owners":owners,
            "sources":sources,"verified":lines.map(|_|verified),"geometryChecked":structurally_valid,"bridges":marks.0,"junctions":marks.1},
        "diagnostics":out
    });
    let ports: Vec<_> = d
        .nodes
        .iter()
        .filter_map(|n| crate::review::output_ports(d, n))
        .collect();
    if !ports.is_empty() {
        report["outputPorts"] = json!(ports);
    }
    Ok(report)
}

fn time_matches(n: &Node, text: &str) -> bool {
    ["flow.at", "flow.unit"].iter().all(|key| {
        n.properties
            .get(*key)
            .is_none_or(|s| text.split_whitespace().any(|part| part == s))
    })
}

fn semantics(d: &Diagram, out: &mut Vec<Value>) {
    let warnings = check(d);
    let implicit_bounds = warnings.iter().any(|w| w.code == "missing_start")
        && warnings.iter().any(|w| w.code == "missing_end");
    let mut seen = HashSet::new();
    let mut duplicates = d
        .edges
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (!seen.insert((&e.from, &e.to, &e.label, &e.kind))).then_some(i));
    for w in warnings {
        let (level, fix) = match w.code {
            "cycle" => (
                "recommendation",
                "의도한 재시도인지와 반복에서 나갈 조건을 확인하세요.",
            ),
            "bypassed_prerequisite" | "unverified_prerequisite" => (
                "error",
                "require에 지정한 선행 단계를 우회하는 경로를 수정하세요.",
            ),
            "dead_end" if implicit_bounds => (
                "warning",
                "명시된 시작·종료가 없는 흐름입니다. 실제로 끝나는 지점인지 확인하세요.",
            ),
            "after_end" | "no_exit" | "unreachable" | "dead_end" => (
                "error",
                "시작 단계에서 해당 단계로 들어오는 경로와 종료로 이어지는 경로를 확인하세요.",
            ),
            "missing_end" | "missing_start" => (
                "warning",
                "시작과 종료가 있는 절차라면 start 또는 end로 표시하세요.",
            ),
            "branch" => ("warning", "각 분기의 조건을 서로 다르게 지정하세요."),
            "duplicate_label" => (
                "warning",
                "같은 이름이 서로 다른 대상을 가리키면 역할을 표시하세요.",
            ),
            "duplicate_edge" => (
                "warning",
                "두 연결이 같은 의미라면 중복을 지우고 다르다면 조건이나 종류를 구분하세요.",
            ),
            "missing_lane" => ("warning", "담당 조직 lane을 선언하고 in으로 연결하세요."),
            _ => ("warning", "해당 항목을 사용하는 연결을 확인하세요."),
        };
        let mut v = issue(level, w.code, w.line, w.message, fix);
        if w.code == "duplicate_edge" {
            if let Some(i) = duplicates.next() {
                v = edge(v, d, i)
            }
        } else if !matches!(w.code, "missing_start" | "missing_end")
            && let Some(n) = d.nodes.iter().find(|n| n.line == w.line)
        {
            v = node(v, n);
        }
        out.push(v)
    }
    if d.kind == Kind::Erd {
        schema(d, out)
    }
    for g in &d.groups {
        if !d.nodes.iter().any(|n| n.group.as_ref() == Some(&g.id)) {
            out.push(issue(
                "warning",
                "empty_group",
                1,
                format!("‘{}’ 구역이 비어 있습니다.", g.label),
                "소속 노드의 in 또는 들여쓰기를 확인하세요.",
            ));
        }
    }
    for (i, e) in d.edges.iter().enumerate() {
        if e.label.is_empty() && matches!(d.kind, Kind::Dataflow | Kind::Lifecycle) {
            out.push(edge(
                issue(
                    "recommendation",
                    "unnamed_relation",
                    e.line,
                    "연결 설명이 비어 있습니다.",
                    "전달할 데이터 또는 전이 조건을 연결에 적으세요.",
                ),
                d,
                i,
            ));
        }
    }
}

fn key(s: &str, k: &str) -> bool {
    s.split(',').any(|v| v.eq_ignore_ascii_case(k))
}
fn field_name(s: &str) -> Option<&str> {
    s.split_whitespace()
        .find(|t| !["pk", "fk", "uk"].iter().any(|name| key(t, name)))
}
fn schema(d: &Diagram, out: &mut Vec<Value>) {
    for n in &d.nodes {
        let mut fields = HashSet::new();
        if n.details.is_empty() {
            out.push(node(
                issue(
                    "warning",
                    "missing_fields",
                    n.line,
                    "테이블에 필드가 없습니다.",
                    "field에 실제 열과 자료형을 지정하세요.",
                ),
                n,
            ));
        }
        for f in &n.details {
            if let Some(name) = field_name(f)
                && !fields.insert(name)
            {
                out.push(node(
                    issue(
                        "error",
                        "duplicate_field",
                        n.line,
                        format!("열 ‘{name}’이 중복됩니다."),
                        "열 이름과 중복 정의를 확인하세요.",
                    ),
                    n,
                ));
            }
            let mut parts = f.split_whitespace();
            if parts.any(|t| key(t, "fk"))
                && let Some((table, col)) = parts.find_map(|v| v.split_once('.'))
                && !d.nodes.iter().any(|t| {
                    (t.id == table || t.label == table)
                        && t.details.iter().any(|s| field_name(s) == Some(col))
                })
            {
                out.push(node(
                    issue(
                        "error",
                        "unknown_foreign_key",
                        n.line,
                        format!("외래 키 대상 ‘{table}.{col}’을 찾지 못했습니다."),
                        "참조하는 테이블 ID와 필드 이름을 확인하세요.",
                    ),
                    n,
                ));
            }
        }
    }
}

type Point = (f64, f64);
#[derive(Clone, Copy)]
struct Rect {
    l: f64,
    t: f64,
    r: f64,
    b: f64,
}
impl Rect {
    fn center((x, y, w, h): (i32, i32, i32, i32)) -> Self {
        Self {
            l: (x - w) as f64,
            r: (x + w) as f64,
            t: (y - h) as f64,
            b: (y + h) as f64,
        }
    }
    fn enclosing(path: &[Point]) -> Self {
        let (x, y) = path[0];
        let mut bounds = Self {
            l: x,
            t: y,
            r: x,
            b: y,
        };
        for &(x, y) in path {
            bounds.l = bounds.l.min(x);
            bounds.r = bounds.r.max(x);
            bounds.t = bounds.t.min(y);
            bounds.b = bounds.b.max(y);
        }
        bounds
    }
    fn overlaps(self, b: Self) -> bool {
        self.l < b.r && self.r > b.l && self.t < b.b && self.b > b.t
    }
    fn contains(self, b: Self) -> bool {
        self.l <= b.l && self.t <= b.t && self.r >= b.r && self.b >= b.b
    }
    // Intersect the open x/y intervals. Tangency to an outside edge is OK.
    fn crossed(self, a: Point, b: Point) -> bool {
        let (mut enter, mut leave) = (0_f64, 1_f64);
        for (s, e, low, high) in [(a.0, b.0, self.l, self.r), (a.1, b.1, self.t, self.b)] {
            if s == e {
                if s <= low || s >= high {
                    return false;
                }
            } else {
                let x = (low - s) / (e - s);
                let y = (high - s) / (e - s);
                enter = enter.max(x.min(y));
                leave = leave.min(x.max(y));
            }
        }
        enter < leave
    }
}

fn related(a: &Edge, b: &Edge) -> bool {
    a.from == b.from || a.to == b.to || a.to == b.from || a.from == b.to
}
type Marks = HashSet<(i32, i32)>;

// A merge is intentional only if both edges reach the same node along
// identical final legs and a visible dot marks their exact confluence.
fn shared_tail(a: &[Point], b: &[Point], joins: &Marks) -> usize {
    if joins.is_empty() || a.last() != b.last() {
        return 0;
    }
    let mut count = 0;
    let mut contact = *a.last().unwrap();
    for (&p, &q) in a.iter().rev().skip(1).zip(b.iter().rev().skip(1)) {
        if p == q {
            contact = p;
            count += 1;
            continue;
        }
        // Either leg can begin partway along the other. Both must
        // approach the common bend from the same side on the same axis.
        let (u, v) = if p.0 == contact.0 && q.0 == contact.0 {
            (p.1 - contact.1, q.1 - contact.1)
        } else if p.1 == contact.1 && q.1 == contact.1 {
            (p.0 - contact.0, q.0 - contact.0)
        } else {
            break;
        };
        if u * v > 0. {
            contact = if u.abs() < v.abs() { p } else { q };
            count += 1;
        }
        break;
    }
    if joins.contains(&(contact.0 as i32, contact.1 as i32)) {
        count
    } else {
        0
    }
}

fn shared(a: &[Point], b: &[Point], common_port: bool, tail: usize) -> bool {
    let overlap =
        |x: f64, y: f64, p: f64, q: f64| x.max(y).min(p.max(q)) - x.min(y).max(p.min(q)) >= 8.;
    a.windows(2).rev().enumerate().any(|(i, s)| {
        let ((x, y), (u, v)) = (s[0], s[1]);
        (x == u || y == v)
            && b.windows(2).rev().enumerate().any(|(j, t)| {
                if i == j && i < tail {
                    return false;
                }
                // A hand-placed fork or join can share its first or last leg.
                if common_port
                    && ((s[0] == t[0] && s[0] == a[0] && t[0] == b[0])
                        || (s[1] == t[1] && s[1] == a[a.len() - 1] && t[1] == b[b.len() - 1]))
                {
                    return false;
                }
                let ((p, q), (r, h)) = (t[0], t[1]);
                (x == u && x == p && p == r && overlap(y, v, q, h))
                    || (y == v && y == q && q == h && overlap(x, u, p, r))
            })
    })
}

// Both segments must straddle the other. Exclude endpoint touches, tangents
// and collinear runs, which are measured separately by shared().
fn crossing(a: &[Point], b: &[Point], bridges: &Marks) -> bool {
    let side = |p: Point, q: Point, r: Point| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    a.windows(2).any(|s| {
        b.windows(2).any(|t| {
            let intersects = side(s[0], s[1], t[0]) * side(s[0], s[1], t[1]) < 0.
                && side(t[0], t[1], s[0]) * side(t[0], t[1], s[1]) < 0.;
            if !intersects || bridges.is_empty() {
                return intersects;
            }
            let (v, h) = if s[0].0 == s[1].0 { (s, t) } else { (t, s) };
            v[0].0 != v[1].0
                || h[0].1 != h[1].1
                || !bridges.contains(&(v[0].0 as i32, h[0].1 as i32))
        })
    })
}

// The native renderer uses one absolute command for each line or bend.
// Subdivide its quadratic elbows and cubic mind-map branches, not the chord.
fn route(s: &str) -> Option<Vec<Point>> {
    let mut segments = s
        .char_indices()
        .filter(|(_, c)| c.is_ascii_alphabetic())
        .peekable();
    let mut path = Vec::new();
    while let Some((i, cmd)) = segments.next() {
        let end = segments.peek().map_or(s.len(), |(i, _)| *i);
        let values = s[i + 1..end]
            .split_whitespace()
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        match (cmd, values.as_slice()) {
            ('M' | 'L', &[x, y]) => path.push((x, y)),
            ('H', &[x]) => path.push((x, path.last()?.1)),
            ('V', &[y]) => path.push((path.last()?.0, y)),
            ('Q' | 'C', points)
                if (cmd == 'Q' && points.len() == 4) || (cmd == 'C' && points.len() == 6) =>
            {
                let (x, y) = *path.last()?;
                let steps = if cmd == 'Q' { 8 } else { 32 };
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let u = 1. - t;
                    let eval = |s: f64, j: usize| {
                        if cmd == 'Q' {
                            u * u * s + 2. * u * t * points[j] + t * t * points[j + 2]
                        } else {
                            u * u * u * s
                                + 3. * u * u * t * points[j]
                                + 3. * u * t * t * points[j + 2]
                                + t * t * t * points[j + 4]
                        }
                    };
                    path.push((eval(x, 0), eval(y, 1)));
                }
            }
            _ => return None,
        }
    }
    (path.len() >= 2).then_some(path)
}
#[derive(Default)]
struct Paths {
    lines: Vec<Vec<Point>>,
    labels: Vec<Rect>,
    joins: Marks,
    bridges: Marks,
}
fn paths(svg: &str) -> Option<Paths> {
    let mut reader = Reader::from_str(svg);
    reader.config_mut().expand_empty_elements = true;
    let mut depth = 0;
    let mut paths = Paths::default();
    loop {
        match reader.read_event().ok()? {
            Event::Eof => return Some(paths),
            Event::Start(e) => {
                depth += 1;
                if depth != 2 {
                    continue;
                }
                let attr = |key: &str| {
                    e.try_get_attribute(key)
                        .ok()
                        .flatten()
                        .and_then(|a| String::from_utf8(a.value.into_owned()).ok())
                };
                let point = |s: String| {
                    let (x, y) = s.split_once(' ')?;
                    Some((x.parse().ok()?, y.parse().ok()?))
                };
                if e.name().as_ref() == b"circle"
                    && let Some(p) = attr("data-flow-join")
                {
                    paths.joins.insert(point(p)?);
                } else if e.name().as_ref() == b"g"
                    && let Some(p) = attr("data-flow-bridge")
                {
                    paths.bridges.insert(point(p)?);
                } else if e.name().as_ref() == b"path" && attr("fill").as_deref() == Some("none") {
                    paths.lines.push(route(&attr("d")?)?);
                } else if e.name().as_ref() == b"g"
                    && attr("data-id").is_none()
                    && let Some(b) = attr("data-flow-box")
                {
                    let mut parts = b.split_whitespace().map(str::parse::<f64>);
                    let l = parts.next()?.ok()?;
                    let t = parts.next()?.ok()?;
                    paths.labels.push(Rect {
                        l,
                        t,
                        r: l + parts.next()?.ok()?,
                        b: t + parts.next()?.ok()?,
                    });
                }
            }
            Event::End(_) => depth -= 1,
            _ => (),
        }
    }
}

fn composition(d: &Diagram, out: &mut Vec<Value>) -> Result<(usize, usize), String> {
    let boxes: Vec<_> = render::geometry(d).into_iter().map(Rect::center).collect();
    let panels: Vec<_> = if d.groups.is_empty() {
        vec![]
    } else {
        render::group_geometry(d)
            .into_iter()
            .map(Rect::center)
            .collect()
    };
    for (i, (&a, n)) in boxes.iter().zip(&d.nodes).enumerate() {
        if let Some(group) = n.group.as_ref()
            && let Some(j) = d.groups.iter().position(|g| g.id == *group)
            && !panels.get(j).is_some_and(|b| b.contains(a))
        {
            out.push(node(
                issue(
                    "error",
                    "outside_group",
                    n.line,
                    format!("‘{}’이 소속 구역 경계를 벗어났습니다.", n.label),
                    "해당 노드의 position을 지우거나 소속 구역 안으로 옮기세요.",
                ),
                n,
            ));
        }
        if let Some(j) = boxes[..i].iter().position(|b| a.overlaps(*b)) {
            let other = &d.nodes[j];
            let mut v = node(
                issue(
                    "error",
                    "node_overlap",
                    n.line,
                    format!("‘{}’와 ‘{}’의 영역이 겹칩니다.", other.label, n.label),
                    "두 노드의 position을 확인하고 위치를 분리하세요.",
                ),
                n,
            );
            v["relatedNode"] = json!(other.id);
            out.push(v)
        }
    }
    if matches!(d.kind, Kind::Timeline | Kind::Waterfall) || d.edges.is_empty() {
        return Ok((0, 0));
    }
    let layout = paths(&render(d)).ok_or("SVG에서 연결선과 문구의 위치를 읽지 못했습니다.")?;
    let labels: Vec<_> = d
        .edges
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (!e.label.is_empty()).then_some(i))
        .collect();
    if layout.lines.len() != d.edges.len() || layout.labels.len() != labels.len() {
        return Err("실제 SVG와 연결 또는 문구의 개수가 달라 안전하게 대조할 수 없습니다.".into());
    }
    let decisions = d.kind == Kind::Flow
        && d.direction == "down"
        && d.nodes.iter().any(|n| n.kind == "decision");
    let manual = decisions && d.nodes.iter().all(|n| n.pos.is_some());
    let mut bounds = Vec::new();
    for (i, (path, e)) in layout.lines.iter().zip(&d.edges).enumerate() {
        for (&b, n) in boxes.iter().zip(&d.nodes) {
            if decisions
                && n.kind == "decision"
                && n.shape.is_none()
                && (e.from == n.id || e.to == n.id)
            {
                let (x, y) = ((b.l + b.r) / 2., (b.t + b.b) / 2.);
                let ports = [(x, b.t), (b.r, y), (x, b.b), (b.l, y)];
                if (e.from == n.id && !ports.contains(&path[0]))
                    || (e.to == n.id && !ports.contains(&path[path.len() - 1]))
                {
                    out.push(node(
                        edge(
                            issue(
                                "error",
                                "off_vertex",
                                e.line,
                                format!(
                                    "‘{}’의 연결선 끝점이 마름모 꼭짓점에서 벗어났습니다.",
                                    n.label
                                ),
                                "수동 위치를 확인하고 자동 배치로 복원하세요.",
                            ),
                            d,
                            i,
                        ),
                        n,
                    ));
                }
            }
            if e.from != n.id && e.to != n.id && path.windows(2).any(|s| b.crossed(s[0], s[1])) {
                out.push(node(
                    edge(
                        issue(
                            "error",
                            "edge_through_node",
                            e.line,
                            format!("{} → {} 선이 ‘{}’ 영역을 지납니다.", e.from, e.to, n.label),
                            "경로 사이에 놓인 노드를 옮기거나 진행 방향을 변경하세요.",
                        ),
                        d,
                        i,
                    ),
                    n,
                ));
                break;
            }
        }
        if decisions {
            let area = Rect::enclosing(path);
            if let Some(j) = bounds.iter().enumerate().position(|(j, &other)| {
                area.overlaps(other) && crossing(path, &layout.lines[j], &layout.bridges)
            }) {
                let mut v = edge(
                    issue(
                        "warning",
                        "edge_crossing",
                        e.line,
                        format!(
                            "{} → {} 선이 {} → {} 선과 교차합니다.",
                            e.from, e.to, d.edges[j].from, d.edges[j].to
                        ),
                        "분기와 복귀 경로가 서로 지나지 않도록 단계 위치를 조정하세요.",
                    ),
                    d,
                    i,
                );
                v["relatedEdge"] = json!(j);
                out.push(v);
            }
            bounds.push(area);
        }
        if let Some(j) = layout.lines[..i].iter().enumerate().find_map(|(j, p)| {
            let other = &d.edges[j];
            let common_port = manual && (e.from == other.from || e.to == other.to);
            let tail = if e.to == other.to {
                shared_tail(path, p, &layout.joins)
            } else {
                0
            };
            ((decisions || !related(e, other)) && shared(path, p, common_port, tail)).then_some(j)
        }) {
            let mut v = edge(
                issue(
                    "warning",
                    "shared_corridor",
                    e.line,
                    "두 연결선이 같은 직선 위에서 8px 이상 겹칩니다.",
                    "끝점을 분리하거나 진행 방향을 변경하세요.",
                ),
                d,
                i,
            );
            v["relatedEdge"] = json!(j);
            out.push(v);
        }
    }
    for (k, (&b, &i)) in layout.labels.iter().zip(&labels).enumerate() {
        let line = d.edges[i].line;
        if let Some(j) = boxes.iter().position(|n| n.overlaps(b)) {
            out.push(node(
                edge(
                    issue(
                        "warning",
                        "label_on_node",
                        line,
                        format!("연결 문구가 ‘{}’와 겹칩니다.", d.nodes[j].label),
                        "문구를 줄이거나 노드 간격을 넓히세요.",
                    ),
                    d,
                    i,
                ),
                &d.nodes[j],
            ));
        }
        if let Some(j) = layout.labels[..k].iter().position(|v| b.overlaps(*v)) {
            let mut v = edge(
                issue(
                    "warning",
                    "label_overlap",
                    line,
                    "두 연결 문구가 겹칩니다.",
                    "연결 문구를 줄이거나 상대 노드 위치를 조정하세요.",
                ),
                d,
                i,
            );
            v["relatedEdge"] = json!(labels[j]);
            out.push(v);
        }
        if let Some(j) = layout.lines.iter().enumerate().find_map(|(j, p)| {
            (!related(&d.edges[i], &d.edges[j]) && p.windows(2).any(|s| b.crossed(s[0], s[1])))
                .then_some(j)
        }) {
            let mut v = edge(
                issue(
                    "warning",
                    "edge_through_label",
                    line,
                    "연결 문구를 별개 경로가 지납니다.",
                    "문구와 교차하는 선의 두 끝점 위치를 조정하세요.",
                ),
                d,
                i,
            );
            v["relatedEdge"] = json!(j);
            out.push(v)
        }
    }
    Ok((layout.bridges.len(), layout.joins.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_marked_common_suffix_may_share_a_horizontal_leg() {
        let a = [(10., 0.), (10., 20.), (60., 20.), (60., 80.)];
        let b = [(30., 50.), (30., 20.), (60., 20.), (60., 80.)];
        let joins = Marks::from([(30, 20)]);
        for (x, y) in [(&a, &b), (&b, &a)] {
            let tail = shared_tail(x, y, &joins);
            assert_eq!(tail, 2);
            assert!(!shared(x, y, false, tail));
            for marks in [Marks::new(), Marks::from([(10, 20)])] {
                assert!(shared(x, y, false, shared_tail(x, y, &marks)));
            }
        }
        let other = [(90., 20.), (60., 20.), (60., 80.)];
        assert_eq!(
            shared_tail(&a, &other, &Marks::from([(10, 20), (90, 20)])),
            0
        );
        let different = [(30., 20.), (60., 20.), (60., 100.)];
        assert_eq!(shared_tail(&a, &different, &joins), 0);
        assert!(shared(&a, &different, false, 0));
    }
}
