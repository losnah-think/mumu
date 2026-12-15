//! Read-only recovery. Only explicit graph collections and endpoint IDs count.
//! Never infer relationships from display labels, array positions or URLs.
use super::{Page, Result, collections, decode, import, items, text};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};

const NODES: &[&str] = &[
    "nodes",
    "components",
    "vertices",
    "participants",
    "states",
    "entities",
    "types",
    "events",
    "spans",
];
const EDGES: &[&str] = &[
    "edges",
    "connections",
    "links",
    "messages",
    "transitions",
    "relationships",
    "flows",
];
const FROM: &[&str] = &["from", "source", "sourceId", "source_id"];
const TO: &[&str] = &["to", "target", "targetId", "target_id"];

pub(super) fn alternative_edges(d: &Value, canonical: &str) -> bool {
    EDGES.iter().any(|&key| {
        key != canonical
            && items(d, key).iter().any(|e| {
                FROM.iter().any(|&k| e.get(k).is_some()) && TO.iter().any(|&k| e.get(k).is_some())
            })
    })
}

fn array(d: &Value, keys: &[&'static str], preferred: &str) -> Result<&'static str> {
    let mut found = "";
    for &key in keys {
        if !items(d, key).is_empty() {
            if key == preferred {
                return Ok(key);
            }
            if !found.is_empty() {
                return Err("그래프 배열 중복 · 복구 대상 불명확".into());
            }
            found = key;
        }
    }
    Ok(found)
}

fn identifier(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
        Value::Number(n) if n.is_i64() || n.is_u64() => Some(n.to_string()),
        _ => None,
    }
}

fn endpoint(v: &Value, names: &[&str]) -> Option<String> {
    let mut id = None;
    for value in names.iter().filter_map(|&key| v.get(key)) {
        let next = identifier(value.get("id").unwrap_or(value))?;
        if id.as_ref().is_some_and(|prior| prior != &next) {
            return None;
        }
        id = Some(next);
    }
    id
}

fn first<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .map(|&k| text(v, k))
        .find(|s| !s.trim().is_empty())
}

fn clean(s: &str) -> String {
    s.chars()
        .take(200)
        .map(|c| {
            if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') {
                ' '
            } else {
                c
            }
        })
        .collect()
}

