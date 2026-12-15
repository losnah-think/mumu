//! Source-linked chart models. Ordering, membership, and business dependencies
//! are deliberately distinct edge types. Never infer an approval from proximity.
use super::Record;
use crate::{Diagram, Edge, Kind, Node};
use petgraph::graph::DiGraph;
use std::collections::{BTreeMap, HashMap};

fn fields<'a>(r: &'a Record, kind: &'a str) -> impl Iterator<Item = &'a str> {
    r.fields
        .iter()
        .filter(move |f| f.kind == kind)
        .map(|f| f.value.as_str())
}
fn add(d: &mut Diagram, r: &Record, kind: &str, label: &str) -> String {
    let id = format!("row{}_{}", r.line, d.nodes.len() + 1);
    let mut properties = BTreeMap::new();
    for (i, f) in r.fields.iter().enumerate() {
        properties.insert(format!("value.{}.{}", i + 1, f.kind), f.value.clone());
    }
    d.nodes.push(Node {
        id: id.clone(),
        label: label.into(),
        line: r.line,
        kind: kind.into(),
        shape: None,
        pos: None,
        owner: None,
        source: None,
        group: None,
        details: vec![],
        properties,
    });
    id
}
fn edge(d: &mut Diagram, r: &Record, a: &str, b: &str, k: &str, label: &str) {
    d.edges.push(Edge {
        from: a.into(),
        to: b.into(),
        kind: k.into(),
        label: label.into(),
        line: r.line,
    })
}

