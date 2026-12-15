//! Read only the graph data in an Archify candidate. The input's output paths,
//! commands, remote URLs, HTML, and repository references are never followed.
mod patch;
mod recovery;
use crate::drawio_import::Page;
pub use recovery::recover;
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, HashSet};

type Result<T> = std::result::Result<T, String>;

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn string(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}
fn items<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    if k.is_empty() {
        return &[];
    }
    v[k].as_array().map(Vec::as_slice).unwrap_or_default()
}
fn token(value: &str) -> Result<&str> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b) || b == b'+')
    {
        return Err(format!("Archify 값 형식 오류 · {}", string(value)));
    }
    Ok(value)
}

const PROPERTIES: &[&str] = &[
    "sublabel", "tag", "service", "detail", "type", "kind", "change", "icon",
];

struct Graph<'a> {
    nodes: &'a [Value],
    ids: HashMap<&'a str, String>,
    lines: Vec<String>,
}
impl Graph<'_> {
    fn id(&self, key: &str) -> Result<&str> {
        self.ids
            .get(key)
            .map(String::as_str)
            .ok_or_else(|| format!("없는 노드 참조 · {key}"))
    }
    fn nested(&mut self, parent: &str, depth: usize, tree: bool) -> Result<usize> {
        let mut count = 0;
        for v in self.nodes.iter().filter(|v| text(v, "parent") == parent) {
            if depth > 32 {
                return Err("중첩 깊이가 32를 넘었습니다.".into());
            }
            let key = text(v, "id");
            let id = self.id(key)?;
            let nested = self.nodes.iter().any(|child| text(child, "parent") == key);
            let line = if tree {
                string(text(v, "label"))
            } else {
                let start = v["start"].as_number().ok_or("시작 시각이 없습니다.")?;
                let span = match (v["end"].as_number(), v["duration"].as_number()) {
                    (Some(end), None) => format!("{start}..{end}"),
                    (None, Some(duration)) => format!("{start}+{duration}"),
                    _ => return Err("end 또는 duration 중 하나를 지정하세요.".into()),
                };
                let status = text(v, "status");
                let status = if status.is_empty() {
                    ""
                } else {
                    token(status)?
                };
                format!("{span} {status} {}", string(text(v, "name")))
            };
            self.lines.push(format!(
                "{}{id} = {line}{}",
                "    ".repeat(depth),
                if nested { ":" } else { "" }
            ));
            count += 1 + self.nested(key, depth + 1, tree)?;
        }
        Ok(count)
    }

    fn lanes(&mut self, d: &Value, time: bool) -> Result<()> {
        let lanes = items(d, if time { "lanes" } else { "stages" });
        let mut used = HashSet::new();
        for i in 0..lanes.len().max(1) {
            let mut indent = "    ";
            if let Some(lane) = lanes.get(i) {
                let kw = if time { "lane" } else { "stage" };
                self.lines
                    .push(format!("    {kw} {}:", string(text(lane, "label"))));
                indent = "        ";
            }
            for v in self.nodes {
                let key = text(v, "id");
                if let Some(lane) = lanes.get(i)
                    && (time && text(v, "lane") != text(lane, "id")
                        || !time && v["stage"].as_u64() != Some(i as u64))
                {
                    continue;
                }
                if !used.insert(key) {
                    return Err("같은 노드가 여러 레인에 속합니다.".into());
                }
                let id = self.id(key)?;
                let row = if time {
                    let kind = text(v, "kind");
                    let kind = if kind.is_empty() {
                        "default"
                    } else {
                        token(kind)?
                    };
                    format!(
                        "{id} = {} {kind} {}",
                        token(text(v, "at"))?,
                        string(text(v, "title"))
                    )
                } else {
                    format!(
                        "{} {id} {}",
                        token(text(v, "type"))?,
                        string(text(v, "label"))
                    )
                };
                self.lines.push(format!("{indent}{row}"));
            }
        }
        if used.len() != self.nodes.len() {
            return Err("레인 또는 처리 단계를 찾을 수 없습니다.".into());
        }
        Ok(())
    }

    fn boxes(&mut self, d: &Value, kind: &str) -> Result<()> {
        let mut groups = HashMap::new();
        if kind == "workflow" {
            for (i, lane) in items(d, "lanes").iter().enumerate() {
                let key = text(lane, "id");
                if key.is_empty() || groups.insert(key, i).is_some() {
                    return Err("레인 ID가 비어 있거나 중복됩니다.".into());
                }
                self.lines
                    .push(format!("    lane L{i} {}", string(text(lane, "label"))));
            }
        }
        for v in self.nodes {
            let key = text(v, "id");
            let typ = text(v, "type");
            let node = match kind {
                "workflow" => match typ {
                    "start" | "end" | "decision" | "database" => typ,
                    _ => "task",
                },
                "sequence" => {
                    if typ == "external" {
                        "actor"
                    } else {
                        "object"
                    }
                }
                "class" => match text(v, "kind") {
                    "record" => "class",
                    k => token(k)?,
                },
                "erd" => "table",
                _ => token(typ)?,
            };
            let group = if kind == "workflow" && !text(v, "lane").is_empty() {
                format!(
                    " in L{}",
                    groups
                        .get(text(v, "lane"))
                        .ok_or("없는 레인을 참조합니다.")?
                )
            } else {
                String::new()
            };
            self.lines.push(format!(
                "    {node} {} {}{group}",
                self.id(key)?,
                string(text(v, "label"))
            ));
        }
        Ok(())
    }
    fn attributes(&mut self, kind: &str) -> Result<()> {
        for n in self.nodes {
            let key = text(n, "id");
            let id = self.id(key)?.to_owned();
            for &attr in PROPERTIES {
                let value = text(n, attr);
                if !value.is_empty() {
                    self.lines
                        .push(format!("    property {id} {attr} {}", string(value)));
                }
            }
            if id != key {
                self.lines
                    .push(format!("    property {id} archify_id {}", string(key)));
            }
            if !matches!(kind, "erd" | "class") {
                continue;
            }
            let fields = items(n, "attributes").iter().map(|v| (v, false));
            let methods = items(n, "methods").iter().map(|v| (v, true));
            for (a, method) in fields.chain(methods) {
                let mut entry = match text(a, "visibility") {
                    "public" => "+ ",
                    "private" => "- ",
                    "protected" => "# ",
                    _ => "",
                }
                .to_owned();
                entry.push_str(text(a, "name"));
                if method {
                    entry.push_str(&format!("({})", text(a, "parameters")));
                }
                for field in ["type", "returns", "key", "references", "comment"] {
                    let value = if field == "key" && a[field].is_array() {
                        items(a, "key")
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(",")
                    } else {
                        text(a, field).to_owned()
                    };
                    if !value.is_empty() {
                        // Class fields and return types use the native delimiter,
                        // even when a method has no declared parameters.
                        if kind == "class" && matches!(field, "type" | "returns") {
                            entry.push_str(" : ");
                        } else {
                            entry.push(' ');
                        }
                        entry.push_str(&value);
                    }
                }
                self.lines
                    .push(format!("    field {id} {}", string(&entry)));
            }
        }
        Ok(())
    }
    fn connect(&mut self, kind: &str, edges: &[Value]) -> Result<()> {
        for edge in edges {
            let relation = relation(kind, edge)?;
            let mut row = format!(
                "    {} -> {}",
                self.id(text(edge, "from"))?,
                self.id(text(edge, "to"))?
            );
            let label = text(edge, "label");
            if !label.is_empty() {
                row.push(' ');
                row.push_str(&string(label));
            }
            if !relation.is_empty() {
                row.push_str(" as ");
                row.push_str(relation);
            }
            self.lines.push(row);
        }
        Ok(())
    }
}

