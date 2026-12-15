//! Migrate a known graph into an editable draft. The original stays authoritative.
use crate::{Kind, drawio_import::Page, parse, parser, source, standalone};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

pub fn to_flow(input: &str) -> Result<Page, String> {
    source::validate_size(input)?;
    let lang = source::format(input);
    if lang == "flow" {
        return Err("Mermaid·PlantUML 원문 필요".into());
    }
    let analysis = super::analyze(lang, input)?;
    if !analysis.partial
        && let Ok(simple) = graph(input)
    {
        return Ok(simple);
    }
    super::view::convert(input, lang, analysis)
}

fn graph(input: &str) -> Result<Page, String> {
    source::validate_size(input)?;
    let lang = source::format(input);
    if lang == "flow" {
        return Err("Mermaid 또는 PlantUML 원문을 선택하세요.".into());
    }
    if lang == "plantuml" {
        let rows = input.trim_start_matches('\u{feff}').lines().map(str::trim);
        if rows.clone().filter(|s| s.starts_with("@start")).count() != 1
            || rows.into_iter().any(|s| {
                s.split_whitespace().next() == Some("newpage")
                    || s.starts_with('!') && !s.starts_with("!theme ")
            })
        {
            return Err("전처리 또는 다중 페이지 · 원문 분리 필요".into());
        }
    }
    let mut warnings = standalone::render(lang, input)?.unsupported;
    let a = super::analyze(lang, input)?;
    if a.partial {
        warnings.push("구조 일부 생략 · 분기·그룹·주석 대조 필요".into());
    }
    let d = a.project().ok_or("그래프 추출 불가 · 원문 유지")?;
    let kind = match d.kind {
        Kind::Tree | Kind::Mindmap | Kind::Timeline | Kind::Waterfall => Kind::Flow,
        kind => kind,
    };
    let (nodes, edges) = parser::vocabulary(kind);
    let quoted = |s: &str| serde_json::to_string(s).unwrap();
    let mut out = format!(
        "{} {} {{\n",
        serde_json::to_value(kind).unwrap().as_str().unwrap(),
        quoted(&d.title)
    );
    if matches!(d.direction.as_str(), "up" | "down" | "left" | "right") && kind != Kind::Sequence {
        writeln!(out, "    direction {}", d.direction).unwrap();
    }
    let mut used: HashSet<_> = d
        .nodes
        .iter()
        .map(|n| n.id.clone())
        .chain(d.groups.iter().map(|g| g.id.clone()))
        .collect();
    let mut serial = 0;
    let mut allocate = |key: &str| {
        if let Ok(id) = parser::id(key, 1) {
            return id;
        }
        loop {
            serial += 1;
            let name = format!("item{serial}");
            if used.insert(name.clone()) {
                return name;
            }
        }
    };
    let mut groups = HashMap::new();
    for g in &d.groups {
        let id = allocate(&g.id);
        let name = if g.kind == "lane" { "lane" } else { "group" };
        writeln!(out, "    {name} {id} {}", quoted(&g.label)).unwrap();
        groups.insert(&g.id, id);
    }
    let mut ids = HashMap::new();
    let mut simplified = kind != d.kind;
    let mut original_only = 0;
    for n in &d.nodes {
        let id = if groups.values().any(|key| key == &n.id) {
            allocate("")
        } else {
            allocate(&n.id)
        };
        let node = if nodes.split_whitespace().any(|k| k == n.kind) {
            &n.kind
        } else {
            simplified = true;
            nodes
                .split_whitespace()
                .find(|k| *k == "task")
                .or_else(|| nodes.split_whitespace().next())
                .ok_or("옮길 수 없는 노드 유형입니다.")?
        };
        write!(out, "    {node} {id} {}", quoted(&n.label)).unwrap();
        if let Some(g) = &n.group {
            write!(out, " in {}", groups[g]).unwrap();
        }
        out.push('\n');
        if id != n.id {
            writeln!(out, "    property {id} original_id {}", quoted(&n.id)).unwrap();
        }
        if node != n.kind && !n.kind.is_empty() {
            writeln!(out, "    property {id} original_kind {}", quoted(&n.kind)).unwrap();
        }
        if let Some((bg, border, fg)) = n.palette() {
            writeln!(out, "    style {id} \"{bg}\" \"{border}\" \"{fg}\"").unwrap();
        }
        // Dotted keys are internal renderer directives. Never interpret them as
        // user properties, or allow a foreign document to supply a source ID.
        for (key, value) in &n.properties {
            if key == "flow.style" && n.palette().is_some() {
                continue;
            }
            if parser::id(key, 1).is_ok()
                && !matches!(
                    key.as_str(),
                    "original_id"
                        | "original_kind"
                        | "original_shape"
                        | "__proto__"
                        | "constructor"
                        | "prototype"
                        | "owner"
                        | "fields"
                        | "source_line"
                )
                && !value.trim().is_empty()
                && value.chars().count() <= 200
                && !value.chars().any(char::is_control)
                && n.properties.len() <= 21
            {
                writeln!(out, "    property {id} {key} {}", quoted(value)).unwrap();
            } else {
                original_only += 1;
            }
        }
        if let Some(shape) = &n.shape {
            if parser::shape_name(shape) {
                writeln!(out, "    shape {id} {}", quoted(shape)).unwrap();
            } else {
                if !shape.trim().is_empty()
                    && shape.chars().count() <= 200
                    && !shape.chars().any(char::is_control)
                {
                    writeln!(out, "    property {id} original_shape {}", quoted(shape)).unwrap();
                }
                simplified = true;
            }
        }
        for detail in &n.details {
            writeln!(out, "    field {id} {}", quoted(detail)).unwrap();
        }
        ids.insert(&n.id, id);
    }
    for e in &d.edges {
        write!(out, "    {} -> {}", ids[&e.from], ids[&e.to]).unwrap();
        if !e.label.is_empty() || kind == Kind::Sequence {
            write!(out, " {}", quoted(&e.label)).unwrap();
        }
        if e.kind != "normal" {
            if edges.split_whitespace().any(|k| k == e.kind) {
                write!(out, " as {}", e.kind).unwrap();
            } else {
                simplified = true;
            }
        }
        out.push('\n');
    }
    out.push_str("}\n");
    let restored = parse(&out).map_err(|e| format!("Flow로 변환할 수 없습니다. {e}"))?;
    if restored.nodes.len() != d.nodes.len()
        || restored.edges.len() != d.edges.len()
        || d.nodes
            .iter()
            .zip(&restored.nodes)
            .any(|(a, b)| ids[&a.id] != b.id || a.label != b.label || a.details != b.details)
        || d.edges
            .iter()
            .zip(&restored.edges)
            .any(|(a, b)| ids[&a.from] != b.from || ids[&a.to] != b.to || a.label != b.label)
    {
        return Err("노드나 연결이 일치하지 않아 변환을 중단했습니다.".into());
    }
    if original_only > 0 {
        warnings.push(format!(
            "원문 전용 속성 {original_only}개 · 원문 페이지 보존"
        ));
    }
    if restored.direction != d.direction {
        warnings.push("배치 방향 변경".into());
    }
    if simplified {
        warnings.push("도형·관계 유형 단순화".into());
    }
    warnings.push("그래프 기반 변환 · 원문 서식·배치 대조 필요".into());
    Ok(Page {
        name: d.title,
        flow: out,
        warnings,
    })
}
