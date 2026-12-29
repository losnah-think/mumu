use crate::{Diagram, Kind};
use petgraph::{
    Graph,
    algo::kosaraju_scc,
    visit::{Dfs, Reversed},
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Serialize)]
pub struct Warning {
    pub code: &'static str,
    pub line: usize,
    pub message: String,
}

// A port may be disconnected or feed several destinations. Keep the source
// edges intact: these logical outputs are a projection for review and display.
#[derive(Serialize)]
pub(crate) struct OutputPorts<'a> {
    node: &'a str,
    line: usize,
    ports: Vec<Port<'a>>,
    pub summary: String,
}

#[derive(Serialize)]
struct Port<'a> {
    name: String,
    targets: Vec<&'a str>,
}

pub(crate) fn output_ports<'a>(d: &'a Diagram, n: &'a crate::Node) -> Option<OutputPorts<'a>> {
    if d.kind != Kind::Flow || n.kind != "decision" {
        return None;
    }
    let out: Vec<_> = d.edges.iter().filter(|e| e.from == n.id).collect();
    // A number prefix is a display ordinal. A title, filename or node ID
    // cannot establish the type of a decision.
    let label = n.label.trim();
    let kind = label
        .split_once(char::is_whitespace)
        .filter(|(prefix, _)| prefix.parse::<u32>().is_ok())
        .map_or(label, |(_, s)| s.trim());
    let boolean = kind.eq_ignore_ascii_case("if");
    let switch = kind.eq_ignore_ascii_case("switch");
    if out.is_empty() || out.iter().any(|e| e.kind != "normal") {
        return None;
    }
    let count = out.len();
    let mut groups = std::collections::BTreeMap::<u32, Vec<&str>>::new();
    if boolean {
        groups.insert(0, vec![]);
        groups.insert(1, vec![]);
    }
    for edge in out {
        let guard = edge.label.trim();
        let key = if boolean {
            match guard {
                "true" => 0,
                "false" => 1,
                _ => return None,
            }
        } else if switch && ((count == 1 && guard.is_empty()) || guard == "fan 0") {
            0
        } else {
            let index = guard.strip_prefix("out ")?;
            let k = index.parse::<u32>().ok()?;
            if index != k.to_string() {
                return None;
            }
            k
        };
        let targets = groups.entry(key).or_default();
        if targets.contains(&edge.to.as_str()) {
            return None;
        }
        targets.push(&edge.to);
    }
    if !switch && groups.len() < 2 {
        return None;
    }
    let single = switch && groups.len() == 1;
    let mut notes = vec![];
    let mut ports = vec![];
    for (key, targets) in groups {
        let name = if boolean {
            if key == 0 {
                "true".into()
            } else {
                "false".into()
            }
        } else {
            format!("out {key}")
        };
        match targets.len() {
            0 => notes.push(format!("{name} 미연결")),
            1 if single => notes.push("연결 출력 1개".into()),
            1 => (),
            count => notes.push(format!("{name} ×{count}")),
        }
        ports.push(Port { name, targets });
    }
    if notes.is_empty() {
        return None;
    }
    let summary = if notes.len() == 1 {
        notes.pop().unwrap()
    } else if boolean {
        ports
            .iter()
            .map(|p| {
                format!(
                    "{} ×{}",
                    if p.name == "true" { "T" } else { "F" },
                    p.targets.len()
                )
            })
            .collect::<Vec<_>>()
            .join(" · ")
    } else {
        format!("출력 {}개 분배", notes.len())
    };
    Some(OutputPorts {
        node: &n.id,
        line: n.line,
        ports,
        summary,
    })
}

