//! Structural projections of foreign sources do not replace the original text.
//! Only identified source spans may be edited. Partial models are marked explicitly.
use crate::{Diagram, Edge, Group, Kind, Node};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

mod captions;
mod chart_records;
mod model_records;
pub(crate) mod view;
pub use view::View;
mod flow;
mod migration;
pub use migration::to_flow;
mod other;
mod sequence;
mod structure;
pub(crate) use structure::color;
mod values;

#[derive(Serialize)]
struct Slot<'a> {
    id: String,
    line: usize,
    kind: &'static str,
    hint: String,
    label: &'a str,
    #[serde(skip)]
    start: usize,
    #[serde(skip)]
    reserved: &'static str,
}

struct Analysis<'a> {
    source: &'a str,
    mermaid: bool,
    line: usize,
    revision: u64,
    family: &'a str,
    edits: Vec<Slot<'a>>,
    blocks: Vec<Value>,
    partial: bool,
    gaps: Vec<usize>,
    d: Diagram,
    indices: HashMap<String, usize>,
    groups: Vec<String>,
    group_ids: HashSet<String>,
    styles: HashMap<String, String>,
    edge_ids: HashMap<String, usize>,
}

fn unquote(s: &str) -> &str {
    let s = s.trim();
    let s = s
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(s);
    s.strip_prefix('`')
        .and_then(|v| v.strip_suffix('`'))
        .unwrap_or(s)
        .trim()
}

fn safe_label(label: &str, reserved: &str) -> bool {
    !label.is_empty()
        && label == label.trim()
        && label.chars().count() <= 200
        && !label
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') || reserved.contains(c))
        && !label.contains("%%")
        && !label.contains("/'")
        && !label.contains("'/")
        && !label.replace("\\n", "").contains('\\')
}

fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 256 && s.chars().all(|c| c.is_alphanumeric() || "_-.$".contains(c))
}

impl<'a> Analysis<'a> {
    fn slot(&mut self, kind: &'static str, hint: &str, label: &'a str, reserved: &'static str) {
        let label = unquote(label);
        if label.is_empty() {
            return;
        }
        if !safe_label(label, reserved) {
            self.partial = true;
            return;
        }
        // The label must be a literal substring of this source, never a guessed match.
        let Some(start) = (label.as_ptr() as usize).checked_sub(self.source.as_ptr() as usize)
        else {
            return;
        };
        if self.source.get(start..start + label.len()) != Some(label) {
            return;
        }
        self.edits.push(Slot {
            id: format!("{:x}-{start}", self.revision),
            kind,
            line: self.line,
            hint: hint.into(),
            label,
            start,
            reserved,
        });
    }

    fn block(&mut self, kind: &str, label: &str) {
        self.blocks
            .push(json!({"kind":kind,"label":label,"line":self.line}));
        self.partial = true;
    }
    fn node(&mut self, id: &str, ty: &str, label: Option<&str>) {
        if !valid_id(id) {
            self.partial = true;
            return;
        }
        if let Some(&idx) = self.indices.get(id) {
            if let Some(label) = label {
                let n = &mut self.d.nodes[idx];
                n.label = unquote(label).to_owned();
                n.kind = ty.to_owned();
                n.line = self.line;
                if !self.groups.is_empty() {
                    n.group = self.groups.last().cloned();
                }
            }
            return;
        }
        self.indices.insert(id.into(), self.d.nodes.len());
        self.d.nodes.push(Node {
            id: id.into(),
            kind: ty.into(),
            label: label.map(unquote).unwrap_or(id).into(),
            line: self.line,
            pos: None,
            source: None,
            group: self.groups.last().cloned(),
            details: vec![],
            shape: None,
            owner: None,
            properties: Default::default(),
        });
    }

    fn group(&mut self, id: &str, label: &str, kind: &str) {
        if !valid_id(id) || !self.group_ids.insert(id.into()) {
            self.partial = true;
            return;
        }
        self.d.groups.push(Group {
            id: id.into(),
            kind: kind.into(),
            label: unquote(label).into(),
        });
        self.groups.push(id.into());
    }
    fn edge(&mut self, from: &str, to: &str, kind: &str, label: &str) {
        if !self.indices.contains_key(from) || !self.indices.contains_key(to) {
            self.partial = true;
            return;
        }
        self.d.edges.push(Edge {
            from: from.into(),
            to: to.into(),
            line: self.line,
            label: unquote(label).into(),
            kind: kind.into(),
        });
    }
    fn project(self) -> Option<Diagram> {
        let d = self.d;
        let ids: HashSet<_> = d.nodes.iter().map(|n| n.id.as_str()).collect();
        let groups: HashSet<_> = d.groups.iter().map(|g| g.id.as_str()).collect();
        // Above the graph review budget, keep the original renderer and edits
        // available without running quadratic edge comparisons in the editor.
        if d.nodes.len() > 2048
            || d.edges.len() > 4096
            || d.nodes.is_empty()
            || ids.len() != d.nodes.len()
            || groups.len() != d.groups.len()
            || !groups.is_disjoint(&ids)
            || !groups.iter().all(|id| valid_id(id))
            || d.nodes.iter().any(|n| {
                n.group
                    .as_ref()
                    .is_some_and(|g| !groups.contains(g.as_str()))
            })
            || d.edges
                .iter()
                .any(|e| !ids.contains(e.from.as_str()) || !ids.contains(e.to.as_str()))
        {
            return None;
        }
        Some(d)
    }
}