pub(super) fn project(family: &str, text: &str, rows: &[Record], d: &mut Diagram) -> Vec<usize> {
    let mut unresolved = vec![];
    let mut names = HashMap::<String, String>::new();
    let mut pending = vec![];
    let mut last = String::new();
    let mut section = String::new();
    let mut groups: Vec<(usize, String)> = vec![];
    let mut axes = vec![];
    let mut front = false;
    let mut style = false;
    let mut bit = 0_u64;
    let mut last_start = String::new();
    let mut series_index = 0;
    d.kind = match family {
        "sankey" | "sankey-beta" | "wardley-beta" | "eventmodeling" => Kind::Dataflow,
        "timeline" | "journey" => Kind::Timeline,
        "treemap-beta" | "kanban" | "ishikawa-beta" | "salt" => Kind::Tree,
        _ => Kind::Flow,
    };
    for (raw, r) in text.trim_start_matches('\u{feff}').lines().zip(rows) {
        let s = raw.trim();
        let role = r.role.as_str();
        if s == "---" {
            front = !front;
            continue;
        }
        if s == "<style>" {
            style = true;
            continue;
        }
        if s == "</style>" {
            style = false;
            continue;
        }
        if role == "title" || s.starts_with("title ") {
            if let Some(t) = fields(r, "label").next() {
                d.title = t.into();
            }
            continue;
        }
        if front
            || style
            || matches!(
                role,
                "comment" | "style" | "space" | "begin" | "end" | "caption" | "property"
            )
        {
            continue;
        }
        let key = fields(r, "key").next();
        let title = fields(r, "name")
            .next()
            .or_else(|| fields(r, "label").next())
            .or(key);
        let numbers = fields(r, "number").collect::<Vec<_>>();
        let indent = raw.len() - raw.trim_start().len();
        match role {
            "flow" if family.starts_with("sankey") => {
                let pair: Vec<_> = fields(r, "name")
                    .map(|name| {
                        names
                            .entry(name.into())
                            .or_insert_with(|| add(d, r, "resource", name))
                            .clone()
                    })
                    .collect();
                if let [a, b] = pair.as_slice()
                    && let [v] = numbers.as_slice()
                {
                    edge(d, r, a, b, "flow", v);
                } else {
                    unresolved.push(r.line);
                }
            }
            "axis" => {
                let title = fields(r, "name")
                    .next()
                    .unwrap_or_else(|| s.split_whitespace().next().unwrap_or("axis"));
                let id = add(d, r, "axis", title);
                if family == "radar-beta" {
                    let labels = fields(r, "name").collect::<Vec<_>>();
                    for (i, key) in fields(r, "key").enumerate() {
                        let label = *labels.get(i).unwrap_or(&key);
                        let tick = add(d, r, "category", label);
                        edge(d, r, &id, &tick, "tick", key);
                        axes.push(tick);
                    }
                } else {
                    for label in fields(r, "label") {
                        let tick = add(d, r, "category", label);
                        edge(d, r, &id, &tick, "tick", "");
                        axes.push(tick);
                    }
                }
            }
            "bar" | "line" | "scatter" | "curve" => {
                series_index += 1;
                let series = add(
                    d,
                    r,
                    role,
                    title.unwrap_or(&format!("{role} {series_index}")),
                );
                let stride = if role == "scatter" && s.contains('(') {
                    2
                } else {
                    1
                };
                for (i, ch) in numbers.chunks(stride).enumerate() {
                    let val = ch.join(", ");
                    let point = add(d, r, "sample", &val);
                    edge(d, r, &series, &point, "sample", &(i + 1).to_string());
                    if let Some(axis) = axes.get(i) {
                        edge(d, r, axis, &point, "value", &val);
                    }
                }
                if numbers.is_empty() {
                    unresolved.push(r.line)
                }
            }
            "domain" | "component" | "anchor" | "set"
                if matches!(family, "wardley-beta" | "venn-beta" | "cynefin-beta") =>
            {
                let name = key.or(title).unwrap_or(s);
                let id = add(d, r, role, title.unwrap_or(name));
                if role == "domain" {
                    section = id.clone();
                }
                if names.insert(name.into(), id).is_some() {
                    unresolved.push(r.line);
                }
            }
            "connection" => {
                let endpoints = if family == "cynefin-beta" {
                    s.split_once(':')
                        .map(|t| t.0)
                        .unwrap_or(s)
                        .split("-->")
                        .map(str::trim)
                        .collect::<Vec<_>>()
                } else {
                    fields(r, "key").collect()
                };
                if let [a, b] = endpoints.as_slice() {
                    pending.push((r, *a, *b, fields(r, "label").next().unwrap_or("")));
                } else {
                    unresolved.push(r.line)
                }
            }
            "union" | "evolve" | "item" if matches!(family, "venn-beta" | "wardley-beta") => {
                let id = add(d, r, role, title.unwrap_or(s));
                for reference in fields(r, "key") {
                    if let Some(name) = names.get(reference) {
                        edge(d, r, name, &id, role, "");
                    } else {
                        unresolved.push(r.line);
                    }
                }
            }
            "section" => {
                section = add(d, r, "section", title.unwrap_or(s));
                last.clear();
                last_start.clear();
            }
            "event" | "step" => {
                let time = fields(r, "date")
                    .next()
                    .or_else(|| fields(r, "number").next())
                    .or_else(|| fields(r, "name").next().filter(|_| family == "timeline"));
                if let Some(t) = time {
                    last_start = t.into();
                }
                let mut labels = fields(r, "label").collect::<Vec<_>>();
                if labels.is_empty() {
                    labels.push(title.unwrap_or(s));
                }
                for label in labels {
                    let id = add(d, r, role, label);
                    if !last_start.is_empty() {
                        d.nodes
                            .last_mut()
                            .unwrap()
                            .properties
                            .insert("flow.at".into(), last_start.clone());
                    }
                    if !section.is_empty() {
                        edge(d, r, &section, &id, "contains", "");
                    }
                    if !last.is_empty() {
                        edge(
                            d,
                            r,
                            &last,
                            &id,
                            if time.is_none() && family == "timeline" {
                                "same-time"
                            } else {
                                "next"
                            },
                            "",
                        );
                    }
                    last = id;
                }
            }
            "packet" => {
                let id = add(d, r, "bit-field", title.unwrap_or(s));
                let u: Vec<u64> = numbers.iter().filter_map(|n| n.parse().ok()).collect();
                let range = match u.as_slice() {
                    [lo, hi] if lo <= hi => Some((*lo, *hi)),
                    [len] if s.starts_with('+') && *len != 0 => {
                        bit.checked_add(*len - 1).map(|hi| (bit, hi))
                    }
                    [v] => Some((*v, *v)),
                    _ => None,
                };
                if let Some((lo, hi)) = range {
                    d.nodes
                        .last_mut()
                        .unwrap()
                        .properties
                        .insert("bits".into(), format!("{lo}-{hi}"));
                    if !last.is_empty() && lo == bit {
                        edge(d, r, &last, &id, "adjacent", "");
                    }
                    bit = hi.saturating_add(1);
                } else {
                    unresolved.push(r.line)
                }
                last = id;
            }
            "widget" if family == "salt" => {
                let id = add(d, r, "row", title.unwrap_or(s));
                let mut prior = String::new();
                for f in &r.fields {
                    let widget = add(d, r, &f.kind, &f.value);
                    edge(d, r, &id, &widget, "contains", "");
                    if !prior.is_empty() {
                        edge(d, r, &prior, &widget, "beside", "");
                    }
                    prior = widget;
                }
                if s.contains(['{', '}']) || r.fields.is_empty() {
                    unresolved.push(r.line);
                }
            }
            "group" | "item" | "node" | "tree"
                if matches!(family, "kanban" | "treemap-beta" | "ishikawa-beta") =>
            {
                let id = add(d, r, role, title.unwrap_or(s));
                while groups.last().is_some_and(|(n, _)| *n >= indent) {
                    groups.pop();
                }
                if let Some((_, parent)) = groups.last() {
                    edge(d, r, parent, &id, "contains", "");
                }
                groups.push((indent, id));
            }
            "slice" | "point" | "quadrant" | "scale" | "item" | "formula" | "annotation"
            | "catalog" => {
                let id = add(d, r, role, title.unwrap_or(s));
                if !section.is_empty() {
                    edge(d, r, &section, &id, "contains", "");
                }
                if role == "slice" && (numbers.len() != 1 || title.is_none()) {
                    unresolved.push(r.line);
                }
            }
            "statement"
                if s == "}"
                    || s.starts_with(&format!("{family} "))
                    || s.starts_with("classDef ")
                    || [
                        "legend ",
                        "stackMode ",
                        "orientation ",
                        "size ",
                        "graticule ",
                    ]
                    .iter()
                    .any(|p| s.starts_with(p)) => {}
            _ => unresolved.push(r.line),
        }
    }
    for (r, a, b, label) in pending {
        if let (Some(from), Some(to)) = (names.get(a), names.get(b)) {
            edge(d, r, from, to, "connection", label)
        } else {
            unresolved.push(r.line);
        }
    }
    if d.nodes.is_empty() {
        unresolved.push(1);
    }
    unresolved
}

