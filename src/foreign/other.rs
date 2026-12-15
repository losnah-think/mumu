//! Other diagram families use the shared node/edge model only when it has a
//! faithful counterpart. In a chart or calendar, labels are still editable.
use super::*;

pub(super) fn plant_kind<'a>(source: &str, header: &'a str) -> &'a str {
    if let Some(tag) = header.strip_prefix("@start")
        && tag != "uml"
    {
        return tag;
    }
    let mut hint = "sequence";
    let mut messages = false;
    for s in source.lines().map(str::trim) {
        if s.is_empty() || s.starts_with(['@', '!', '\'']) {
            continue;
        }
        let keyword = s
            .split_whitespace()
            .next()
            .unwrap_or("")
            .trim_start_matches(['-', '#', '~', '+'])
            .to_ascii_lowercase();
        match keyword.as_str() {
            "robust" | "concise" | "clock" | "binary" | "analog" => return "timing",
            "compact" if s.starts_with("compact robust ") || s.starts_with("compact concise ") => {
                return "timing";
            }
            "state" => return "state",
            "class" | "abstract" | "enum" => return "class",
            "entity" if s.ends_with('{') => return "entity",
            "entity" => hint = "entity",
            "actor" | "actor/" => hint = "usecase",
            "usecase" | "usecase/" => return "usecase",
            "component" => return "component",
            "interface" => hint = "class",
            "archimate" | "rectangle" | "node" | "artifact" | "cloud" | "folder" | "file"
            | "storage" | "card" => hint = "deployment",
            "database" | "queue" => {
                if hint == "sequence" {
                    hint = "component"
                }
            }
            "participant" | "autonumber" | "activate" | "deactivate" => return "sequence",
            "object" | "map" => return "object",
            "start" | "while" | "repeat" | "fork" | "split" | "partition" => return "activity",
            "style" | "skinparam" | "title" | "note" | "legend" | "header" | "footer" => continue,
            _ => {}
        }
        if s.starts_with("(*)")
            || s.starts_with(':') && s.ends_with(';')
            || s.starts_with("if (")
            || s.starts_with("- ")
            || s.starts_with("* ")
        {
            return "activity";
        }
        if s.starts_with("[*]") {
            return "state";
        }
        if s.starts_with('(') && !s.starts_with("()")
            || s.starts_with(':') && s[1..].contains(':')
            || s.contains("-> (")
        {
            return "usecase";
        }
        if s.starts_with('[') && s.contains(']') || s.starts_with("()") || s.contains(" - [") {
            hint = "component";
        }
        if (s.contains("->") || s.contains("<-"))
            && (s.contains(" ++") || s.contains(" --++") || s.contains(" !!"))
        {
            return "sequence";
        }
        if [
            "<|--", "<|..", "--|>", " *-", " o-", "-o ", "-* ", " -- ", "-left->", "-right->",
            "-up->", "-down->",
        ]
        .iter()
        .any(|m| s.contains(m))
            && hint == "sequence"
        {
            hint = "class";
        }
        if (s.contains("->") || s.contains("<-"))
            && (s.contains(':') || s.starts_with("[->") || s.contains("->]"))
        {
            messages = true;
        }
    }
    if hint == "class"
        && source
            .lines()
            .any(|line| line.trim_start().starts_with("() "))
    {
        return "component";
    }
    if messages
        && matches!(hint, "entity" | "usecase" | "component")
        && !source
            .lines()
            .any(|s| s.starts_with('[') && s.contains(']') && !s.starts_with("[->"))
    {
        "sequence"
    } else {
        hint
    }
}

#[derive(Default)]
pub(super) struct Shapes {
    class: Option<String>,
    hierarchy: Vec<(usize, String)>,
    aliases: HashMap<String, String>,
    left_side: bool,
    multiline: Option<(String, String)>,
}