pub fn inspect(format: &str, source: &str) -> Result<Value, String> {
    let mut a = analyze(format, source)?;
    let blocks = std::mem::take(&mut a.blocks);
    let edits = std::mem::take(&mut a.edits);
    let family = a.family;
    let partial = a.partial;
    let diagram = a.project();
    Ok(
        json!({"diagramType":family,"diagram":diagram,"edits":edits,"blocks":blocks,"partial":partial || diagram.is_none()}),
    )
}

pub fn model(format: &str, source: &str) -> Result<Option<Diagram>, String> {
    Ok(analyze(format, source)?.project())
}

pub fn edit(format: &str, source: &str, id: &str, label: &str) -> Result<String, String> {
    let a = analyze(format, source)?;
    let Some(slot) = a.edits.iter().find(|e| e.id == id) else {
        return Err("원문이 변경되었거나 편집할 항목을 찾을 수 없습니다.".into());
    };
    if label == slot.label {
        return Ok(source.to_string());
    }
    if !safe_label(label, slot.reserved) {
        return Err("앞뒤 공백, 구문 구분자와 제어 문자를 제외한 1~200자를 입력하세요.".into());
    }
    // These formats use a display name itself as the reference key.
    // Replace all such references, rejecting an accidental merge.
    let keyed = slot.kind == "node"
        && matches!(a.family, "sankey" | "sankey-beta" | "gantt")
        && (a.family != "gantt" || !a.mermaid)
        || slot.kind == "group" && slot.hint == "활동 그룹" && a.family == "activity";
    if keyed
        && a.edits
            .iter()
            .any(|s| s.kind == slot.kind && s.label == label)
    {
        return Err("같은 이름의 항목이 있어 병합될 수 있습니다.".into());
    }
    let target = |s: &Slot<'_>| s.id == id || keyed && s.kind == slot.kind && s.label == slot.label;
    let mut next = String::new();
    let mut cursor = 0;
    for span in a.edits.iter().filter(|s| target(s)) {
        next.push_str(
            source
                .get(cursor..span.start)
                .ok_or("편집 범위가 겹칩니다.")?,
        );
        next.push_str(label);
        cursor = span.start + span.label.len();
        if next.len() > 256 * 1024 {
            return Err("수정 결과가 256 KiB를 초과합니다.".into());
        }
    }
    next.push_str(&source[cursor..]);
    crate::source::validate_size(&next)?;
    let b = analyze(format, &next)?;
    if a.family != b.family
        || !a
            .d
            .nodes
            .iter()
            .map(|n| &n.id)
            .eq(b.d.nodes.iter().map(|n| &n.id))
        || !a.d.edges.iter().map(|e| (&e.from, &e.to)).eq(b
            .d
            .edges
            .iter()
            .map(|e| (&e.from, &e.to)))
        || !a
            .d
            .groups
            .iter()
            .map(|g| &g.id)
            .eq(b.d.groups.iter().map(|g| &g.id))
        || a.edits.len() != b.edits.len()
        || a.edits.iter().zip(&b.edits).any(|(old, new)| {
            old.kind != new.kind
                || old.line != new.line
                || new.label != if target(old) { label } else { old.label }
        })
    {
        return Err("다이어그램 구조가 바뀌는 내용은 원문에서 직접 편집해 주세요.".into());
    }
    Ok(next)
}

