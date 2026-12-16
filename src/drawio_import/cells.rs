//! Convert external cells to the general graph grammar. No HTML, URI, style
//! fragment or foreign identifier is interpolated as executable source.
use super::{INVALID, Page, attrs, patch::Slot, reader};
use quick_xml::{escape::unescape, events::Event};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

pub(super) const LIMIT: &str = "한 페이지의 Flow 범위(노드 256개, 연결 512개, 그룹 64개)를 초과했습니다. 원본에서 페이지를 나누세요.";

struct Cell {
    id: String,
    parent: String,
    value: String,
    style: String,
    kind: String,
    edge: bool,
    from: String,
    to: String,
    return_name: Option<String>,
    slot: Option<Slot>,
}

impl Cell {
    fn option(&self, key: &str) -> Option<&str> {
        self.style.split(';').rev().find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            (k == key).then_some(v)
        })
    }

    fn shape(&self) -> &str {
        self.option("shape").unwrap_or_else(|| {
            self.style
                .split(';')
                .next()
                .filter(|s| !s.contains('='))
                .unwrap_or("")
        })
    }

    fn label(&self) -> String {
        let mut raw = self.value.clone();
        if self.option("html") == Some("1") {
            let mut text = String::new();
            let mut tag = false;
            for c in raw.chars() {
                match c {
                    '<' => {
                        tag = true;
                        text.push(' ');
                    }
                    '>' if tag => tag = false,
                    _ if !tag => text.push(c),
                    _ => (),
                }
            }
            raw = text.replace("&nbsp;", " ");
            if let Ok(value) = unescape(&raw) {
                raw = value.into_owned()
            }
        }
        raw.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn node_kind(&self) -> &str {
        match self.kind.as_str() {
            "start" | "end" | "decision" | "document" | "database" | "process" | "io"
            | "subprocess" => &self.kind,
            _ => match self.shape() {
                "rhombus" | "diamond" => "decision",
                "cylinder" | "cylinder3" => "database",
                "document" => "document",
                "parallelogram" => "io",
                "process" => "subprocess",
                _ => "task",
            },
        }
    }

    fn plain_label(&self, xml: &str) -> Option<Slot> {
        if self.option("placeholders").is_some_and(|v| v != "0") {
            return None;
        }
        let slot = self.slot.clone()?;
        let label = self.label();
        match self.option("html") {
            Some("1") => slot.html(xml, &label),
            None | Some("0") if self.value == label => Some(slot),
            _ => None,
        }
    }
}