impl Shapes {
    pub(super) fn closed(&self) -> bool {
        self.class.is_none() && self.multiline.is_none()
    }
    pub(super) fn line<'a>(&mut self, a: &mut Analysis<'a>, s: &'a str, indent: usize) {
        if sequence::note(a, s) {
            return;
        }
        match a.family {
            "nwdiag" => return structure::network(a, s, &mut self.class),
            "architecture-beta" => return structure::architecture(a, s),
            "requirementDiagram" => return structure::requirement(a, s, &mut self.class),
            "block" | "block-beta" => return flow::block(a, s),
            _ => {}
        }
        if matches!(a.d.kind, Kind::Class | Kind::Erd | Kind::Architecture)
            || matches!(
                a.family,
                "state" | "stateDiagram" | "stateDiagram-v2" | "object"
            )
        {
            self.entity(a, s);
            return;
        }
        match a.family {
            "mindmap" | "wbs" => self.tree(a, s, indent),
            "gantt" if !a.mermaid => {
                for part in s.split('[').skip(1) {
                    if let Some((label, _)) = part.split_once(']') {
                        a.slot("node", "작업", label, "[]");
                    }
                }
            }
            "gantt" | "timeline" | "journey" => {
                if let Some(name) = s.strip_prefix("section ") {
                    a.slot("group", "구간", name, ":;")
                } else if let Some((left, right)) = s.split_once(':') {
                    if a.family == "timeline" {
                        a.slot("field", "시점", left, ":;");
                        for event in right.split(':') {
                            a.slot("node", "일정", event, ":;")
                        }
                    } else if !matches!(
                        left.split_whitespace().next(),
                        Some("dateFormat" | "axisFormat" | "tickInterval" | "click")
                    ) {
                        a.slot("node", "작업", left, ":;");
                    }
                }
            }
            "pie" | "quadrantChart" | "radar-beta" | "treemap-beta" => {
                if let Some((label, _)) = s.split_once(':') {
                    a.slot("field", "항목", label, "\":;")
                }
            }
            "packet" | "packet-beta" => {
                if let Some((bits, text)) = s.split_once(':') {
                    a.slot("field", bits, text, "\":;")
                }
            }
            "chart" | "xychart" | "xychart-beta" | "timing" => {
                let line = s.strip_prefix("compact ").unwrap_or(s);
                let (name, tail) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                if matches!(
                    name,
                    "bar"
                        | "area"
                        | "scatter"
                        | "spline"
                        | "points"
                        | "line"
                        | "v-axis"
                        | "h-axis"
                        | "x-axis"
                        | "y-axis"
                        | "robust"
                        | "binary"
                        | "concise"
                        | "rectangle"
                        | "analog"
                        | "clock"
                ) {
                    if let Some((label, _)) = tail
                        .trim_start()
                        .strip_prefix('"')
                        .and_then(|v| v.split_once('"'))
                    {
                        a.slot("node", name, label, "\"")
                    }
                } else if let Some((_, note)) = s.split_once(": ") {
                    a.slot("note", "설명", note, ";")
                }
            }
            "salt" => {
                for part in s.split('|').map(str::trim) {
                    if let Some((_, name)) = part.split_once("] ").or_else(|| part.split_once(") "))
                    {
                        a.slot("field", "선택 항목", name, "[]{}|")
                    } else if let Some(name) =
                        part.strip_prefix('[').and_then(|v| v.strip_suffix(']'))
                    {
                        a.slot("node", "버튼", name, "[]{}|")
                    } else if part.starts_with('"') && part.ends_with('"') {
                        a.slot("field", "입력값", part, "\"|")
                    } else {
                        captions::salt(a, part);
                    }
                }
            }
            "sankey" | "sankey-beta" => {
                let fields: Vec<_> = s.split(',').collect();
                if let [from, to, _] = fields.as_slice() {
                    a.slot("node", "흐름 출발", from, ",\"");
                    a.slot("node", "흐름 도착", to, ",\"");
                }
            }
            "ishikawa-beta" => a.slot("node", "분류", s, ";"),
            "gitGraph" | "gitGraph:" => {
                if let Some((_, value)) = s.split_once("tag:")
                    && let Some((label, _)) = value
                        .trim_start()
                        .strip_prefix('"')
                        .and_then(|v| v.split_once('"'))
                {
                    a.slot("field", "태그", label, "\";")
                }
            }
            "kanban" => {
                if let Some((id, rest)) = s.split_once('[')
                    && let Some((label, _)) = rest.split_once(']')
                {
                    a.slot("node", id.trim(), label, "[]\";");
                }
            }
            kind if kind.starts_with("C4") => c4(a, s),
            _ => a.partial = true,
        }
    }
    fn tree<'a>(&mut self, a: &mut Analysis<'a>, s: &'a str, indent: usize) {
        if let Some((id, mut text)) = self.multiline.take() {
            text.push('\n');
            text.push_str(s.trim_end_matches(';'));
            if s.ends_with(';') {
                a.partial |= text.contains('<') || text.contains("**") || text.contains("//");
                a.d.nodes[a.indices[&id]].label = text;
            } else {
                self.multiline = Some((id, text))
            }
            return;
        }
        if !a.mermaid && matches!(s, "left side" | "right side" | "right to left direction") {
            if s == "right to left direction" {
                a.d.direction = "left".into()
            } else {
                self.left_side = s == "left side"
            }
            return;
        }
        let mut shape = None;
        let mut multi = false;
        let (depth, label) = if a.mermaid {
            if s.starts_with("::") {
                a.partial = true;
                return;
            }
            shape = s
                .find(['[', '(', '{'])
                .and_then(|i| flow::shaped(&s[i..]))
                .map(|(shape, _, _)| shape);
            if s.contains("))") && s.ends_with("((") {
                shape = Some("bang")
            } else if s.contains(')') && s.ends_with('(') {
                shape = Some("cloud")
            }
            let label = s
                .split_once("))")
                .and_then(|(_, v)| v.strip_suffix("(("))
                .or_else(|| s.split_once(')').and_then(|(_, v)| v.strip_suffix('(')))
                .unwrap_or_else(|| {
                    s.find(['[', '(', '{'])
                        .and_then(|i| flow::shaped(&s[i..]))
                        .map_or(s, |(_, v, _)| v)
                });
            (indent, label)
        } else {
            let text = s.trim_start_matches(['*', '+', '-', '#']);
            if text == s {
                a.partial = true;
                return;
            }
            if text.starts_with('_') {
                shape = Some("text")
            }
            let depth = indent + s.len() - text.len();
            let text = text.trim_start_matches('_').trim();
            let text = if let Some(v) = text.strip_prefix(':') {
                multi = !v.ends_with(';');
                v.trim_end_matches(';')
            } else {
                text
            };
            (depth, text)
        };
        while self.hierarchy.last().is_some_and(|(n, _)| *n >= depth) {
            self.hierarchy.pop();
        }
        let id = format!("n{}", a.d.nodes.len());
        let root = self.hierarchy.is_empty();
        if root && !a.d.nodes.is_empty() {
            a.partial = true;
            if a.mermaid {
                return;
            }
        }
        let mut label = label;
        let mut fill = None;
        if !a.mermaid {
            if let Some((color, rest)) = label.strip_prefix('[').and_then(|v| v.split_once(']')) {
                fill = structure::color(color);
                label = rest.trim();
                a.partial |= fill.is_none();
            }
            if let Some((part, _)) = label.split_once(" <<") {
                label = part.trim_end();
                a.partial = true;
            }
        }
        a.node(&id, if root { "root" } else { "branch" }, Some(label));
        let left = s.starts_with('-')
            || (!s.starts_with('+')
                && (self.left_side
                    || self.hierarchy.last().is_some_and(|(_, parent)| {
                        a.d.nodes[a.indices[parent]]
                            .properties
                            .contains_key("tree.left")
                    })));
        let node = &mut a.d.nodes[a.indices[&id]];
        node.shape = shape.map(str::to_string);
        if multi {
            self.multiline = Some((id.clone(), label.into()))
        }
        if left && !root {
            node.properties.insert("tree.left".into(), "1".into());
        }
        if a.family == "wbs" {
            node.properties.insert("tree.wbs".into(), "1".into());
        }
        if label.contains("<&") {
            a.partial = true
        }
        if let Some(fill) = fill {
            a.d.nodes[a.indices[&id]]
                .properties
                .insert("flow.style".into(), format!("{fill} #159581 #263e59"));
        }
        if !multi
            && !s
                .trim_start_matches(['*', '-', '+', '#', '_'])
                .trim_start()
                .starts_with(':')
        {
            a.slot(
                "node",
                if root {
                    "중심 주제"
                } else {
                    "하위 주제"
                },
                label,
                "[]{}()\";",
            );
        }
        if let Some((_, parent)) = self.hierarchy.last() {
            a.edge(parent, &id, "normal", "")
        }
        self.hierarchy.push((depth, id));
    }
    fn field<'a>(a: &mut Analysis<'a>, id: &str, text: &'a str) {
        if let Some(&i) = a.indices.get(id) {
            let n = &mut a.d.nodes[i];
            n.details.push(text.into());
            if a.family == "erDiagram" {
                if let Some(name) = text.split_whitespace().nth(1).filter(|s| valid_id(s)) {
                    a.slot("field", id, name, " {};:");
                }
            } else if a.family == "chen" {
                let name = text.split([':', '<', '{']).next().unwrap_or("").trim();
                if let Some((label, _)) = name.split_once(" as ") {
                    a.slot("field", id, label, "\"{};<>");
                } else if valid_id(name) {
                    a.slot("field", id, name, " {}:;<>");
                }
            } else {
                a.slot("field", id, text, "{};");
            }
        } else {
            a.partial = true
        }
    }
    fn entity<'a>(&mut self, a: &mut Analysis<'a>, s: &'a str) {
        let s = s.trim_end_matches(';').trim();
        let s = if s.starts_with(['-', '#', '+', '~']) && s[1..].starts_with("class ") {
            a.partial = true;
            &s[1..]
        } else {
            s
        };
        if s == "}" {
            if self.class.take().is_none() && a.groups.pop().is_none() {
                a.partial = true;
            }
            return;
        }
        if let Some(id) = &self.class {
            Self::field(a, id, s);
            return;
        }
        if !a.mermaid
            && let Some((cmd, filter)) = s.split_once(' ')
            && matches!(cmd, "hide" | "remove" | "restore")
        {
            if filter == "empty description" && a.family == "state" {
                return;
            }
            let mut matched = false;
            for node in &mut a.d.nodes {
                if !filter.starts_with('$') && node.id == filter
                    || filter == "*"
                    || filter == "@unlinked"
                        && !a
                            .d
                            .edges
                            .iter()
                            .any(|e| e.from == node.id || e.to == node.id)
                    || filter.starts_with('$')
                        && node
                            .properties
                            .get("uml.tags")
                            .is_some_and(|tags| tags.split_whitespace().any(|s| s == filter))
                {
                    matched = true;
                    if cmd == "restore" {
                        node.properties.remove("uml.hidden");
                    } else {
                        node.properties.insert("uml.hidden".into(), cmd.into());
                    }
                }
            }
            a.partial |= !matched;
            return;
        }
        if !a.mermaid
            && let Some((prefix, tags)) = s.split_once(" $")
            && let Some((kind, id)) = prefix.split_once(' ')
            && matches!(
                kind,
                "class" | "enum" | "interface" | "component" | "object"
            )
            && valid_id(id)
        {
            a.node(id, kind, None);
            let node = &mut a.d.nodes[a.indices[id]];
            node.properties
                .insert("uml.tags".into(), format!("{}{}", '$', tags));
            if kind == "component" {
                node.properties
                    .insert("uml.symbol".into(), "component".into());
            }
            return;
        }
        if a.mermaid && a.d.kind == Kind::Erd {
            if let Some(v) = s.strip_prefix("subgraph ") {
                let label = v
                    .split_once('[')
                    .and_then(|(_, l)| l.strip_suffix(']'))
                    .unwrap_or(v);
                if !a.groups.is_empty() {
                    a.partial = true
                }
                a.group(&format!("er_group{}", a.line), label.trim(), "group");
                return;
            }
            if s == "end" && !a.groups.is_empty() {
                a.groups.pop();
                return;
            }
        }
        if a.mermaid
            && (s.starts_with("classDef ")
                || s.starts_with("style ")
                || s.starts_with("class ") && a.d.kind == Kind::Erd)
            && structure::style(a, s)
        {
            return;
        }
        if matches!(a.family, "stateDiagram" | "stateDiagram-v2" | "state") && valid_id(s) {
            a.node(s, "task", None);
            symbol(a, s, "state");
            return;
        }
        if a.mermaid
            && a.d.kind == Kind::Erd
            && s.starts_with('"')
            && s.ends_with('"')
            && s.len() > 2
            && !s[1..s.len() - 1].contains('"')
        {
            let id = format!("entity{}", a.line);
            a.node(&id, "entity", Some(s));
            a.partial |= s.contains(['*', '_']);
            return;
        }
        if a.mermaid && a.d.kind == Kind::Class && s.contains('`') {
            let decl = s.strip_prefix("class ");
            let name = decl.unwrap_or(s);
            if let Some((left, rest)) = name.strip_prefix('`').and_then(|v| v.split_once('`')) {
                let id = self
                    .aliases
                    .entry(left.into())
                    .or_insert_with(|| format!("class{}", a.d.nodes.len()))
                    .clone();
                a.node(&id, "class", Some(left));
                if let Some((arr, other)) = rest.split_once('`')
                    && let Some((right, _)) = other.split_once('`')
                {
                    let dest = self
                        .aliases
                        .entry(right.into())
                        .or_insert_with(|| format!("class{}", a.d.nodes.len()))
                        .clone();
                    a.node(&dest, "class", Some(right));
                    let (kind, invert) = relation(a.d.kind, arr.trim());
                    if invert {
                        a.edge(&dest, &id, kind, "");
                    } else {
                        a.edge(&id, &dest, kind, "");
                    }
                }
                a.partial |= !rest.is_empty() && (!rest.contains('`') || !rest.ends_with('`'));
                return;
            }
        }
        if let Some((tag, id)) = s.strip_prefix("<<").and_then(|s| s.split_once(">> "))
            && valid_id(id)
        {
            a.node(id, "class", None);
            a.d.nodes[a.indices[id]]
                .properties
                .insert("uml.stereotype".into(), tag.trim().into());
            return;
        }
        let (tag, tail) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let head = tail.trim_end_matches('{').trim();
        if s == "allowmixing" && !a.mermaid {
            return;
        }
        if structure::component(a, s, &mut self.aliases) {
            return;
        }
        if matches!(tag, "namespace" | "package" | "frame" | "rectangle") && s.ends_with('{') {
            let id = format!("group{}", a.line);
            // An unaliased package name is also its namespace identifier.
            if let Some((name, alias)) = head.split_once(" as ")
                && valid_id(alias)
            {
                a.slot("group", "그룹", name, "{}\";")
            }
            let label = head.split_once(" as ").map_or(head, |(label, _)| label);
            let label = label
                .split_once('[')
                .and_then(|(_, s)| s.strip_suffix(']'))
                .unwrap_or(label);
            let key = head.split_once(" as ").map_or(label, |(_, alias)| alias);
            let id = if valid_id(key) { key } else { &id };
            a.partial |= head.contains("<<") || head.contains('#');
            a.node(id, tag, Some(label));
            symbol(a, id, tag);
            structure::container(a, id);
            return;
        }
        if tag == "state"
            && let Some((id, caption)) = head.split_once(" : ")
            && valid_id(id)
        {
            a.node(id, "task", None);
            symbol(a, id, "state");
            Self::field(a, id, caption);
            return;
        }
        let ty = match a.d.kind {
            Kind::Erd => "entity",
            Kind::Class => "class",
            Kind::Architecture => "service",
            _ => "task",
        };
        let (pair, caption) = flow::outside(s, ":").unwrap_or((s, ""));
        if matches!(a.family, "state" | "stateDiagram" | "stateDiagram-v2") && pair.contains("[*]")
        {
            if let Some((left, right)) = pair.split_once('>') {
                let (from, to, terminal, ty) = if left.starts_with("[*]") {
                    ("initial", right.trim(), "initial", "start")
                } else {
                    (left.trim_end_matches('-').trim(), "final", "final", "end")
                };
                let scoped = format!(
                    "{}_{}",
                    terminal,
                    a.groups.last().map_or("root", String::as_str)
                );
                let from = if from == terminal {
                    scoped.as_str()
                } else {
                    from
                };
                let to = if to == terminal { scoped.as_str() } else { to };
                a.node(
                    &scoped,
                    ty,
                    Some(if ty == "start" { "시작" } else { "종료" }),
                );
                a.node(from, "task", None);
                a.node(to, "task", None);
                symbol(a, &scoped, ty);
                for id in [from, to] {
                    if id != scoped {
                        symbol(a, id, "state")
                    }
                }
                a.partial |= !matches!(left.trim().trim_start_matches("[*]").trim(), "--" | "-")
                    && !right.trim().starts_with("[*]");
                if left.contains("-up-")
                    || left.contains("-right-")
                    || left.contains("-left-")
                    || left.contains("-down-")
                {
                    a.partial = true
                }
                a.slot("edge", "상태 전이", caption, ";");
                a.edge(from, to, "normal", caption);
            }
            return;
        }
        if a.d.kind == Kind::Erd {
            if structure::er_link(a, pair, caption) {
                a.slot("edge", "관계", caption, "\";");
                return;
            }
            let mut fields = pair.split_whitespace();
            if let (Some(left), Some(arrow), Some(right), None) =
                (fields.next(), fields.next(), fields.next(), fields.next())
                && arrow.contains(['-', '.'])
            {
                let (kind, _) = relation(a.d.kind, arrow);
                a.node(left, "entity", None);
                a.node(right, "entity", None);
                a.slot("edge", "관계", caption, "\";");
                a.edge(left, right, kind, caption);
                a.partial = true;
                return;
            }
            if valid_id(s) {
                a.node(s, "entity", None);
                return;
            }
        }
        if let Some((left, arrow, right)) = sequence::link(pair) {
            let (qualifier, arrow) = arrow
                .strip_prefix('[')
                .and_then(|r| r.split_once(']'))
                .map_or(("", arrow), |(q, r)| (q, r.trim()));
            let (arrow, left_role, right_role) = end_labels(arrow);
            let (arrow, style) = if !a.mermaid
                && let Some((params, end)) =
                    arrow.strip_prefix("-[").and_then(|s| s.split_once(']'))
                && matches!(end, "->" | "-")
            {
                (end, Some(params))
            } else {
                (arrow, None)
            };
            let (kind, invert) = relation(a.d.kind, arrow);
            let (from, to, lr, rr) = if invert {
                (right, left, right_role, left_role)
            } else {
                (left, right, left_role, right_role)
            };
            a.node(from, ty, None);
            a.node(to, ty, None);
            if matches!(a.family, "state" | "stateDiagram" | "stateDiagram-v2") {
                symbol(a, from, "state");
                symbol(a, to, "state");
            }
            a.slot("edge", &format!("{from} → {to}"), caption, "\";");
            let index = a.d.edges.len();
            a.edge(from, to, kind, caption);
            structure::decorate(
                a,
                index,
                &[("left", lr), ("right", rr), ("qualifier", qualifier)],
            );
            if matches!(arrow, ".." | ".") {
                structure::decorate(a, index, &[("line", "dashed")]);
            }
            let ends = match arrow {
                "<-->" | "<->" => Some(("tip", "tip")),
                "<|--|>" => Some(("triangle", "triangle")),
                "<--*" | "*-->" => Some(("diamond", "tip")),
                "<--o" | "o-->" => Some(("white-diamond", "tip")),
                "()--" | "()-" | "--()" | "-()" => {
                    let (id, kind) = if arrow.starts_with("()") {
                        (left, "interface")
                    } else {
                        (right, "interface")
                    };
                    symbol(a, id, kind);
                    Some(("", ""))
                }
                _ => None,
            };
            if let Some((start, end)) = ends {
                structure::decorate(
                    a,
                    index,
                    &[("line", "solid"), ("start", start), ("end", end)],
                );
            }
            if let Some(styles) = style {
                structure::edge_style(a, index, styles, arrow.ends_with('>'));
            }
            if ends.is_none()
                && !matches!(
                    arrow,
                    "--" | "-"
                        | "."
                        | ".."
                        | "<-->"
                        | "<->"
                        | "-->"
                        | "->"
                        | "<--"
                        | "<-"
                        | "..>"
                        | "<.."
                        | "<|--"
                        | "<|-"
                        | "--|>"
                        | "-|>"
                        | "..|>"
                        | "<|.."
                        | "*--"
                        | "*-"
                        | "--*"
                        | "-*"
                        | "o--"
                        | "o-"
                        | "--o"
                        | "-o"
                )
                || a.d.kind == Kind::Erd
            {
                a.partial = true;
            }
            return;
        }
        if !caption.is_empty() && valid_id(pair.trim()) {
            let id = pair.trim();
            a.node(id, ty, None);
            if matches!(a.family, "state" | "stateDiagram" | "stateDiagram-v2") {
                symbol(a, id, "state")
            }
            Self::field(a, id, caption.trim());
            return;
        }
        let (kind, decl) = match tag {
            "abstract" => ("abstract", head.strip_prefix("class ").unwrap_or(head)),
            "annotation" | "protocol" | "struct" | "metaclass" | "exception" | "stereotype" => {
                (tag, head)
            }
            "interface" | "enum" | "class" | "entity" | "object" | "relationship" | "map" => {
                (tag, head)
            }
            "State" => ("task", head),
            "diamond" if a.family == "object" => ("decision", head),
            "archimate" | "rectangle" | "storage" | "cloud" | "folder" | "file" | "queue" => {
                (tag, head)
            }
            "actor" => ("person", head),
            "usecase" | "component" | "state" | "artifact" | "node" | "database" => (ty, head),
            _ if a.d.kind == Kind::Erd && s.ends_with('{') => (ty, s.trim_end_matches('{').trim()),
            _ if s.starts_with('[') && s.contains(" as ") => (ty, s),
            _ => {
                a.partial = true;
                return;
            }
        };
        let (decl, class) = decl.split_once(":::").unwrap_or((decl, ""));
        let decl = decl.trim();
        if decl.starts_with('"') && decl.ends_with('"') && !decl.contains(" as ") && decl.len() > 1
        {
            let id = format!("node{}", a.line);
            a.node(&id, kind, Some(decl));
            a.partial = true;
            if s.ends_with('{') {
                self.class = Some(id);
            }
            return;
        }
        let generic = if !a.mermaid
            && a.d.kind == Kind::Class
            && decl.contains('<')
            && decl.ends_with('>')
            && !decl.contains("<<")
        {
            decl.split_once('<')
                .filter(|(id, _)| valid_id(id.trim()))
                .map(|(id, _)| id.trim())
        } else {
            None
        };
        let (id, label) =
            sequence::declaration(generic.unwrap_or(decl), a.mermaid && tag != "state");
        let (id, display) = if let Some((base, args)) = id.split_once('~')
            && args.ends_with('~')
            && args.len() > 1
        {
            (base, Some(format!("{base}<{}>", &args[..args.len() - 1])))
        } else {
            (id, None)
        };
        if !valid_id(id) {
            a.partial = true;
            return;
        }
        let label = label.map(|s| {
            if let Some((quoted, _)) = s.strip_prefix('"').and_then(|v| v.split_once('"')) {
                return quoted;
            }
            s.strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
                .unwrap_or(s)
        });
        if let Some(label) = label {
            a.slot("node", id, label, "[]{}\";")
        }
        let kind = if tag == "state" {
            if s.contains("<<choice>>") {
                "decision"
            } else if s.contains("<<start>>") {
                "start"
            } else if s.contains("<<end>>") {
                "end"
            } else {
                kind
            }
        } else {
            kind
        };
        a.node(
            id,
            kind,
            Some(label.unwrap_or(if generic.is_some() { decl } else { id })),
        );
        if let Some(display) = display {
            a.d.nodes[a.indices[id]].label = display;
        }
        if tag == "diamond" {
            symbol(a, id, "choice")
        }
        if tag.eq_ignore_ascii_case("state") {
            let mark = if s.contains("<<fork>>") || s.contains("<<join>>") {
                "bar"
            } else if s.contains("<<choice>>") {
                "choice"
            } else if s.contains("<<history>>") || s.contains("<<history*>>") {
                a.d.nodes[a.indices[id]].label = if s.contains("<<history*>>") {
                    "H*"
                } else {
                    "H"
                }
                .into();
                "connector"
            } else if s.contains("<<sdlreceive>>") {
                "sdlreceive"
            } else if s.contains("<<inputPin>>") || s.contains("<<entryPoint>>") {
                "portin"
            } else if s.contains("<<outputPin>>") || s.contains("<<exitPoint>>") {
                "portout"
            } else if matches!(kind, "start" | "end") {
                kind
            } else {
                a.partial |= s.contains("<<");
                "state"
            };
            let node = &mut a.d.nodes[a.indices[id]];
            node.properties.insert("uml.symbol".into(), mark.into());
        } else if let Some((_, stereo)) = s.split_once("<<")
            && let Some((name, _)) = stereo.split_once(">>")
        {
            a.d.nodes[a.indices[id]]
                .properties
                .insert("uml.stereotype".into(), name.trim().into());
        }
        if valid_id(class) {
            a.d.nodes[a.indices[id]]
                .properties
                .insert("flow.class".into(), class.into());
        }
        if let Some(paint) = decl
            .split_whitespace()
            .last()
            .and_then(|v| v.strip_prefix('#'))
            .and_then(structure::color)
        {
            a.d.nodes[a.indices[id]]
                .properties
                .insert("flow.style".into(), format!("{paint} #159581 #263e59"));
        }
        if s.ends_with('{') && tag == "state" {
            structure::container(a, id);
        } else if s.ends_with('{') {
            if matches!(a.d.kind, Kind::Erd | Kind::Class) {
                self.class = Some(id.into())
            } else {
                a.partial = true
            }
        }
    }
}