pub fn check(d: &Diagram) -> Vec<Warning> {
    if let Some(view) = &d.view {
        return view.warnings();
    }
    let mut warnings = vec![];
    let mut warn = |code, line, message| {
        warnings.push(Warning {
            code,
            line,
            message,
        })
    };
    let mut labels = HashSet::new();
    let mut graph = Graph::<usize, ()>::new();
    let mut idx = HashMap::new();
    let mut starts = vec![];
    let mut ends = vec![];
    for (i, n) in d.nodes.iter().enumerate() {
        let index = graph.add_node(i);
        idx.insert(n.id.as_str(), index);
        match n.kind.as_str() {
            "start" => starts.push(index),
            "end" => ends.push(index),
            "success" | "failure" | "neutral" | "external"
                if d.kind == Kind::Lifecycle && !d.edges.iter().any(|e| e.from == n.id) =>
            {
                ends.push(index)
            }
            _ => {}
        }
        if d.kind == Kind::Swimlane
            && !d
                .groups
                .iter()
                .any(|g| g.kind == "lane" && Some(&g.id) == n.group.as_ref())
        {
            warn(
                "missing_lane",
                n.line,
                format!("‘{}’의 담당 레인을 지정하세요.", n.label),
            );
        }
        if d.kind == Kind::Dataflow && !d.edges.iter().any(|e| e.from == n.id || e.to == n.id) {
            warn(
                "isolated_data",
                n.line,
                format!("‘{}’로 들어오거나 나가는 데이터가 없습니다.", n.label),
            );
        }
        if !matches!(d.kind, Kind::Tree | Kind::Timeline | Kind::Waterfall)
            && !labels.insert(n.label.trim().to_lowercase())
        {
            warn(
                "duplicate_label",
                n.line,
                format!("‘{}’ 이름이 반복됩니다. 같은 업무인지 확인하세요.", n.label),
            );
        }
    }
    let mut seen = HashSet::new();
    let process_edge =
        |relation: &str| d.kind != Kind::Bpmn || !matches!(relation, "message" | "association");
    for e in &d.edges {
        if d.kind != Kind::Sequence && !seen.insert((&e.from, &e.to, &e.label, &e.kind)) {
            warn(
                "duplicate_edge",
                e.line,
                format!("{} → {} 연결이 중복되었습니다.", e.from, e.to),
            );
        }
        if process_edge(&e.kind) {
            graph.add_edge(idx[e.from.as_str()], idx[e.to.as_str()], ());
        }
    }
    if !matches!(
        d.kind,
        Kind::Flow | Kind::Swimlane | Kind::Bpmn | Kind::Lifecycle
    ) {
        if d.kind == Kind::Sequence {
            for n in &d.nodes {
                if !d.edges.iter().any(|e| e.from == n.id || e.to == n.id) {
                    warn(
                        "unused_actor",
                        n.line,
                        format!("‘{}’의 메시지가 없습니다.", n.label),
                    );
                }
            }
        }
        return warnings;
    }
    if starts.is_empty() {
        warn("missing_start", 1, "시작 지점이 없습니다.".into());
    }
    if ends.is_empty() {
        warn("missing_end", 1, "종료 지점이 없습니다.".into());
    }
    let mut forward = Dfs::empty(&graph);
    forward.stack = starts.clone();
    let mut reachable = HashSet::new();
    while let Some(i) = forward.next(&graph) {
        reachable.insert(i);
    }
    // A required step must be on every path from an entry to the target.
    // Compute reachability once per distinct prerequisite, including cycles.
    let mut bypasses = HashMap::new();
    for n in &d.nodes {
        for (_, prior) in n
            .properties
            .iter()
            .filter(|(k, _)| k.starts_with("flow.after."))
        {
            let Some(&required) = idx.get(prior.as_str()) else {
                continue;
            };
            let without = bypasses.entry(required).or_insert_with(|| {
                let mut todo = starts.clone();
                let mut seen = HashSet::new();
                while let Some(i) = todo.pop() {
                    if i != required && seen.insert(i) {
                        todo.extend(graph.neighbors(i));
                    }
                }
                seen
            });
            let target = idx[n.id.as_str()];
            if !reachable.contains(&target) {
                warn(
                    "unverified_prerequisite",
                    n.line,
                    format!(
                        "‘{}’까지 도달할 수 없어 필수 선행 단계를 검증할 수 없습니다.",
                        n.label
                    ),
                );
            } else if without.contains(&target) {
                warn(
                    "bypassed_prerequisite",
                    n.line,
                    format!(
                        "‘{}’을 거치지 않고 ‘{}’에 도달하는 경로가 있습니다.",
                        d.nodes[graph[required]].label, n.label
                    ),
                );
            }
        }
    }
    let mut backward = Dfs::empty(&graph);
    backward.stack = ends.clone();
    let mut can_finish = HashSet::new();
    while let Some(i) = backward.next(Reversed(&graph)) {
        can_finish.insert(i);
    }
    for n in &d.nodes {
        if d.kind == Kind::Bpmn && matches!(n.kind.as_str(), "data" | "annotation") {
            continue;
        }
        let i = idx[n.id.as_str()];
        let out = d
            .edges
            .iter()
            .filter(|e| e.from == n.id && process_edge(&e.kind))
            .collect::<Vec<_>>();
        if !starts.is_empty() && !reachable.contains(&i) {
            warn(
                "unreachable",
                n.line,
                format!("시작점에서 ‘{}’로 갈 수 없습니다.", n.label),
            );
        }
        if n.kind == "end" && !out.is_empty() {
            warn(
                "after_end",
                n.line,
                format!("종료점 ‘{}’ 뒤에 연결이 있습니다.", n.label),
            );
        } else if !ends.contains(&i) && out.is_empty() {
            warn(
                "dead_end",
                n.line,
                format!("‘{}’ 다음 단계가 없습니다.", n.label),
            );
        } else if !ends.is_empty() && !can_finish.contains(&i) {
            warn(
                "no_exit",
                n.line,
                format!("‘{}’에서 종료점까지 경로가 없습니다.", n.label),
            );
        }
        let merge = d.kind == Kind::Bpmn
            && out.len() == 1
            && d.edges
                .iter()
                .filter(|e| e.to == n.id && process_edge(&e.kind))
                .count()
                > 1;
        if matches!(n.kind.as_str(), "decision" | "gateway" | "inclusive") && !merge {
            // Validate logical outputs. Each output can feed several edges;
            // a single connected switch output is a relay, not a second choice.
            let outputs = output_ports(d, n);
            let (count, conditions, defaults) = match &outputs {
                Some(outputs) => (
                    outputs.ports.len(),
                    outputs
                        .ports
                        .iter()
                        .map(|p| p.name.as_str())
                        .collect::<HashSet<_>>(),
                    0,
                ),
                None => (
                    out.len(),
                    out.iter()
                        .filter(|e| e.kind != "default")
                        .map(|e| e.label.trim())
                        .collect(),
                    out.iter().filter(|e| e.kind == "default").count(),
                ),
            };
            let relay = outputs.is_some() && count == 1;
            if (!relay && count < 2)
                || conditions.contains("")
                || defaults > 1
                || conditions.len() + defaults != count
            {
                warn(
                    "branch",
                    n.line,
                    format!(
                        "‘{}’의 각 분기에 서로 다른 조건을 두 개 이상 지정하세요.",
                        n.label
                    ),
                );
            }
        }
    }
    if d.kind == Kind::Lifecycle {
        // State machines intentionally revisit prior states. no_exit still
        // detects components from which a terminal state cannot be reached.
        warnings.sort_by_key(|w| w.line);
        return warnings;
    }
    for mut group in kosaraju_scc(&graph) {
        if group.len() > 1 || graph.contains_edge(group[0], group[0]) {
            group.sort_unstable();
            let names = group
                .iter()
                .map(|i| d.nodes[graph[*i]].label.as_str())
                .collect::<Vec<_>>();
            warn(
                "cycle",
                d.nodes[graph[group[0]]].line,
                format!(
                    "순환 구간({})이 의도한 반복인지 확인하세요.",
                    names.join(", ")
                ),
            );
        }
    }
    warnings.sort_by_key(|w| w.line);
    warnings
}