fn cells(xml: &str, recover: bool, warnings: &mut Vec<String>) -> Result<Vec<Cell>, String> {
    let mut r = reader(xml);
    let mut depth = 0;
    let mut model = false;
    let mut root = false;
    let mut wrapper = None;
    let mut ids = HashSet::new();
    let mut duplicate = HashSet::new();
    let mut missing = 0;
    let mut out = vec![];
    loop {
        match r.read_event().map_err(|_| INVALID)? {
            Event::Start(e) => {
                depth += 1;
                let mut values = attrs(&e)?;
                let mut get = |key: &str| values.remove(key.as_bytes());
                match (depth, e.local_name().as_ref()) {
                    (1, b"mxGraphModel") if !model => model = true,
                    (2, b"root") if !root => root = true,
                    (3, b"object" | b"UserObject" | b"userObject") => {
                        let label = get("label");
                        let slot = label.as_ref().and_then(|_| Slot::at(xml, &e, b"label"));
                        wrapper = Some((get("id"), label, slot, get("placeholders")));
                    }
                    (3 | 4, b"mxCell") if depth == 3 || wrapper.is_some() => {
                        let (wrapper_id, label, outer, placeholders) =
                            wrapper.take().unwrap_or_default();
                        let id = wrapper_id.or(get("id")).unwrap_or_default();
                        if id.is_empty() {
                            if !recover {
                                return Err("ID가 없는 셀입니다.".into());
                            }
                            missing += 1;
                        } else if !ids.insert(id.clone()) {
                            if !recover {
                                return Err("셀 ID가 중복되었습니다.".into());
                            }
                            duplicate.insert(id.clone());
                        }
                        let edge = get("edge").as_deref() == Some("1");
                        let vertex = get("vertex").as_deref() == Some("1");
                        if edge && vertex {
                            return Err(INVALID.into());
                        }
                        if edge || vertex {
                            let value = get("value");
                            let slot = if placeholders.is_some_and(|v| v != "0")
                                || get("placeholders").is_some_and(|v| v != "0")
                            {
                                None
                            } else if depth == 3 {
                                Slot::at(xml, &e, b"value")
                            } else if value.as_deref().is_none_or(str::is_empty) {
                                outer
                            } else {
                                None
                            };
                            out.push(Cell {
                                id,
                                parent: get("parent").unwrap_or_default(),
                                value: label.or(value).unwrap_or_default(),
                                kind: get("data-kind").unwrap_or_default(),
                                style: get("style").unwrap_or_default(),
                                edge,
                                from: get("source").unwrap_or_default(),
                                to: get("target").unwrap_or_default(),
                                return_name: get("data-return-name"),
                                slot,
                            });
                        }
                    }
                    (1, _)
                    | (_, b"mxCell" | b"root" | b"mxGraphModel" | b"diagram" | b"mxfile") => {
                        return Err(INVALID.into());
                    }
                    _ => {
                        super::extension(&mut r)?;
                        depth -= 1;
                    }
                }
            }
            Event::End(_) => {
                if depth == 3 {
                    wrapper = None;
                }
                depth -= 1;
            }
            Event::Eof if root && depth == 0 => break,
            Event::Comment(_) => (),
            Event::Text(_) | Event::CData(_) if depth >= 4 => (),
            _ => return Err(INVALID.into()),
        }
    }
    if missing > 0 || !duplicate.is_empty() {
        // Reserve dangling references too. A temporary ID must never turn
        // an unresolved edge or parent into an apparently valid one.
        for c in &out {
            ids.extend([c.from.clone(), c.to.clone(), c.parent.clone()]);
        }
        let mut next = 0;
        let mut renamed = 0;
        for c in &mut out {
            if !c.id.is_empty() && !duplicate.contains(&c.id) {
                continue;
            }
            loop {
                next += 1;
                let id = format!("recovered{next}");
                if ids.insert(id.clone()) {
                    c.id = id;
                    break;
                }
            }
            c.parent.clear();
            c.slot = None;
            renamed += 1;
        }
        if !duplicate.is_empty() {
            warnings.push(format!("중복 ID {}개 · 원본 보존", duplicate.len()));
        }
        if missing > 0 {
            warnings.push(format!("ID 누락 셀 {missing}개 · 원본 보존"));
        }
        if renamed > 0 {
            warnings.push(format!("셀 {renamed}개 임시 ID 부여"));
        }
    }
    Ok(out)
}