fn symbol(a: &mut Analysis<'_>, id: &str, shape: &str) {
    if let Some(&i) = a.indices.get(id) {
        a.d.nodes[i]
            .properties
            .entry("uml.symbol".into())
            .or_insert_with(|| shape.into());
    }
}

fn end_labels(arrow: &str) -> (&str, &str, &str) {
    let (left, arrow) = arrow
        .trim()
        .strip_prefix('"')
        .and_then(|s| s.split_once('"'))
        .unwrap_or(("", arrow));
    let (arrow, right) = arrow
        .trim()
        .strip_suffix('"')
        .and_then(|s| s.rsplit_once('"'))
        .unwrap_or((arrow, ""));
    (arrow.trim(), left, right)
}

fn relation(kind: Kind, arrow: &str) -> (&'static str, bool) {
    let arrow =
        arrow.trim_matches(|c: char| c.is_ascii_whitespace() || c.is_ascii_digit() || c == '"');
    if kind == Kind::Erd {
        let ty = match (arrow.contains('}'), arrow.contains('{')) {
            (true, true) => "many_to_many",
            (true, false) => "many_to_one",
            (false, true) => "one_to_many",
            _ => "one_to_one",
        };
        return (ty, false);
    }
    if arrow.contains("<|") || arrow.contains("|>") {
        (
            if arrow.contains("..") {
                "implements"
            } else {
                "inherits"
            },
            arrow.contains("<|"),
        )
    } else if arrow.contains('*') {
        ("composition", arrow.ends_with('*'))
    } else if arrow.contains('o') {
        ("aggregation", arrow.ends_with('o'))
    } else if arrow.contains("..") {
        ("dependency", arrow.starts_with('<'))
    } else if arrow.contains(['>', '<']) {
        ("normal", arrow.starts_with('<'))
    } else {
        ("association", false)
    }
}