fn relation<'a>(kind: &str, edge: &'a Value) -> Result<&'a str> {
    let variant = text(edge, "variant");
    Ok(match kind {
        "erd" => match (text(edge, "fromCardinality"), text(edge, "toCardinality")) {
            ("one", "one") => "one_to_one",
            ("one", "many") => "one_to_many",
            ("many", "one") => "many_to_one",
            ("many", "many") => "many_to_many",
            _ => return Err("관계의 양쪽에 one 또는 many를 지정하세요.".into()),
        },
        "class" => match text(edge, "kind") {
            "inheritance" => "inherits",
            "realization" => "implements",
            k => token(k)?,
        },
        "sequence" => match variant {
            "return" | "async" => variant,
            _ => "sync",
        },
        "workflow" => "",
        _ => match variant {
            "security" | "emphasis" | "dashed" => variant,
            _ => "",
        },
    })
}

fn collections(kind: &str) -> Result<(&'static str, &'static str)> {
    Ok(match kind {
        "architecture" => ("components", "connections"),
        "workflow" => ("nodes", "edges"),
        "sequence" => ("participants", "messages"),
        "dataflow" => ("nodes", "flows"),
        "lifecycle" => ("states", "transitions"),
        "class" => ("types", "relationships"),
        "erd" => ("entities", "relationships"),
        "tree" => ("nodes", ""),
        "timeline" => ("events", ""),
        "waterfall" => ("spans", ""),
        _ => return Err("Archify의 다이어그램 JSON 10종만 변환할 수 있습니다.".into()),
    })
}