fn analyze<'a>(format: &str, source: &'a str) -> Result<Analysis<'a>, String> {
    crate::source::validate_size(source)?;
    if !matches!(format, "mermaid" | "plantuml") {
        return Err("지원하는 문법은 mermaid, plantuml입니다.".into());
    }
    let mermaid = format == "mermaid";
    let mut hasher = DefaultHasher::new();
    (source, format).hash(&mut hasher);
    let mut a = Analysis {
        source,
        mermaid,
        line: 0,
        revision: hasher.finish(),
        family: if mermaid { "mermaid" } else { "plantuml" },
        edits: vec![],
        blocks: vec![],
        partial: false,
        gaps: vec![],
        d: Diagram {
            kind: Kind::Flow,
            title: format.into(),
            direction: "down".into(),
            theme: "default".into(),
            isometric: false,
            view: None,
            groups: vec![],
            nodes: vec![],
            edges: vec![],
        },
        indices: HashMap::new(),
        group_ids: HashSet::new(),
        styles: HashMap::new(),
        edge_ids: HashMap::new(),
        groups: vec![],
    };
    let mut captions = captions::Captions::default();
    let mut frames = flow::Activity::default();
    let mut shapes = other::Shapes::default();
    let mut front = false;
    let mut fallback_title = None;
    let mut comment = false;
    let mut header = false;
    let mut closing = None;
    let mut style = false;
    let mut member_note = false;
    for (i, raw) in source.trim_start_matches('\u{feff}').lines().enumerate() {
        if std::mem::take(&mut a.partial) {
            a.gaps.push(a.line);
        }
        a.line = i + 1;
        let mut text = raw.trim();
        if !mermaid && (comment || text.starts_with("/'")) {
            comment = !text.contains("'/");
            continue;
        }
        if text.is_empty()
            || (!mermaid && text.starts_with('\''))
            || mermaid && text.starts_with("%%")
        {
            continue;
        }
        if !mermaid && (style || text.starts_with("<style>")) {
            style = !text.contains("</style>");
            a.partial = true;
            continue;
        }
        if let Some((before, _)) = flow::outside(text, if mermaid { "%%" } else { " '" }) {
            text = before.trim_end()
        }
        if member_note {
            if text == "end note" {
                member_note = false;
            } else if text
                .chars()
                .all(|c| c.is_alphanumeric() || " .,!?".contains(c))
            {
                a.slot("note", "멤버 설명", text, ";:");
            }
            continue;
        }
        if !mermaid && (text.contains("[[") || text.contains("]]")) {
            // A URL may contain a colon or other syntax delimiters. Its text
            // and target are opaque. In Gantt only, retain the task key
            // before an inline link so subsequent renames update it too.
            a.partial = true;
            if a.family == "gantt"
                && let Some((before, _)) = text.split_once("[[")
            {
                text = before.trim_end();
            } else {
                continue;
            }
        }
        if !mermaid && text.contains("::") {
            // A::member is a reference. A caption or a separate note body is
            // editable, but changing the reference could break the diagram.
            a.partial = true;
            let note = text.starts_with("note ");
            if let Some((pair, label)) = text.split_once(" : ") {
                if note {
                    a.slot("note", "멤버 설명", label, ";:");
                } else if pair.contains("->") || pair.contains("--") {
                    a.slot("edge", "멤버 관계", label, ";:");
                }
            } else if note && text.contains(" of ") {
                member_note = true;
            }
            continue;
        }
        if text.is_empty() {
            continue;
        }
        if mermaid && !header && text == "---" {
            front = !front;
            continue;
        }
        if (front || a.family != "yaml")
            && let Some(t) = text
                .strip_prefix("title ")
                .or_else(|| text.strip_prefix("title:"))
        {
            // A chart title takes precedence over the YAML default. Only the
            // effective title belongs in the diagram's direct editing list.
            if !front && let Some(index) = fallback_title.take() {
                a.edits.remove(index);
            }
            let before = a.edits.len();
            a.slot("title", "제목", t, "\";");
            if front && a.edits.len() > before {
                fallback_title = Some(before);
            }
            a.d.title = unquote(t).into();
            continue;
        }
        if front {
            a.partial = true;
            continue;
        }
        if !header {
            header = true;
            let tag = text
                .split(|c: char| c.is_whitespace() || c == ';')
                .next()
                .unwrap_or("");
            if !mermaid {
                closing = tag.strip_prefix("@start").map(|t| format!("@end{t}"));
                a.partial |= closing.is_none();
            }
            a.family = if mermaid {
                tag
            } else {
                other::plant_kind(source, tag)
            };
            if a.d.title == format {
                a.d.title = a.family.into()
            }
            a.d.kind = match a.family {
                "sequenceDiagram" | "sequence" | "zenuml" => Kind::Sequence,
                "classDiagram" | "classDiagram-v2" | "class" => Kind::Class,
                "erDiagram" | "entity" | "chen" => Kind::Erd,
                "swimlane-beta" => Kind::Swimlane,
                k if k.starts_with("C4") => Kind::C4,
                "mindmap" | "wbs" => Kind::Mindmap,
                "component" | "usecase" | "usecase-beta" | "deployment" | "architecture-beta" => {
                    Kind::Architecture
                }
                "nwdiag" => Kind::Network,
                "requirementDiagram" => Kind::Sysml,
                "object" => Kind::Class,
                "flowchart" | "graph" | "activity" | "state" | "stateDiagram"
                | "stateDiagram-v2" | "agentflow" | "agentflow-beta" | "block" | "block-beta"
                | "kanban" => Kind::Flow,
                _ => {
                    a.partial = true;
                    Kind::Flow
                }
            };
            if mermaid {
                if matches!(
                    a.family,
                    "graph" | "flowchart" | "swimlane-beta" | "agentflow" | "agentflow-beta"
                ) {
                    let suffix = text[tag.len()..].trim();
                    let (dir, rest) = suffix.split_once(';').unwrap_or((suffix, ""));
                    a.d.direction = match dir.trim() {
                        "" if a.family == "swimlane-beta" => "right",
                        "" if matches!(a.family, "agentflow" | "agentflow-beta") => "down",
                        "LR" => "right",
                        "RL" => "left",
                        "BT" => "up",
                        "TB" | "TD" => "down",
                        _ => {
                            a.partial = true;
                            "down"
                        }
                    }
                    .into();
                    text = rest.trim();
                    if text.is_empty() {
                        continue;
                    }
                } else {
                    continue;
                }
            }
        }
        if !mermaid && (text.starts_with("@start") || text.starts_with("@end")) {
            if text.starts_with("@end") {
                a.partial |= closing.take().as_deref() != Some(text);
            }
            continue;
        }
        if !mermaid && closing.is_none() {
            a.partial = true;
        }
        if matches!(text, "left to right direction" | "top to bottom direction")
            || mermaid && text.starts_with("direction ")
        {
            a.d.direction = match text {
                "left to right direction" | "direction LR" => "right",
                "direction RL" => "left",
                "direction BT" => "up",
                "direction TB" | "direction TD" | "top to bottom direction" => "down",
                _ => {
                    a.partial = true;
                    continue;
                }
            }
            .into();
            continue;
        }
        if text.starts_with('!') {
            a.partial = true;
            continue;
        }
        if captions.read(&mut a, text) {
            continue;
        }
        match a.family {
            "flowchart" | "graph" | "swimlane-beta" | "agentflow" | "agentflow-beta"
            | "usecase-beta" => flow::mermaid(&mut a, text),
            "activity" => frames.line(&mut a, text),
            "sequence" | "sequenceDiagram" | "zenuml" => sequence::line(&mut a, text),
            "files" | "eventmodeling" | "treeView" | "treeView-beta" | "json" | "yaml" => {
                values::line(&mut a, text)
            }
            _ => shapes.line(&mut a, text, raw.len() - raw.trim_start().len()),
        }
    }
    if std::mem::take(&mut a.partial) {
        a.gaps.push(a.line);
    }
    if a.family == "usecase-beta" {
        for n in &mut a.d.nodes {
            if n.kind != "person" {
                n.kind = "usecase".into();
            }
            n.properties.insert("uml.symbol".into(), n.kind.clone());
        }
    }
    // Mermaid groups are legal edge endpoints. Keep the endpoint ID stable
    // and give its enclosing panel a separate ID in the shared model.
    let mut panels = HashMap::new();
    for (i, g) in a.d.groups.iter_mut().enumerate() {
        if let Some(&idx) = a.indices.get(&g.id) {
            let panel = format!("_panel{i}");
            if !a.indices.contains_key(&panel) && !a.group_ids.contains(&panel) {
                let n = &mut a.d.nodes[idx];
                n.group = Some(panel.clone());
                n.label = g.label.clone();
                panels.insert(g.id.clone(), panel.clone());
                g.id = panel;
            }
            a.partial = true;
        }
    }
    for n in &mut a.d.nodes {
        if let Some(id) = n.group.as_ref().and_then(|id| panels.get(id)) {
            n.group = Some(id.clone());
        }
        if let Some(class) = n.properties.get("flow.class") {
            if let Some(value) = a.styles.get(class) {
                n.properties
                    .entry("flow.style".into())
                    .or_insert_with(|| value.clone());
            } else {
                a.partial = true;
            }
        }
    }
    if !a.groups.is_empty()
        || !frames.closed()
        || !shapes.closed()
        || captions.open()
        || !header
        || front
        || member_note
        || comment
        || style
        || closing.is_some()
    {
        a.partial = true
    }
    if a.partial {
        a.gaps.insert(0, 0);
    }
    a.partial = !a.gaps.is_empty();
    a.edits.sort_unstable_by_key(|s| s.start);
    a.edits.dedup_by_key(|s| s.start);
    Ok(a)
}
