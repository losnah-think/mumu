//! Editable Archify drafts from the Flow graph. Coordinates are regenerated.
//! Preserve the source for styling, evidence, custom properties and exact roles.
use crate::{Diagram, Kind, Node};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};

fn component(kind: &str) -> &str {
    match kind {
        "frontend" | "client" | "input" | "output" | "io" | "user" => "frontend",
        "database" | "storage" | "cache" | "nas" => "database",
        "cloud" | "function" => "cloud",
        "security" | "firewall" | "gateway" | "decision" => "security",
        "messagebus" | "queue" | "stream" | "message" => "messagebus",
        "external" | "actor" | "person" => "external",
        _ => "backend",
    }
}

// Use an authored path, preferring a reachable success state. Never add transitions.
fn main_path(d: &Diagram) -> Vec<&str> {
    let Some(start) = d
        .nodes
        .iter()
        .find(|n| n.kind == "start")
        .or(d.nodes.first())
    else {
        return vec![];
    };
    let mut parents = HashMap::from([(start.id.as_str(), None)]);
    let mut queue = VecDeque::from([start.id.as_str()]);
    let mut last = start.id.as_str();
    while let Some(id) = queue.pop_front() {
        last = id;
        if d.nodes.iter().any(|n| n.id == id && n.kind == "success") {
            break;
        }
        for e in d.edges.iter().filter(|e| e.from == id) {
            if !parents.contains_key(e.to.as_str()) {
                parents.insert(e.to.as_str(), Some(id));
                queue.push_back(&e.to);
            }
        }
    }
    let mut route = vec![last];
    while let Some(prev) = parents[last] {
        route.push(prev);
        last = prev
    }
    route.reverse();
    route
}

fn members(node: &Node, item: &mut Value, erd: bool) {
    let mut attrs = Vec::new();
    let mut methods = Vec::new();
    for line in &node.details {
        let (head, ty) = line.split_once(" : ").unwrap_or((line, ""));
        let (name, visibility) = match head.split_once(' ') {
            Some(("+", name)) => (name, "public"),
            Some(("-", name)) => (name, "private"),
            Some(("#", name)) => (name, "protected"),
            _ => (head, ""),
        };
        let mut field = json!({"name":name});
        if !erd && !visibility.is_empty() {
            field["visibility"] = json!(visibility)
        }
        if !erd && let Some((name, args)) = name.strip_suffix(')').and_then(|x| x.split_once('(')) {
            field["name"] = json!(name);
            field["parameters"] = json!(args);
            if !ty.is_empty() {
                field["returns"] = json!(ty)
            }
            methods.push(field);
        } else {
            if !ty.is_empty() {
                field["type"] = json!(ty)
            }
            // A plain FK does not name its target. Keep the literal prefix
            // rather than guessing a referenced column from the graph.
            if erd
                && let Some((key, name)) = head.split_once(' ')
                && matches!(key, "PK" | "UK")
            {
                field["name"] = json!(name);
                field["key"] = json!(key.to_ascii_lowercase());
            }
            attrs.push(field);
        }
    }
    if !attrs.is_empty() {
        item["attributes"] = json!(attrs)
    }
    if !methods.is_empty() {
        item["methods"] = json!(methods)
    }
}