// Count components and strongly connected components without imposing the
// start/end semantics of an approval workflow on a plot or schema.
pub(super) fn topology(d: &Diagram) -> (usize, usize, usize) {
    let mut graph = DiGraph::<(), ()>::new();
    let ids: HashMap<_, _> = d
        .nodes
        .iter()
        .map(|node| (&node.id, graph.add_node(())))
        .collect();
    let mut missing = 0;
    for e in &d.edges {
        if let (Some(&a), Some(&b)) = (ids.get(&e.from), ids.get(&e.to)) {
            graph.add_edge(a, b, ());
        } else {
            missing += 1
        }
    }
    let cycles = petgraph::algo::kosaraju_scc(&graph)
        .into_iter()
        .filter(|set| set.len() > 1 || graph.contains_edge(set[0], set[0]))
        .count();
    (
        petgraph::algo::connected_components(&graph),
        cycles,
        missing,
    )
}

// Keep each sequence/branch block and each edge's complete nesting path.
// A control statement is coverage only if it is present in this index.
pub(super) fn context(
    text: &str,
    rows: &[Record],
    d: &Diagram,
    mut blocks: Vec<serde_json::Value>,
    gaps: &[usize],
) -> (Vec<serde_json::Value>, Vec<usize>) {
    let mut stack = vec![];
    let mut unresolved = vec![];
    let mut style = false;
    let mut front = false;
    let mut block_at = BTreeMap::new();
    for (idx, b) in blocks.iter_mut().enumerate() {
        let line = b["line"].as_u64().unwrap_or_default() as usize;
        if let Some(r) = rows.get(line.saturating_sub(1)) {
            block_at.insert(line, idx);
            b["line"] = r.line.into();
        }
    }
    let mut messages = HashMap::<usize, Vec<usize>>::new();
    for (i, e) in d.edges.iter().enumerate() {
        messages.entry(e.line).or_default().push(i);
    }
    for (i, (raw, r)) in text
        .trim_start_matches('\u{feff}')
        .lines()
        .zip(rows)
        .enumerate()
    {
        let s = raw.trim();
        if s == "---" {
            front = !front;
            continue;
        }
        if s == "<style>" {
            style = true;
            continue;
        }
        if s == "</style>" {
            style = false;
            continue;
        }
        if style || front {
            continue;
        }
        if let Some(&index) = block_at.get(&(i + 1)) {
            let kind = blocks[index]["kind"].as_str().unwrap_or("").to_owned();
            match kind.as_str() {
                "end" => {
                    if stack.pop().is_none() {
                        unresolved.push(r.line)
                    }
                }
                "else" | "and" | "option" => {
                    if stack.pop().is_none() {
                        unresolved.push(r.line)
                    }
                    stack.push(index)
                }
                "alt" | "opt" | "critical" | "loop" | "par" | "break" | "group" | "parallel"
                | "box" | "rect" => stack.push(index),
                _ => {}
            }
        } else if gaps.binary_search(&(i + 1)).is_ok() {
            let first = s.split_whitespace().next().unwrap_or("");
            // Only presentation settings may be omitted from graph topology.
            // Renderer support for these is measured separately.
            let visual = matches!(
                first,
                "skinparam"
                    | "title"
                    | "caption"
                    | "footer"
                    | "header"
                    | "!theme"
                    | "hide"
                    | "show"
                    | "theme"
                    | "style"
                    | "classDef"
                    | "linkStyle"
                    | "scale"
                    | "left"
                    | "top"
                    | "direction"
                    | "columns"
                    | "skinparammonochrome"
                    | "autonumber"
                    | "hidefootbox"
                    | "footbox"
                    | "hidefooter"
            );
            let participant = matches!(
                first,
                "boundary" | "control" | "entity" | "database" | "collections" | "queue"
            ) && d.nodes.iter().any(|n| n.line == r.line);
            if !visual && !participant {
                unresolved.push(r.line);
            }
        }
        if let Some(indices) = messages.get(&r.line) {
            for &b in &stack {
                if !blocks[b]["edges"].is_array() {
                    blocks[b]["edges"] = serde_json::json!([]);
                }
                if let Some(list) = blocks[b]["edges"].as_array_mut() {
                    list.extend(indices.iter().map(|i| serde_json::json!(i)));
                }
            }
        }
    }
    if front || style || !stack.is_empty() || gaps.contains(&0) {
        unresolved.push(1);
    }
    (blocks, unresolved)
}
