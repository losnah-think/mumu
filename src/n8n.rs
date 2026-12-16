//! Project the main control paths of an n8n export to editable Flow.
//! Names resolve local references only. Do not retain settings, credentials,
//! expressions, code or metadata in the generated document or error messages.
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt::{self, Write},
};

#[derive(Deserialize)]
struct Node {
    name: String,
    r#type: String,
    #[serde(default)]
    disabled: bool,
}
#[derive(Deserialize)]
struct Target {
    node: String,
    r#type: String,
    // Validate the destination socket without treating it as a control edge.
    #[serde(rename = "index")]
    _index: u32,
}
type Ports = BTreeMap<String, Vec<Option<Vec<Target>>>>;

#[derive(Deserialize)]
struct Workflow {
    nodes: Vec<Node>,
    #[serde(deserialize_with = "connections")]
    connections: Vec<(String, Ports)>,
}
#[derive(Deserialize)]
struct Wrapper {
    workflow: Workflow,
}

// Preserve source order, including connection objects with numeric node names.
fn connections<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, Ports)>, D::Error> {
    struct Ordered;
    impl<'de> Visitor<'de> for Ordered {
        type Value = Vec<(String, Ports)>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("n8n connections")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let mut sources = Vec::new();
            while let Some(entry) = map.next_entry()? {
                sources.push(entry);
            }
            Ok(sources)
        }
    }
    d.deserialize_map(Ordered)
}

pub fn import(input: &str) -> Result<String, String> {
    if input.len() > crate::drawio_import::MAX_BYTES {
        return Err("n8n 입력은 8 MiB 이하여야 합니다.".into());
    }
    let text = input.trim_start_matches('\u{feff}');
    let data: Workflow = serde_json::from_str(text)
        .or_else(|_| serde_json::from_str::<Wrapper>(text).map(|w| w.workflow))
        .map_err(|_| "n8n JSON의 nodes와 connections를 확인하세요.")?;
    let mut names = HashMap::new();
    let mut kinds = Vec::new();
    for n in &data.nodes {
        if n.r#type == "n8n-nodes-base.stickyNote" {
            continue;
        }
        if n.disabled {
            return Err("비활성 단계가 포함된 n8n 워크플로는 지원하지 않습니다.".into());
        }
        if n.name.trim().is_empty() || names.insert(n.name.as_str(), kinds.len()).is_some() {
            return Err("n8n 단계 이름이 비어 있거나 중복됩니다.".into());
        }
        let (_, kind) = n
            .r#type
            .rsplit_once('.')
            .ok_or("n8n 단계 유형을 확인하세요.")?;
        if kind.is_empty()
            || kind.len() > 64
            || !kind
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err("지원하지 않는 n8n 단계 유형입니다.".into());
        }
        kinds.push(kind);
    }
    let count = kinds.len();
    if !(1..=256).contains(&count) {
        return Err("n8n 단계는 1~256개까지 지원합니다.".into());
    }
    let mut seen = HashSet::new();
    let mut incoming = vec![false; count];
    let mut outgoing = vec![0; count];
    let mut slots = vec![HashSet::new(); count];
    let mut edges = Vec::new();
    let unknown = "n8n 연결의 출발 또는 도착 단계가 없습니다.";
    for (name, ports) in data.connections {
        let &i = names.get(name.as_str()).ok_or(unknown)?;
        if !seen.insert(i) {
            return Err("n8n 연결의 출발 단계가 중복됩니다.".into());
        }
        for (port, branches) in ports {
            for (slot, targets) in branches.into_iter().enumerate() {
                for to in targets.unwrap_or_default() {
                    if port != "main" || to.r#type != "main" {
                        return Err(
                            "n8n의 main 연결만 지원합니다. 다른 연결이 포함되어 있습니다.".into(),
                        );
                    }
                    let &j = names.get(to.node.as_str()).ok_or(unknown)?;
                    if edges.len() >= 512 {
                        return Err("n8n 연결은 512개까지 지원합니다.".into());
                    }
                    incoming[j] = true;
                    outgoing[i] += 1;
                    slots[i].insert(slot);
                    edges.push((i, j, slot));
                }
            }
        }
    }
    let mut s = String::from("flow \"n8n\" {\n    direction down\n");
    for (i, kind) in kinds.iter().enumerate() {
        let role = if !incoming[i] {
            "start"
        } else if outgoing[i] == 0 {
            "end"
        } else if slots[i].len() > 1 || matches!(*kind, "if" | "switch") {
            "decision"
        } else {
            "task"
        };
        let id = i + 1;
        writeln!(s, "    {role} n{id} \"{id:02} {kind}\"").unwrap();
    }
    for (i, j, slot) in edges {
        write!(s, "    n{} -> n{}", i + 1, j + 1).unwrap();
        if kinds[i] == "if" && slot < 2 {
            write!(s, " when \"{}\"", slot == 0).unwrap();
        } else if slots[i].len() > 1 || slot != 0 {
            write!(s, " when \"out {slot}\"").unwrap();
        } else if outgoing[i] > 1 {
            s.push_str(" when \"fan 0\"");
        }
        s.push('\n');
    }
    s.push_str("}\n");
    crate::parse(&s).map_err(|e| e.to_string())?;
    Ok(s)
}