fn c4<'a>(a: &mut Analysis<'a>, s: &'a str) {
    if s == "}" {
        a.partial |= a.groups.pop().is_none();
        return;
    }
    let Some((tag, args)) = s.split_once('(') else {
        a.partial = true;
        return;
    };
    let Some((first, rest)) = args.split_once(',') else {
        a.partial = true;
        return;
    };
    let first = first.trim();
    let relation = tag.starts_with("Rel") || tag.starts_with("BiRel");
    if !relation
        && ![
            "Person",
            "System",
            "Container",
            "Component",
            "Enterprise",
            "Boundary",
            "Deployment",
            "Node",
        ]
        .iter()
        .any(|name| tag.starts_with(name))
    {
        a.partial = true;
        return;
    }
    let (to, tail) = if relation {
        rest.split_once(',').unwrap_or(("", ""))
    } else {
        ("", rest)
    };
    let mut args = tail.trim_end_matches('{').trim_end().trim_end_matches(')');
    let (label, extra) = flow::outside(args, ",").unwrap_or((args, ""));
    let label = label.trim();
    args = extra;
    if tag.contains("Boundary") || s.ends_with('{') {
        a.slot("group", first, label, "\";");
        a.group(first, label, "group");
        a.partial |= a.groups.len() > 1 || !args.is_empty();
        return;
    }
    if relation {
        a.slot("edge", tag, label, "\"");
        a.edge(first, to.trim(), "uses", label);
        if tag.starts_with("BiRel") {
            a.edge(to.trim(), first, "uses", label);
        }
    } else {
        let ty = if tag.contains("Person") {
            "person"
        } else if tag.contains("Db") {
            "database"
        } else if tag.contains("Container") {
            "container"
        } else if tag.contains("Component") {
            "component"
        } else {
            "system"
        };
        a.slot("node", first, label, "\"");
        a.node(first, ty, Some(label));
        while !args.trim().is_empty() {
            let (detail, tail) = flow::outside(args, ",").unwrap_or((args, ""));
            args = tail;
            let value = detail.trim();
            if value.starts_with('"')
                && value.ends_with('"')
                && let Some(&i) = a.indices.get(first)
            {
                a.slot("field", first, value, "\"");
                a.d.nodes[i].details.push(unquote(value).to_owned());
            } else {
                a.partial = true;
            }
        }
    }
    a.partial |= !args.trim().is_empty() || !s.ends_with(')');
}