/// Produce a new Flow page. A recovered source must not be written back through
/// update(): only the strict parser establishes a reversible original mapping.
pub fn recover(original: &str) -> Result<Page> {
    let d = decode(original)?;
    let kind = first(&d, &["diagram_type", "diagramType", "type"]).unwrap_or("");
    let (node_key, edge_key) = collections(kind).unwrap_or(("", ""));
    let nk = array(&d, NODES, node_key)?;
    let ek = array(&d, EDGES, edge_key)?;
    let raw = items(&d, nk);
    if nk.is_empty() || raw.len() > 256 || items(&d, ek).len() > 512 {
        return Err("복구 가능한 그래프 범위 · 노드 1~256개, 연결 512개 이하".into());
    }
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut note = |reason| *counts.entry(reason).or_default() += 1;
    let raw_title = first(&d["meta"], &["title", "name"]).or_else(|| first(&d, &["title", "name"]));
    let title = raw_title.map(clean).filter(|s| !s.trim().is_empty());
    let mut warnings = vec!["부분 복구 · 원본 읽기 전용".into()];
    if title.is_none() {
        warnings.push("제목 누락 · 기본 제목 적용".into());
    }
    let title = title.unwrap_or_else(|| "복구한 다이어그램".into());
    if nk != node_key || !ek.is_empty() && ek != edge_key {
        warnings.push("비표준 그래프 배열 변환".into());
    }

    let ids: Vec<_> = raw
        .iter()
        .map(|v| identifier(&v["id"]).or_else(|| identifier(&v["key"])))
        .collect();
    let mut frequencies = HashMap::new();
    for id in ids.iter().flatten() {
        *frequencies.entry(id.as_str()).or_insert(0) += 1;
    }
    let mut resolved = HashMap::new();
    let mut nodes = vec![];
    let mut parents = vec![];
    let label_key = match kind {
        "timeline" => "title",
        "waterfall" => "name",
        _ => "label",
    };
    for (i, (v, source)) in raw.iter().zip(&ids).enumerate() {
        let label = first(v, &[label_key, "label", "name", "title", "text"]);
        let Some(raw_name) = label.or(source.as_deref()) else {
            note("식별 정보 없는 노드 제외");
            continue;
        };
        let name = clean(raw_name);
        if name.trim().is_empty() {
            note("식별 정보 없는 노드 제외");
            continue;
        }
        if label.is_none() {
            note("이름 누락 · ID 표시");
        } else if text(v, label_key) != raw_name {
            note("노드 이름 필드 변환");
        }
        if name != raw_name {
            note("노드 이름 정리");
        }
        let mut id = format!("recovered_{i}");
        while frequencies.contains_key(id.as_str()) {
            id.push('_');
        }
        match source {
            None => note("ID 누락 · 임시 ID 적용"),
            Some(key) if frequencies[key.as_str()] > 1 => note("중복 ID 노드 분리"),
            Some(key) => {
                if clean(key) == *key {
                    id = key.clone();
                } else {
                    note("ID 형식 변환");
                }
                resolved.insert(key.as_str(), id.clone());
            }
        }
        let mut node = v.clone();
        node["id"] = json!(id);
        node[label_key] = json!(name);
        node["label"] = json!(name);
        if let Some(parent) = v.get("parent").filter(|p| !p.is_null()) {
            parents.push((nodes.len(), identifier(parent)));
        }
        nodes.push(node);
    }
    if nodes.is_empty() {
        return Err("복구 가능한 노드 없음".into());
    }
    let mut edges = vec![];
    for e in items(&d, ek) {
        let resolve = |keys| endpoint(e, keys).and_then(|id| resolved.get(id.as_str()));
        let (Some(from), Some(to)) = (resolve(FROM), resolve(TO)) else {
            note("대상 누락·중복 연결 제외");
            continue;
        };
        let mut edge = e.clone();
        if text(e, "from") != from || text(e, "to") != to {
            note("연결 ID 필드 변환");
        }
        edge["from"] = json!(from);
        edge["to"] = json!(to);
        if let Some(name) = first(e, &["label", "name", "text", "title", "message"])
            .map(clean)
            .filter(|s| !s.trim().is_empty())
        {
            if name != text(e, "label") {
                note("연결 이름 변환");
            }
            edge["label"] = json!(name);
        } else if e.get("label").is_some() {
            edge.as_object_mut().unwrap().remove("label");
            note("연결 이름 제외");
        }
        edges.push(edge);
    }
    let mut tree_edges = vec![];
    for (index, parent) in parents {
        if let Some(id) = parent.as_deref().and_then(|key| resolved.get(key)) {
            nodes[index]["parent"] = json!(id);
            tree_edges.push(json!({"from":id,"to":nodes[index]["id"]}));
        } else {
            nodes[index].as_object_mut().unwrap().remove("parent");
            note("상위 항목 누락·중복 연결 제외");
        }
    }
    // Prefer an original diagram mode whenever the normalized fields account
    // for every direct link and parent. Do not invent a time or a cardinality.
    let hierarchical = matches!(kind, "tree" | "waterfall");
    let mut page = None;
    if !node_key.is_empty()
        && (!edge_key.is_empty() || edges.is_empty())
        && (hierarchical || tree_edges.is_empty())
    {
        let mut doc = json!({"diagram_type":kind,"meta":{"title":title},node_key:&nodes});
        for key in ["unit", "evidence"] {
            if let Some(v) = d["meta"].get(key) {
                doc["meta"][key] = v.clone();
            }
        }
        for key in ["lanes", "stages"] {
            if let Some(v) = d.get(key) {
                doc[key] = v.clone();
            }
        }
        if !edge_key.is_empty() {
            doc[edge_key] = json!(&edges);
        }
        page = import(&doc.to_string()).ok();
    }
    if page.is_none() {
        warnings.push("일반 흐름도 변환 · 배치·세부 속성 원본 보존".into());
        for node in &mut nodes {
            node.as_object_mut().unwrap().remove("lane");
            for &key in super::PROPERTIES {
                if let Some(s) = node[key].as_str() {
                    let short = clean(s);
                    if short.trim().is_empty() {
                        node.as_object_mut().unwrap().remove(key);
                    } else {
                        node[key] = json!(short);
                    }
                }
            }
        }
        edges.extend(tree_edges);
        if edges.len() > 512 {
            return Err("복구 가능한 연결 512개 초과".into());
        }
        let doc =
            json!({"diagram_type":"workflow","meta":{"title":title},"nodes":nodes,"edges":edges});
        page = Some(import(&doc.to_string())?);
    }
    let mut page = page.unwrap();
    warnings.extend(
        counts
            .into_iter()
            .map(|(reason, n)| format!("{reason} {n}개")),
    );
    page.warnings = warnings;
    Ok(page)
}
