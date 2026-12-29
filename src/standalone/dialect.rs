use super::*;
use crate::{Diagram, Edge, Kind, Node};
use std::collections::HashSet;

/// Normalize multiline Markdown labels without modifying the stored text.
pub(super) fn join_markdown(source: &str) -> Result<String, String> {
    if !source.contains("\"`") {
        return Ok(source.into());
    }
    let mut open = false;
    let mut result = String::new();
    for line in source.lines() {
        if !result.is_empty() {
            result.push(if open { ' ' } else { '\n' });
        }
        result.push_str(if open { line.trim_start() } else { line });
        let mut remaining = line;
        while let Some((_, next)) = remaining.split_once(if open { "`\"" } else { "\"`" }) {
            open = !open;
            remaining = next;
        }
    }
    if open {
        return Err("Markdown 표시 문구를 닫아 주세요.".into());
    }
    if source.ends_with('\n') {
        result.push('\n');
    }
    Ok(result)
}
#[derive(Default)]
pub(super) struct Plant {
    pub source: String,
    pub partial: bool,
    links: HashSet<usize>,
    targets: HashSet<String>,
    business: HashSet<usize>,
}

impl Plant {
    pub fn has_links(&self) -> bool {
        !self.links.is_empty() || !self.targets.is_empty()
    }

    pub fn apply(&self, d: &mut Diagram) {
        for node in &mut d.nodes {
            if self.business.contains(&node.line)
                && matches!(node.kind.as_str(), "person" | "usecase")
            {
                node.properties.insert("ink.business".into(), "true".into());
            }
            if self.links.contains(&node.line) || self.targets.contains(&node.id) {
                node.properties.insert("ink.link".into(), "inert".into());
            }
        }
    }
}

// Consume one target including optional quoted path and {tooltip}. Neither the
// target nor the tooltip is a label or a resource for the renderer to open.
fn caption(spec: &str) -> Option<&str> {
    let spec = spec.trim();
    let mut quoted = false;
    let mut tip = 0usize;
    for (idx, ch) in spec.char_indices() {
        match ch {
            '"' if tip == 0 => quoted = !quoted,
            '{' if !quoted => tip += 1,
            '}' if !quoted => tip = tip.saturating_sub(1),
            c if c.is_whitespace() && tip == 0 && !quoted => return Some(spec[idx..].trim()),
            _ => {}
        }
    }
    None
}

pub(super) fn plant(text: &str) -> Option<Plant> {
    let mut result = Plant::default();
    let mut changed = false;
    let data = text.starts_with("@startjson") || text.starts_with("@startyaml");
    for (i, line) in text.lines().enumerate() {
        let mut s = line;
        let mut normalized = String::new();
        if let Some((name, _)) = s
            .trim_start()
            .strip_prefix("url of ")
            .and_then(|v| v.split_once(" is "))
        {
            result
                .targets
                .insert(name.trim().trim_matches('"').to_owned());
            result.source.push('\n');
            changed = true;
            continue;
        }
        while let Some((left, link)) = s.split_once("[[") {
            // Nested arrays in data diagrams are literal structure.
            if data && !link.starts_with("http://") && !link.starts_with("https://") {
                normalized.push_str(left);
                normalized.push_str("[[");
                s = link;
                continue;
            }
            let member = link.starts_with('[');
            let Some((spec, tail)) = link.split_once(if member { "]]]" } else { "]]" }) else {
                break;
            };
            normalized.push_str(left);
            let prefix = normalized.trim_start();
            let inline = prefix.is_empty()
                || prefix.starts_with("title ")
                || prefix.starts_with('*')
                || prefix.starts_with(':') && !prefix.contains(';')
                || prefix.contains(" : ")
                || prefix.chars().filter(|c| *c == '"').count() % 2 == 1
                || !tail.trim().is_empty() && !tail.trim_start().starts_with(':');
            if inline && !member {
                normalized.push_str(caption(spec).filter(|s| !s.is_empty()).unwrap_or("↗"));
            }
            result.links.insert(i + 1);
            s = tail;
            changed = true;
        }
        normalized.push_str(s);
        let mut row = normalized.trim_end().to_string();
        let trimmed = row.trim_start();
        if trimmed.starts_with("usecase/ ") || trimmed.starts_with("actor/ ") {
            row = trimmed.replacen("/ ", " ", 1);
            result.business.insert(i + 1);
            changed = true;
        } else if let Some((label, suffix)) =
            trimmed.split_once(if trimmed.starts_with(':') { ":/" } else { ")/" })
            && (trimmed.starts_with(':') || trimmed.starts_with('('))
            && (suffix.is_empty() || suffix.starts_with(" as "))
        {
            let end = if trimmed.starts_with(':') { ':' } else { ')' };
            row = format!("{label}{end}{suffix}");
            result.business.insert(i + 1);
            changed = true;
        }
        if row.trim_start().starts_with("class ") && row.contains("::") && !row.contains('"') {
            row = row.replace("::", "_");
            result.partial = true;
            changed = true;
        }
        writeln!(result.source, "{row}").unwrap();
    }
    changed.then_some(result)
}