// A numbered return is one logical edge. Resolve only an intact exported
// pill, its matching destination badge and the single edge still using it.
fn resolve_returns(all: &mut Vec<Cell>, warnings: &mut Vec<String>) {
    let helper =
        |c: &Cell| c.id.starts_with("mumu:return:") || c.id.starts_with("mumu:destination:");
    if !all.iter().any(helper) {
        return;
    }
    let mut index = HashMap::new();
    let mut uses = HashMap::new();
    for (i, c) in all.iter().enumerate() {
        index.insert(c.id.as_str(), i);
        for key in [&c.from, &c.to, &c.parent] {
            *uses.entry(key.as_str()).or_insert(0) += 1;
        }
    }
    let mut resolved = HashSet::new();
    let mut links = vec![];
    for pill in all.iter() {
        let Some(id) = pill.id.strip_prefix("mumu:return:") else {
            continue;
        };
        let Some((_, to)) = id.strip_prefix("edge:").and_then(|key| key.split_once(':')) else {
            continue;
        };
        let Some((to, ordinal)) = to.split_once(':') else {
            continue;
        };
        if !valid_id(to) || !matches!(ordinal.parse::<usize>(), Ok(1..=512)) {
            continue;
        }
        let badge_id = format!("mumu:destination:{to}");
        let (Some(&edge), Some(&target), Some(&badge)) =
            (index.get(id), index.get(to), index.get(badge_id.as_str()))
        else {
            continue;
        };
        let marker = &all[badge];
        let Ok(number @ 1..=256) = marker.value.parse::<usize>() else {
            continue;
        };
        let name = pill.return_name.as_ref().unwrap_or(&all[target].value);
        if !pill.edge
            && pill.parent == "1"
            && !marker.edge
            && marker.parent == to
            && !all[target].edge
            && all[edge].edge
            && all[edge].to == pill.id
            && uses.get(pill.id.as_str()) == Some(&1)
            && !uses.contains_key(marker.id.as_str())
            && marker.value == format!("{number:02}")
            && pill.value == format!("↩ {number:02}  {name}")
        {
            resolved.extend([pill.id.clone(), badge_id]);
            links.push((edge, to.to_owned()));
        }
    }
    for (edge, target) in links {
        all[edge].to = target;
    }
    all.retain(|c| !resolved.contains(&c.id));
    if all.iter().any(helper) {
        warnings.push("수정되거나 연결이 달라진 복귀 표시는 별도 도형으로 유지했습니다.".into());
    }
}

fn quote(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 64
        && id
            .chars()
            .enumerate()
            .all(|(i, c)| c == '_' || c.is_alphabetic() || i > 0 && c.is_numeric())
}

fn write_node(out: &mut String, c: &Cell, id: &str, name: &str, group: Option<&String>) {
    write!(out, "    {} {id} {}", c.node_kind(), quote(name)).unwrap();
    if let Some(parent) = group {
        write!(out, " in {parent}").unwrap();
    }
    out.push('\n');
    let shape = c.shape();
    if shape.starts_with("mxgraph.")
        && shape.len() <= 128
        && shape.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
    {
        writeln!(out, "    shape {id} {}", quote(shape)).unwrap();
    }
    let [bg, stroke, fg] = ["fillColor", "strokeColor", "fontColor"]
        .map(|key| c.option(key).filter(|v| crate::is_color(v)));
    if bg.is_some() || stroke.is_some() || fg.is_some() {
        writeln!(
            out,
            "    style {id} \"{}\" \"{}\" \"{}\"",
            bg.unwrap_or("#ffffff"),
            stroke.unwrap_or("#6c8ebf"),
            fg.unwrap_or("#263e59")
        )
        .unwrap();
    }
}