pub fn import(input: &str) -> Result<Page> {
    project(input).map(|(_, page, _)| page)
}

fn decode(input: &str) -> Result<Value> {
    if input.len() > crate::drawio_import::MAX_BYTES {
        return Err("Archify 파일은 8 MiB 이하로 열어 주세요.".into());
    }
    let d: Value = serde_json::from_str(input.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Archify JSON 오류 · {e}"))?;
    patch::check(input, &d)?;
    Ok(d)
}

fn project(input: &str) -> Result<(Value, Page, crate::Diagram)> {
    let d = decode(input)?;
    let kind = text(&d, "diagram_type");
    let (node_key, edge_key) = collections(kind)?;
    let nodes = items(&d, node_key);
    let edges = items(&d, edge_key);
    if edges.is_empty() && recovery::alternative_edges(&d, edge_key) {
        return Err("비표준 연결 배열 · 읽기 전용 복구 필요".into());
    }
    if nodes.is_empty()
        || nodes.len() > 256
        || edges.len() > 512
        || items(&d, "lanes").len() > 256
        || items(&d, "stages").len() > 256
    {
        return Err("노드, 연결 또는 레인 수를 확인하세요.".into());
    }
    if !edge_key.is_empty() && d.get(edge_key).is_some() && !d[edge_key].is_array() {
        return Err(format!("{edge_key} 배열을 확인하세요."));
    }
    let meta = &d["meta"];
    let name = text(meta, "title").to_owned();
    let mut ids = HashMap::new();
    let mut roots = Vec::new();
    // The indentation parser assigns lane1..laneN / stage1..stageN itself.
    let generated_groups: HashSet<_> = match kind {
        "timeline" => (1..=items(&d, "lanes").len())
            .map(|i| format!("lane{i}"))
            .collect(),
        "dataflow" => (1..=items(&d, "stages").len())
            .map(|i| format!("stage{i}"))
            .collect(),
        _ => HashSet::new(),
    };
    for (i, v) in nodes.iter().enumerate() {
        let key = text(v, "id");
        if key.is_empty() || key.chars().count() > 200 || key.chars().any(char::is_control) {
            return Err("노드 ID를 확인하세요.".into());
        }
        let id = if kind == "tree" && text(v, "parent").is_empty() {
            roots.push(v);
            "n0".to_owned()
        } else if key.chars().count() <= 64
            && !key.starts_with("flow_item_")
            && !matches!(
                key,
                "n0" | "end" | "lane" | "stage" | "source" | "group" | "unit" | "evidence"
            )
            && !key.starts_with('L')
            && !generated_groups.contains(key)
            && key
                .chars()
                .enumerate()
                .all(|(j, c)| c.is_alphabetic() || c == '_' || j > 0 && c.is_numeric())
        {
            key.to_owned()
        } else {
            format!("flow_item_{i}")
        };
        if ids.insert(key, id).is_some() {
            return Err(format!("노드 ID 중복 · {key}"));
        }
    }
    let mut g = Graph {
        nodes,
        ids,
        lines: vec![],
    };
    let header = if kind == "workflow" { "swimlane" } else { kind };
    let title = if kind == "tree" {
        if roots.len() != 1 {
            return Err("트리에 루트가 하나 필요합니다.".into());
        }
        text(roots[0], "label")
    } else {
        &name
    };
    if name.trim().is_empty() || name.chars().count() > 200 || name.chars().any(char::is_control) {
        return Err("meta.title을 확인하세요.".into());
    }
    // Keep explicit topology for regular graphs, indentation for hierarchies.
    let block = matches!(kind, "tree" | "waterfall" | "timeline" | "dataflow");
    g.lines.push(format!(
        "{header} {}{}",
        string(title),
        if block { ":" } else { " {" }
    ));
    if matches!(kind, "waterfall" | "timeline") {
        for k in ["unit", "evidence"] {
            if let Some(t) = meta[k].as_str() {
                g.lines.push(format!("    {k} {}", token(t)?));
            }
        }
    }
    match kind {
        "tree" | "waterfall" => {
            let parent = roots.first().map_or("", |r| text(r, "id"));
            if g.nested(parent, 1, kind == "tree")? + roots.len() != nodes.len() {
                return Err("순환하거나 부모가 없는 항목입니다.".into());
            }
        }
        "timeline" | "dataflow" => g.lanes(&d, kind == "timeline")?,
        _ => g.boxes(&d, kind)?,
    }
    g.connect(kind, edges)?;
    g.attributes(kind)?;
    if !block {
        g.lines.push("}".into());
    }
    let flow = g.lines.join("\n") + "\n";
    let parsed = crate::parse(&flow).map_err(|e| e.to_string())?;
    if parsed.nodes.len() != nodes.len()
        || !edge_key.is_empty() && parsed.edges.len() != edges.len()
    {
        return Err("변환 전후의 노드 또는 연결 수가 다릅니다.".into());
    }
    let warning = "Archify에서 구조와 문구를 가져왔습니다. 좌표·테마·경계·카드·세부 관계와 근거는 원본 JSON을 확인하세요.";
    Ok((
        d,
        Page {
            name,
            flow,
            warnings: vec![warning.into()],
        },
        parsed,
    ))
}

/// Compare the imported graph against the source, not a re-export of the graph.
/// Parent links count as edges. Authored coordinates and presentation metadata
/// remain in the original JSON and are reported separately from discrepancies.
pub fn audit(original: &str) -> Result<Value> {
    let (doc, _, parsed) = project(original)?;
    compare(&doc, &parsed)
}

fn original_id(node: &crate::Node) -> &str {
    node.properties.get("archify_id").unwrap_or(&node.id)
}

fn compare(d: &Value, parsed: &crate::Diagram) -> Result<Value> {
    let kind = text(d, "diagram_type");
    let (node_key, edge_key) = collections(kind)?;
    let nodes = items(d, node_key);
    let edges = items(d, edge_key);
    let hierarchy = matches!(kind, "tree" | "waterfall");
    let timed = matches!(kind, "timeline" | "waterfall");
    let meta = &d["meta"];
    let label = match kind {
        "timeline" => "title",
        "waterfall" => "name",
        _ => "label",
    };
    let bands = match kind {
        "workflow" | "timeline" => "lanes",
        "dataflow" => "stages",
        _ => "",
    };
    let groups = items(d, bands);
    let mut issues = Vec::new();
    if kind != "tree" && parsed.title != text(meta, "title") {
        issues.push("다이어그램 제목이 다릅니다.".to_string());
    }
    if parsed.groups.len() != groups.len()
        || parsed
            .groups
            .iter()
            .zip(groups)
            .any(|(g, v)| g.label != text(v, "label"))
    {
        issues.push("레인 또는 처리 단계의 개수·순서·이름이 다릅니다.".into());
    }

    let source_ids: HashMap<_, _> = parsed
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), original_id(n)))
        .collect();
    let by_id: HashMap<_, _> = parsed.nodes.iter().map(|n| (original_id(n), n)).collect();
    let mut matched_nodes = 0;
    for v in nodes {
        let id = text(v, "id");
        let Some(n) = by_id.get(id) else {
            issues.push(format!("노드 {id} · 원본 ID를 찾지 못했습니다."));
            continue;
        };
        let prop = |k: &str| n.properties.get(k).map(String::as_str);
        let mut mismatch = Vec::new();
        if v[label].as_str() != Some(&n.label) {
            mismatch.push(label);
        }
        for &key in PROPERTIES {
            if v.get(key).is_some()
                && v[key] != ""
                && v[key].as_str().is_none_or(|s| prop(key) != Some(s))
            {
                mismatch.push(key);
            }
        }
        let group = n
            .group
            .as_ref()
            .and_then(|gid| parsed.groups.iter().position(|g| g.id == *gid));
        if bands == "lanes"
            && v.get("lane").and_then(Value::as_str)
                != group.and_then(|i| groups.get(i)).map(|v| text(v, "id"))
        {
            mismatch.push("lane");
        }
        if bands == "stages" && v.get("stage").and_then(Value::as_u64) != group.map(|i| i as u64) {
            mismatch.push("stage");
        }
        if timed && prop("flow.evidence") != meta["evidence"].as_str() {
            mismatch.push("meta.evidence");
        }
        if kind == "timeline" {
            if prop("flow.at") != v["at"].as_str() {
                mismatch.push("at");
            }
            if n.kind != v["kind"].as_str().unwrap_or("default") {
                mismatch.push("kind");
            }
        } else if kind == "waterfall" {
            if prop("flow.unit") != Some(meta["unit"].as_str().unwrap_or("ms")) {
                mismatch.push("meta.unit");
            }
            if n.kind != v["status"].as_str().unwrap_or("span") {
                mismatch.push("status");
            }
            for (key, field) in [
                ("start", "flow.start"),
                ("end", "flow.end"),
                ("duration", "flow.duration"),
            ] {
                if let Some(t) = v.get(key)
                    && t.as_f64().is_none_or(|time| {
                        prop(field).and_then(|s| s.parse::<f64>().ok()) != Some(time)
                    })
                {
                    mismatch.push(key);
                }
            }
        }
        if mismatch.is_empty() {
            matched_nodes += 1;
        } else {
            issues.push(format!(
                "노드 {id} · {} 값이 다릅니다.",
                mismatch.join(", ")
            ));
        }
    }

    // Sequence and parallel links must retain source order. Nested diagrams
    // instead follow depth-first declaration order, so match by child ID.
    let mut matched_edges = 0;
    let mut edge_count = edges.len();
    if hierarchy {
        let parents: HashMap<_, _> = parsed
            .edges
            .iter()
            .filter_map(|e| {
                Some((
                    *source_ids.get(e.to.as_str())?,
                    *source_ids.get(e.from.as_str())?,
                ))
            })
            .collect();
        for node in nodes {
            let child = text(node, "id");
            if let Some(parent) = node.get("parent") {
                edge_count += 1;
                if parent
                    .as_str()
                    .is_some_and(|id| parents.get(child) == Some(&id))
                {
                    matched_edges += 1;
                } else {
                    issues.push(format!("노드 {child} · 상위 항목(parent)이 다릅니다."));
                }
            }
        }
    } else {
        for (i, edge) in edges.iter().enumerate() {
            let expected = relation(kind, edge)?;
            if parsed.edges.get(i).is_some_and(|e| {
                source_ids.get(e.from.as_str()) == Some(&text(edge, "from"))
                    && source_ids.get(e.to.as_str()) == Some(&text(edge, "to"))
                    && edge.get("label").map_or(Some(""), Value::as_str) == Some(e.label.as_str())
                    && e.kind
                        == if expected.is_empty() {
                            "normal"
                        } else {
                            expected
                        }
            }) {
                matched_edges += 1;
            } else {
                issues.push(format!(
                    "연결 {} · 출발지·도착지·문구·관계 종류를 확인하세요.",
                    i + 1
                ));
            }
        }
    }
    if nodes.len() != parsed.nodes.len() || edge_count != parsed.edges.len() {
        issues.push("원본과 변환된 노드 또는 연결 수가 다릅니다.".into());
    }

    let mut only = Vec::new();
    let mut extras = |name: &str, objects: &[Value], covered: &dyn Fn(&Value, &str) -> bool| {
        let mut keys = BTreeSet::new();
        for obj in objects {
            if let Some(map) = obj.as_object() {
                for k in map.keys().filter(|k| !covered(obj, k)) {
                    keys.insert(k.as_str());
                }
            }
        }
        if !keys.is_empty() {
            only.push(format!(
                "{name} · {}",
                keys.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    };
    extras("문서", std::slice::from_ref(d), &|_, k| {
        matches!(k, "schema_version" | "diagram_type" | "meta")
            || k == node_key
            || k == edge_key
            || k == bands
    });
    extras("메타데이터", std::slice::from_ref(meta), &|_, k| match k {
        "title" => kind != "tree" || parsed.title == text(meta, "title"),
        "evidence" => timed,
        "unit" => kind == "waterfall",
        _ => false,
    });
    extras("레인·단계 원본 속성", groups, &|_, k| k == "label");
    extras("노드 배치·추가 속성", nodes, &|_, k| {
        k == "id"
            || k == label
            || PROPERTIES.contains(&k)
            || hierarchy && k == "parent"
            || bands == "lanes" && k == "lane"
            || bands == "stages" && k == "stage"
            || kind == "timeline" && k == "at"
            || kind == "waterfall" && matches!(k, "start" | "end" | "duration" | "status")
            || matches!(kind, "class" | "erd") && matches!(k, "attributes" | "methods")
    });
    extras("연결 ID·역할·경로 등", edges, &|e, k| {
        matches!(k, "from" | "to" | "label")
            || kind == "erd" && matches!(k, "fromCardinality" | "toCardinality")
            || kind == "class" && k == "kind"
            || k == "variant" && text(e, k) != "default" && relation(kind, e) == Ok(text(e, k))
    });
    if matches!(kind, "class" | "erd")
        && nodes
            .iter()
            .any(|v| !items(v, "attributes").is_empty() || !items(v, "methods").is_empty())
    {
        only.push(
            if kind == "erd" {
                "속성·기본 키·외래 키(FK)의 원본 구조 · Flow에서는 필드 문구로 표시"
            } else {
                "속성·메서드의 원본 구조 · Flow에서는 필드 문구로 표시"
            }
            .to_owned(),
        );
    }
    Ok(serde_json::json!({
        "nodes": nodes.len(), "edges": edge_count,
        "matchedNodes": matched_nodes, "matchedEdges": matched_edges,
        "issues": issues, "preservedOnly": only,
    }))
}

/// Apply only unambiguous text changes to the original candidate, retaining
/// unrelated cards, source references and authored placement. A full round trip
/// through the importer must account for *every* edit before returning a file.
pub fn update(original: &str, flow: &str) -> Result<String> {
    let (mut doc, prior, before) = project(original)?;
    if prior.flow == flow {
        return Ok(original.to_owned());
    }
    let parse = |s: &str| crate::parse(s).map_err(|e| e.to_string());
    let after = parse(flow)?;
    let conflict = "원본 JSON에는 노드·관계 이름과 제목 수정만 반영됩니다. 구조·위치·서식 변경은 .flow로 저장하세요.";
    if before.kind != after.kind
        || before.nodes.len() != after.nodes.len()
        || before.edges.len() != after.edges.len()
    {
        return Err(conflict.into());
    }
    let kind = text(&doc, "diagram_type");
    let (nodes, edges) = collections(kind)?;
    let field = match kind {
        "timeline" => "title",
        "waterfall" => "name",
        _ => "label",
    };
    if kind != "tree" && before.title != after.title {
        doc["meta"]["title"] = Value::String(after.title.clone());
    }
    let labels = before
        .nodes
        .iter()
        .zip(&after.nodes)
        .filter(|(a, b)| a.label != b.label)
        .map(|(a, b)| (original_id(a), &b.label))
        .collect::<HashMap<_, _>>();
    for node in doc[nodes].as_array_mut().ok_or(conflict)? {
        if let Some(label) = labels.get(text(node, "id")) {
            node[field] = Value::String((*label).clone());
        }
    }
    if !edges.is_empty() {
        for (i, (a, b)) in before.edges.iter().zip(&after.edges).enumerate() {
            if a.label != b.label {
                if b.label.is_empty() {
                    doc[edges][i]
                        .as_object_mut()
                        .ok_or(conflict)?
                        .remove("label");
                } else {
                    doc[edges][i]["label"] = Value::String(b.label.clone());
                }
            }
        }
    }
    let output = patch::apply(original, &doc)?;
    let (saved, _, projected) = project(&output)?;
    if saved != doc {
        return Err(conflict.into());
    }
    let canonical = |d: crate::Diagram| {
        let mut value = serde_json::to_value(d).expect("serializable diagram");
        for key in ["nodes", "edges"] {
            for item in value[key].as_array_mut().unwrap() {
                item.as_object_mut().unwrap().remove("line");
            }
        }
        value
    };
    if canonical(after) != canonical(projected) {
        return Err(conflict.into());
    }
    Ok(output)
}