pub(super) fn archimate(text: &str) -> Result<Output, String> {
    // Interpret the common declarative ArchiMate calls in Rust. No file is read.
    let mut d = Diagram {
        kind: Kind::Architecture,
        title: "ArchiMate".into(),
        direction: "down".into(),
        theme: "default".into(),
        isometric: false,
        view: None,
        groups: vec![],
        nodes: vec![],
        edges: vec![],
    };
    let mut ids = HashSet::new();
    for (line, raw) in text.lines().enumerate() {
        let row = raw.trim();
        if row == "left to right direction" {
            d.direction = "right".into();
        }
        let Some((call, args)) = row.strip_suffix(')').and_then(|s| s.split_once('(')) else {
            continue;
        };
        let mut pieces = args.splitn(3, ',').map(|v| v.trim().trim_matches('"'));
        let (Some(id), Some(label)) = (pieces.next(), pieces.next()) else {
            continue;
        };
        if call.starts_with("Rel_") {
            let kind = if call.contains("Composition") {
                "composition"
            } else if call.contains("Aggregation") {
                "aggregation"
            } else if call.contains("Association") {
                "association"
            } else {
                "normal"
            };
            d.edges.push(Edge {
                kind: kind.into(),
                from: id.into(),
                to: label.into(),
                label: pieces.next().unwrap_or("").into(),
                line: line + 1,
            });
        } else if call.contains('_') && ids.insert(id) {
            let kind = if call.contains("Stakeholder") || call.contains("Actor") {
                "person"
            } else if call.contains("Service") {
                "service"
            } else {
                "component"
            };
            d.nodes.push(Node {
                id: id.into(),
                label: label.into(),
                kind: kind.into(),
                line: line + 1,
                owner: None,
                pos: None,
                group: None,
                source: None,
                shape: None,
                properties: Default::default(),
                details: vec![call.replace('_', " ")],
            });
        }
    }
    for edge in &d.edges {
        for id in [&edge.from, &edge.to] {
            if ids.insert(id.as_str()) {
                d.nodes.push(Node {
                    id: id.clone(),
                    label: id.clone(),
                    kind: "interface".into(),
                    line: edge.line,
                    owner: None,
                    pos: None,
                    group: None,
                    source: None,
                    shape: None,
                    properties: Default::default(),
                    details: vec![],
                });
            }
        }
    }
    if d.nodes.is_empty() || d.nodes.len() > 2048 || d.edges.len() > 4096 {
        return Err("ArchiMate 요소 수를 확인하세요.".into());
    }
    Ok(Output {
        svg: crate::render::annotated(
            &d,
            text.lines().find_map(|s| s.trim().strip_prefix("title ")),
            &[],
        ),
        unsupported: vec![
            "ArchiMate 기본 요소와 관계만 표시합니다. 포함 파일이나 매크로를 실행하지 않습니다."
                .into(),
        ],
    })
}

// Structural relations with decorations such as crow's feet or port symbols.
// Use entered identifiers verbatim and retain the exact role as a caption.
pub(super) fn relations(text: &str) -> Option<Result<Output, String>> {
    let mut lines = String::new();
    let mut nodes = HashSet::new();
    let mut edges = Vec::new();
    for row in text.lines().map(str::trim) {
        if row.starts_with(['@', '\''])
            || row.starts_with("label ")
            || row.starts_with("skinparam ")
            || row == "left to right direction"
            || row.is_empty()
        {
            continue;
        }
        let mut words = row.split_whitespace();
        let (a, link, b) = (words.next()?, words.next()?, words.next()?);
        if !(link.contains('-') || link.contains(".."))
            || !link.chars().all(|c| "-.<>{}x^#0+)|o(".contains(c))
            || link.contains('>')
            || link.contains('<')
        {
            return None;
        }
        for node in [a, b] {
            if !node.starts_with(char::is_alphabetic)
                || !node.chars().all(|c| c.is_alphanumeric() || c == '_')
            {
                return None;
            }
            if nodes.insert(node) {
                writeln!(lines, "  entity {node} {}", serde_json::json!(node)).unwrap();
            }
        }
        let kind = match (link.starts_with('}'), link.ends_with('{')) {
            (true, true) => "many_to_many",
            (true, false) => "many_to_one",
            (false, true) => "one_to_many",
            _ => "one_to_one",
        };
        let caption = row
            .split_once(':')
            .map(|(_, s)| s.trim().trim_matches('"').trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(link);
        edges.push(format!(
            "  {a} -> {b} {} as {kind}",
            serde_json::json!(caption)
        ));
    }
    if edges.is_empty() {
        return None;
    }
    let er = edges.iter().any(|l| l.contains('|'));
    let source = if er {
        format!("erd \"Relationships\" {{\n{lines}{}\n}}", edges.join("\n"))
    } else {
        let relations = edges
            .iter()
            .map(|l| l.rsplit_once(" as ").unwrap().0)
            .collect::<Vec<_>>()
            .join("\n");
        format!("class \"Relations\" {{\n{lines}{relations}\n}}").replace("  entity ", "  class ")
    };
    Some(
        crate::parse(&source)
            .map(|d| Output {
                svg: crate::render::annotated(&d, None, &[]),
                unsupported: vec![
                    "특수 관계 기호를 연결선의 설명으로도 표시합니다. 세부 표기를 확인하세요."
                        .into(),
                ],
            })
            .map_err(|e| e.to_string()),
    )
}