pub(super) fn convert(
    page: &mut Page,
    xml: &str,
    recover: bool,
) -> Result<Vec<Option<Slot>>, String> {
    let mut all = cells(xml, recover, &mut page.warnings)?;
    resolve_returns(&mut all, &mut page.warnings);
    let mut slots = vec![];
    let edges: Vec<_> = all.iter().filter(|c| c.edge).collect();
    let connected: HashSet<_> = edges.iter().flat_map(|c| [&c.from, &c.to]).collect();
    let parents: HashSet<_> = all.iter().map(|c| &c.parent).collect();
    let edge_ids: HashSet<_> = edges.iter().map(|c| &c.id).collect();
    let mut attached: HashMap<&String, Vec<&Cell>> = HashMap::new();
    let mut groups = HashMap::new();
    let mut nodes = HashMap::new();
    let mut taken: HashSet<String> = all
        .iter()
        .filter(|c| valid_id(&c.id))
        .map(|c| c.id.clone())
        .collect();
    let mut counter = 0;
    for c in all.iter().filter(|c| !c.edge) {
        if edge_ids.contains(&c.parent) && !connected.contains(&c.id) {
            attached.entry(&c.parent).or_default().push(c);
            continue;
        }
        let is_group = parents.contains(&c.id)
            && !connected.contains(&c.id)
            && matches!(c.shape(), "group" | "swimlane" | "container" | "");
        let id = if valid_id(&c.id) {
            c.id.clone()
        } else {
            loop {
                counter += 1;
                let candidate = format!("cell{counter}");
                if taken.insert(candidate.clone()) {
                    break candidate;
                }
            }
        };
        (if is_group { &mut groups } else { &mut nodes }).insert(&c.id, id);
    }
    if nodes.len() > 256 || edges.len() > 512 || groups.len() > 64 {
        return Err(LIMIT.into());
    }
    if all.is_empty() || recover && nodes.is_empty() {
        if all.is_empty() && page.warnings.is_empty() {
            page.warnings.push("빈 페이지".into());
        } else {
            page.warnings
                .push("변환 가능한 도형 없음 · 원본 보존".into());
            if !edges.is_empty() {
                page.warnings
                    .push(format!("연결 대상 불명확 · 선 {}개 제외", edges.len()));
            }
        }
        return Ok(slots);
    }
    let mut shortened = 0;
    let mut fit = |mut text: String| {
        if recover && text.chars().nth(200).is_some() {
            text = text.chars().take(199).collect();
            text.push('…');
            shortened += 1;
        }
        text
    };
    let mut out = format!("flow {} {{\n", quote(&fit(page.name.clone())));
    let mut anonymous = 0;
    // Preserve XML order within groups, vertices and edges.
    for map in [&groups, &nodes] {
        for c in &all {
            let Some(id) = map.get(&c.id) else {
                continue;
            };
            slots.push(c.plain_label(xml));
            let mut name = fit(c.label());
            if name.is_empty() {
                name = id.clone();
                anonymous += 1;
            }
            if groups.contains_key(&c.id) {
                let kind = if c.shape() == "swimlane" {
                    "lane"
                } else {
                    "group"
                };
                writeln!(out, "    {kind} {id} {}", quote(&name)).unwrap();
            } else {
                write_node(&mut out, c, id, &name, groups.get(&c.parent));
            }
        }
    }
    let mut skipped = 0;
    for e in edges {
        let (Some(mut from), Some(mut to)) = (nodes.get(&e.from), nodes.get(&e.to)) else {
            skipped += 1;
            continue;
        };
        if e.option("endArrow") == Some("none")
            && e.option("startArrow").is_some_and(|s| s != "none")
        {
            std::mem::swap(&mut from, &mut to);
        }
        write!(out, "    {from} -> {to}").unwrap();
        let mut labels = vec![e.label()];
        let attached = attached.remove(&e.id).unwrap_or_default();
        slots.push(match attached.as_slice() {
            [] => e.plain_label(xml),
            [only] if e.value.is_empty() => only.plain_label(xml),
            _ => None,
        });
        labels.extend(attached.iter().map(|child| child.label()));
        labels.retain(|s| !s.is_empty());
        if !labels.is_empty() {
            write!(out, " {}", quote(&fit(labels.join(" ")))).unwrap();
        }
        if matches!(e.kind.as_str(), "conditional" | "default") {
            write!(out, " as {}", e.kind).unwrap();
        }
        out.push('\n');
    }
    out.push_str("}\n");
    crate::parse(&out).map_err(|e| format!("변환한 Flow · {e}"))?;
    page.flow = out;
    if shortened > 0 {
        page.warnings
            .push(format!("긴 문구 {shortened}개 축약 · 원본 보존"));
    }
    page.warnings
        .push("Flow 자동 배치 · 좌표·중첩·특수 도형·화살표·서식·링크·속성 일부 미반영".into());
    if anonymous > 0 {
        page.warnings
            .push(format!("이름 없는 도형 {anonymous}개 · ID 표시"));
    }
    if skipped > 0 {
        page.warnings
            .push(format!("연결 대상 불명확 · 선 {skipped}개 제외"));
    }
    Ok(slots)
}