pub fn export(d: &Diagram) -> Result<String, String> {
    if d.view.is_some() {
        return Err("구조 문법의 Archify 직접 변환 미지원 · Flow 파일 보존 필요".into());
    }
    use Kind::*;
    let first = d.nodes.first().ok_or("내보낼 항목이 없습니다.")?;
    let (kind, node_key, edge_key) = match d.kind {
        Flow | Swimlane | Bpmn => ("workflow", "nodes", "edges"),
        Tree | Mindmap => ("tree", "nodes", ""),
        Sequence => ("sequence", "participants", "messages"),
        Dataflow => ("dataflow", "nodes", "flows"),
        Lifecycle => ("lifecycle", "states", "transitions"),
        Class => ("class", "types", "relationships"),
        Erd => ("erd", "entities", "relationships"),
        Timeline => ("timeline", "events", ""),
        Waterfall => ("waterfall", "spans", ""),
        _ => ("architecture", "components", "connections"),
    };
    let mut doc = json!({"schema_version":1,"diagram_type":kind,"meta":{"title":d.title,"output":"diagram.html"}});
    // Encode unsupported identifiers deterministically, also reserving the prefix.
    let ids: HashMap<_, _> = d
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let key = n.properties.get("archify_id").unwrap_or(&n.id);
            let value = if !key.starts_with("fi_")
                && key.starts_with(|c: char| c.is_ascii_alphabetic())
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            {
                key.clone()
            } else if key.len() > 96 {
                format!("fi_n{i}")
            } else {
                use std::fmt::Write;
                let mut encoded = String::from("fi_");
                for b in key.as_bytes() {
                    write!(encoded, "{b:02x}").unwrap();
                }
                encoded
            };
            (n.id.as_str(), value)
        })
        .collect();
    if ids.values().collect::<std::collections::HashSet<_>>().len() != d.nodes.len() {
        return Err("내보내기 ID가 중복됩니다.".into());
    }
    let id = |key: &str| ids.get(key).ok_or_else(|| format!("없는 항목 · {key}"));
    let mut bands: Vec<Value> = d
        .groups
        .iter()
        .enumerate()
        .map(|(i, g)| json!({"id":format!("fi_lane{i}"),"label":g.label}))
        .collect();
    let mut counts = HashMap::<usize, usize>::new();
    let mut extra_lanes = HashMap::new();
    let mut rows = vec![];
    let mut links = vec![];
    match kind {
        "architecture" => doc["layout"] = json!({"mode":"auto"}),
        // Let the renderer align shared ports and avoid tiny doglegs at joins.
        "dataflow" => doc["meta"]["quality_profile"] = json!("showcase"),
        "workflow" => doc["schema_version"] = json!(2),
        "lifecycle" => {
            doc["schema_version"] = json!(3);
            let path = main_path(d);
            if path.len() < 2 {
                return Err("상태 다이어그램에 첫 상태에서 이어지는 전이가 필요합니다.".into());
            }
            doc["mainPath"] = json!(path.iter().map(|&s| id(s)).collect::<Result<Vec<_>, _>>()?);
        }
        "class" | "erd" => doc["layout"] = json!({"mode":"grid"}),
        "timeline" | "waterfall" => {
            doc["meta"]["evidence"] = json!(
                first
                    .properties
                    .get("flow.evidence")
                    .ok_or("시간 근거가 없습니다.")?
            );
            if d.kind == Waterfall {
                doc["meta"]["unit"] = json!(
                    first
                        .properties
                        .get("flow.unit")
                        .ok_or("시간 단위가 없습니다.")?
                )
            }
        }
        _ => {}
    }
    for (i, n) in d.nodes.iter().enumerate() {
        let mut node = json!({"id":id(&n.id)?,"label":n.label});
        let band = d
            .groups
            .iter()
            .position(|g| Some(&g.id) == n.group.as_ref());
        let prop = |k: &str| {
            n.properties
                .get(k)
                .ok_or_else(|| format!("{}행 · {k} 값이 필요합니다.", n.line))
        };
        match kind {
            "tree" | "waterfall" => {
                if d.kind == Waterfall {
                    let start = prop("flow.start")?
                        .parse::<f64>()
                        .map_err(|_| "시작 시간 오류")?;
                    let end = prop("flow.end")?
                        .parse::<f64>()
                        .map_err(|_| "종료 시간 오류")?;
                    node = json!({"id":id(&n.id)?,"name":n.label,"start":start,"end":end});
                    if n.kind != "span" {
                        node["status"] = json!(n.kind)
                    }
                }
                if let Some(e) = d.edges.iter().find(|e| e.to == n.id) {
                    node["parent"] = json!(id(&e.from)?)
                }
            }
            "timeline" => {
                let at = prop("flow.at")?;
                if !at.contains('T') {
                    return Err(format!(
                        "{}행 · Archify 타임라인에는 날짜와 UTC 오프셋을 포함한 ISO 8601 시각이 필요합니다.",
                        n.line
                    ));
                }
                node = json!({"id":id(&n.id)?,"title":n.label,"at":at,"kind":n.kind});
                if let Some(b) = band {
                    node["lane"] = bands[b]["id"].clone()
                }
            }
            "lifecycle" => {
                node["type"] = json!(match n.kind.as_str() {
                    "end" => "neutral",
                    "state" => "active",
                    t => t,
                })
            }
            "class" | "erd" => {
                node["col"] = json!(i % 3);
                node["row"] = json!(i / 3);
                if d.kind == Class {
                    node["kind"] = json!(n.kind)
                }
                members(n, &mut node, d.kind == Erd);
            }
            "workflow" => {
                let b = band.unwrap_or(d.groups.len());
                let index = counts.entry(b).or_default();
                // Workflow v2 supports columns 0..5. Continue long lanes
                // on a fresh row while keeping the source lane label.
                let lane = if b < d.groups.len() && *index < 6 {
                    b
                } else {
                    *extra_lanes.entry((b,*index/6)).or_insert_with(|| {
                        let lane=bands.len();
                        let label=d.groups.get(b).map_or("단계",|g|g.label.as_str());
                        bands.push(json!({"id":format!("fi_lane{lane}"),"label":format!("{label} {}",*index/6+1)}));
                        lane
                    })
                };
                node["lane"] = bands[lane]["id"].clone();
                node["col"] = json!(*index % 6);
                *index += 1;
                node["type"] = json!(component(&n.kind));
            }
            "dataflow" => {
                let stage = band.unwrap_or(i);
                node["stage"] = json!(stage);
                let count = counts.entry(stage).or_default();
                node["row"] = json!(*count);
                *count += 1;
                node["type"] = json!(component(&n.kind));
            }
            _ => node["type"] = json!(component(&n.kind)),
        }
        rows.push(node)
    }
    if d.kind == Flow && d.groups.is_empty() {
        // Keep outgoing steps together so a return rail does not share the
        // next forward hop. Only change columns within each automatic row.
        let order: HashMap<_, _> = d
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (&n.id, i))
            .collect();
        let mut returns = vec![None; d.nodes.len()];
        for edge in &d.edges {
            let (&from, &to) = order
                .get(&edge.from)
                .zip(order.get(&edge.to))
                .ok_or("연결 대상이 없습니다.")?;
            *returns[from].get_or_insert(true) &= to < from;
        }
        for (lane, flags) in rows.chunks_mut(6).zip(returns.chunks(6)) {
            let mut forward = 0;
            let mut back = flags.iter().filter(|f| **f != Some(true)).count();
            for (row, flag) in lane.iter_mut().zip(flags) {
                let col = if *flag == Some(true) {
                    &mut back
                } else {
                    &mut forward
                };
                row["col"] = json!(*col);
                *col += 1;
            }
        }
    }
    if kind == "workflow" || kind == "timeline" && !bands.is_empty() {
        doc["lanes"] = json!(bands)
    }
    if d.kind == Dataflow {
        let mut stages: Vec<_> = d.groups.iter().map(|g| json!({"label":g.label})).collect();
        while stages.len() < counts.len().max(2) {
            stages.push(json!({"label":format!("단계 {}",stages.len()+1)}))
        }
        doc["stages"] = json!(stages);
    }
    doc[node_key] = json!(rows);
    if !edge_key.is_empty() {
        for (i, e) in d.edges.iter().enumerate() {
            let mut edge = json!({"id":format!("fi_link{i}"),"from":id(&e.from)?,"to":id(&e.to)?});
            if !e.label.is_empty() {
                edge["label"] = json!(e.label)
            } else if matches!(d.kind, Sequence | Dataflow) {
                return Err(format!(
                    "{}행 · Archify에는 연결 설명이 필요합니다.",
                    e.line
                ));
            }
            if d.kind == Dataflow {
                let group = |key: &str| {
                    d.nodes
                        .iter()
                        .find(|n| n.id == key)
                        .and_then(|n| n.group.as_ref())
                };
                if group(&e.from).is_some() && group(&e.from) == group(&e.to) {
                    // Intra-stage labels otherwise sit inside the source box.
                    edge["labelDy"] = json!(25);
                }
            }
            match d.kind {
                Erd => {
                    let (l, r) = e
                        .kind
                        .split_once("_to_")
                        .ok_or("ERD 관계에 one_to_many 같은 관계 수가 필요합니다.")?;
                    edge["fromCardinality"] = json!(l);
                    edge["toCardinality"] = json!(r);
                }
                Class => {
                    edge["kind"] = json!(match e.kind.as_str() {
                        "implements" => "realization",
                        "inherits" => "inheritance",
                        "normal" => "association",
                        v => v,
                    })
                }
                Sequence => {
                    edge["y"] = json!(170 + 75 * i);
                    if e.kind == "return" {
                        edge["variant"] = json!("return")
                    }
                }
                _ if matches!(e.kind.as_str(), "dashed" | "security" | "emphasis") => {
                    edge["variant"] = json!(e.kind)
                }
                _ => {}
            }
            links.push(edge)
        }
        doc[edge_key] = json!(links);
    }
    serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())
}