pub fn compare(a: &Diagram, b: &Diagram) -> Vec<String> {
    let mut changes = vec![];
    match (&a.view, &b.view) {
        (Some(old), Some(new)) if old.source() != new.source() => {
            crate::source::append_source_diff(&mut changes, old.source(), new.source())
        }
        (None, Some(_)) | (Some(_), None) => changes.push("구조 문법 전환".into()),
        _ => {}
    }
    if a.kind != b.kind {
        changes.push("다이어그램 유형 변경".into());
    }
    if a.title != b.title {
        changes.push(format!("제목 변경 · {} → {}", a.title, b.title));
    }
    if a.direction != b.direction {
        changes.push(format!("방향 변경 · {} → {}", a.direction, b.direction));
    }
    if a.theme != b.theme {
        changes.push(format!("테마 변경 · {} → {}", a.theme, b.theme));
    }
    if a.isometric != b.isometric {
        let view = |d: &Diagram| if d.isometric { "2.5D" } else { "2D" };
        changes.push(format!("보기 변경 · {} → {}", view(a), view(b)));
    }
    if a.groups != b.groups {
        changes.push("그룹 또는 레인 구성 변경".to_string());
    }
    for n in &a.nodes {
        match b.nodes.iter().find(|m| m.id == n.id) {
            None => changes.push(format!("노드 삭제 · {} ({})", n.label, n.id)),
            Some(m) => {
                if n.kind != m.kind || n.label != m.label {
                    changes.push(format!(
                        "노드 변경 · {} · {} ({}) → {} ({})",
                        n.id, n.label, n.kind, m.label, m.kind
                    ));
                }
                if n.source != m.source {
                    changes.push(format!("근거 변경 · {}", n.id));
                }
                if n.pos != m.pos {
                    changes.push(format!("위치 변경 · {}", n.id));
                }
                for (name, changed) in [
                    ("소속", n.group != m.group),
                    (
                        "시간",
                        ["flow.at", "flow.unit", "flow.evidence"]
                            .iter()
                            .any(|&key| n.properties.get(key) != m.properties.get(key)),
                    ),
                    ("세부 항목", n.details != m.details),
                    ("도형", n.shape != m.shape),
                    ("담당자", n.owner != m.owner),
                    ("노드 색상", n.palette() != m.palette()),
                    ("아이콘", n.icon() != m.icon()),
                    (
                        "필수 선행 단계",
                        !n.properties
                            .iter()
                            .filter(|(k, _)| k.starts_with("flow.after."))
                            .eq(m
                                .properties
                                .iter()
                                .filter(|(k, _)| k.starts_with("flow.after."))),
                    ),
                    (
                        "속성",
                        !n.properties
                            .iter()
                            .filter(|(k, _)| !k.starts_with("flow."))
                            .eq(m.properties.iter().filter(|(k, _)| !k.starts_with("flow."))),
                    ),
                ] {
                    if changed {
                        changes.push(format!("{name} 변경 · {}", n.id));
                    }
                }
            }
        }
    }
    for n in &b.nodes {
        if !a.nodes.iter().any(|m| m.id == n.id) {
            changes.push(format!("노드 추가 · {} ({})", n.label, n.id));
        }
    }
    let mut unmatched: Vec<_> = b.edges.iter().collect();
    let mut removed = vec![];
    for e in &a.edges {
        if let Some(i) = unmatched.iter().position(|m| {
            e.from == m.from && e.to == m.to && e.label == m.label && e.kind == m.kind
        }) {
            unmatched.remove(i);
        } else {
            removed.push(e);
        }
    }
    if a.kind == Kind::Sequence
        && removed.is_empty()
        && unmatched.is_empty()
        && a.edges.iter().zip(&b.edges).any(|(x, y)| {
            x.from != y.from || x.to != y.to || x.label != y.label || x.kind != y.kind
        })
    {
        changes.push("메시지 순서 변경".into());
    }
    for e in removed {
        if let Some(i) = unmatched
            .iter()
            .position(|m| e.from == m.from && e.to == m.to)
        {
            let m = unmatched.remove(i);
            if e.kind != m.kind {
                changes.push(format!(
                    "관계 변경 · {} → {} · {} → {}",
                    e.from, e.to, e.kind, m.kind
                ));
            }
            if e.label != m.label {
                let name = match a.kind {
                    Kind::Sequence => "메시지",
                    Kind::Lifecycle => "전이 조건",
                    Kind::Bpmn | Kind::Flow | Kind::Swimlane => "조건",
                    _ => "연결 설명",
                };
                changes.push(format!(
                    "{name} 변경 · {} → {} · ‘{}’ → ‘{}’",
                    e.from, e.to, e.label, m.label
                ));
            }
        } else {
            changes.push(format!("연결 삭제 · {} → {} {}", e.from, e.to, e.label));
        }
    }
    for e in unmatched {
        changes.push(format!("연결 추가 · {} → {} {}", e.from, e.to, e.label));
    }
    changes
}
