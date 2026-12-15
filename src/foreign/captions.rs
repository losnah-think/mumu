//! Captions outside graph declarations. This pass only exposes existing text
//! within known delimiters. Missing names and identifier-only declarations are
//! deliberately left to the source editor.
use super::*;

#[derive(Default)]
pub(super) struct Captions {
    end: Option<&'static str>,
    attached: Option<usize>,
    opaque: Option<&'static str>,
    json_node: Option<usize>,
    depth: usize,
    grammar_comment: bool,
    grammar_special: bool,
}

fn plain<'a>(a: &mut Analysis<'a>, kind: &'static str, hint: &str, label: &'a str) {
    let label = label.trim();
    if label.chars().any(char::is_alphabetic)
        && label
            .chars()
            .all(|c| c.is_alphanumeric() || " ,.-?!/".contains(c))
        && !label.contains("//")
    {
        a.slot(kind, hint, label, "[]{}|<>^;:\"\\");
    }
}
// Annotation nodes never become control-flow edges. They carry the actual
// source line numbers so the editor keeps literal spans without a second copy
// of the same note at the bottom of the SVG.
fn annotation(
    a: &mut Analysis<'_>,
    position: &str,
    target: &str,
    alias: &str,
    body: &str,
) -> Option<usize> {
    let id = if alias.is_empty() {
        format!("_uml_note_{}", a.line)
    } else {
        alias.to_owned()
    };
    if !valid_id(&id) || a.indices.contains_key(&id) {
        a.partial = true;
        return None;
    }
    a.node(&id, "annotation", Some(body));
    let idx = a.indices[&id];
    let node = &mut a.d.nodes[idx];
    node.properties.insert("uml.symbol".into(), "note".into());
    node.properties
        .insert("uml.note.lines".into(), a.line.to_string());
    node.properties
        .insert("uml.note.side".into(), position.into());
    if !target.is_empty() {
        node.properties
            .insert("uml.note.target".into(), target.into());
    }
    a.partial |=
        body.contains("**") || body.contains("//") || body.contains('<') || body.contains("{{");
    Some(idx)
}

fn structural(a: &Analysis<'_>) -> bool {
    matches!(
        a.family,
        "class"
            | "classDiagram"
            | "classDiagram-v2"
            | "state"
            | "stateDiagram"
            | "stateDiagram-v2"
            | "component"
            | "deployment"
            | "usecase"
            | "activity"
            | "entity"
            | "object"
    )
}

impl Captions {
    pub(super) fn open(&self) -> bool {
        self.end.is_some() || self.opaque.is_some() || self.grammar_comment || self.grammar_special
    }
    fn note<'a>(&mut self, a: &mut Analysis<'a>, s: &'a str) -> bool {
        if !structural(a) {
            return false;
        }
        let Some(rest) = s
            .strip_prefix("note ")
            .or_else(|| s.strip_prefix("floating note "))
        else {
            return false;
        };
        let rest = rest.trim();
        if a.mermaid
            && let Some((prefix, tail)) = rest.split_once('"')
            && let Some(label) = tail.strip_suffix('"')
        {
            let target = prefix.trim().strip_prefix("for ").unwrap_or("");
            if !target.is_empty() && !valid_id(target) {
                return false;
            }
            a.slot("note", "설명", label, "\";");
            annotation(a, "right", target, "", label);
            return true;
        }
        if let Some((label, alias)) = rest.strip_prefix('"').and_then(|v| v.split_once("\" as "))
            && valid_id(alias.trim())
        {
            a.slot("note", "설명", label, "\";");
            annotation(a, "floating", "", alias.trim(), label);
            return true;
        }
        let (command, body) = rest
            .split_once(':')
            .map_or((rest, None), |(c, b)| (c.trim_end(), Some(b.trim())));
        let (command, color) = command
            .rsplit_once(" #")
            .map_or((command, None), |(part, color)| (part, Some(color)));
        let (side, more) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        let more = more.trim();
        let (side, target, alias) = match side {
            "as" if valid_id(more) => ("floating", String::new(), more),
            "on" if more == "link" => ("link", a.d.edges.len().saturating_sub(1).to_string(), ""),
            "left" | "right" | "top" | "bottom" if more == "on link" => {
                ("link", a.d.edges.len().saturating_sub(1).to_string(), "")
            }
            "left" | "right" | "top" | "bottom" => {
                let target = if more.is_empty() {
                    a.d.nodes
                        .iter()
                        .rev()
                        .find(|n| n.kind != "annotation")
                        .map_or(String::new(), |n| n.id.clone())
                } else if let Some(t) = more.strip_prefix("of ") {
                    t.trim_matches(['[', ']', '(', ')', '"']).to_string()
                } else {
                    return false;
                };
                a.partial |= !a.indices.contains_key(&target);
                (side, target, "")
            }
            _ => return false,
        };
        if side == "link" && a.d.edges.is_empty() {
            a.partial = true;
        }
        let Some(idx) = annotation(a, side, &target, alias, body.unwrap_or("")) else {
            return true;
        };
        if let Some(color) = color {
            if let Some(fill) = structure::color(color) {
                a.d.nodes[idx]
                    .properties
                    .insert("flow.style".into(), format!("{fill} #9f8141 #453414"));
            } else {
                a.partial = true;
            }
        }
        if let Some(body) = body {
            a.slot("note", "주석", body, ";");
        } else {
            self.end = Some("end note");
            self.attached = Some(idx);
        }
        true
    }
    pub(super) fn read<'a>(&mut self, a: &mut Analysis<'a>, s: &'a str) -> bool {
        if let Some(end) = self.end {
            if end == "}" {
                let (mut quoted, mut escaped) = (false, false);
                for ch in s.chars() {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' && quoted {
                        escaped = true;
                    } else if ch == '"' {
                        quoted = !quoted;
                    } else if !quoted && ch == '{' {
                        self.depth += 1;
                    } else if !quoted && ch == '}' {
                        self.depth = self.depth.saturating_sub(1);
                    }
                }
                if self.depth == 0 {
                    self.end = None;
                    self.json_node = None;
                    return true;
                }
                if let Some(idx) = self.json_node {
                    a.d.nodes[idx].details.push(s.to_owned());
                }
                let family = a.family;
                a.family = "json";
                values::line(a, s);
                a.family = family;
                return true;
            }
            if s == end
                || (end == "end note" && s == "endnote")
                || (end == "end legend" && s == "endlegend")
            {
                if let Some(idx) = self.attached.take() {
                    a.partial |= a.d.nodes[idx].label.is_empty();
                }
                self.end = None;
                self.opaque = None;
                return true;
            }
            if let Some(idx) = self.attached {
                let node = &mut a.d.nodes[idx];
                let text = if end == "\"" {
                    s.trim_end_matches('"')
                } else {
                    s
                };
                if !node.label.is_empty() {
                    node.label.push('\n');
                }
                node.label.push_str(text);
                if let Some(lines) = node.properties.get_mut("uml.note.lines") {
                    lines.push(',');
                    lines.push_str(&a.line.to_string());
                }
                a.partial |= text.contains("**")
                    || text.contains("//")
                    || text.contains('<')
                    || text.contains("{{")
                    || text.starts_with(['|', '=']);
            }
            if let Some(close) = self.opaque {
                if s.contains(close) {
                    self.opaque = None;
                }
                return true;
            }
            for (open, close) in [("<code>", "</code>"), ("<latex>", "</latex>"), ("{{", "}}")] {
                if s.contains(open) {
                    if !s.contains(close) {
                        self.opaque = Some(close);
                    }
                    return true;
                }
            }
            let text = if end == "\"" && s.ends_with('"') {
                self.end = None;
                self.attached = None;
                s.trim_end_matches('"')
            } else {
                s
            };
            if text.starts_with('|') && text.ends_with('|') {
                for cell in text.split('|') {
                    plain(a, "note", "표 문구", cell.trim_start_matches('='));
                }
            } else {
                let text = text.trim_start_matches('=').trim_start();
                plain(a, "note", "표시 문구", text);
            }
            return true;
        }
        if self.note(a, s) {
            return true;
        }
        if a.family == "railroad" {
            // nonterminal("...") points to another production.
            if let Some(value) = s
                .strip_prefix("terminal(\"")
                .and_then(|t| t.split_once("\")"))
                .map(|(name, _)| name)
            {
                a.slot("literal", "문법 터미널", value, "\"\\");
            }
            return true;
        }
        if a.family == "ebnf" || a.family.starts_with("railroad") {
            self.grammar(a, s);
            return true;
        }
        let (keyword, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
        let rest = rest.trim();
        if a.family == "chart"
            && keyword == "h-axis"
            && let Some((labels, _)) = rest.strip_prefix('[').and_then(|v| v.split_once(']'))
        {
            for label in labels.split(',') {
                let label = label.trim();
                if label.chars().any(char::is_alphabetic) {
                    a.slot("field", "가로축", label, "[],:;\"");
                }
            }
            return true;
        }
        if a.mermaid {
            if matches!(
                a.family,
                "flowchart" | "graph" | "classDiagram" | "classDiagram-v2"
            ) {
                if matches!(keyword, "link" | "callback" | "click") {
                    // The first string can be a URL or callback target. The
                    // trailing tooltip is the only editable string.
                    if !rest.contains('\\') {
                        let fields: Vec<_> = rest.split('"').collect();
                        let tooltip = match fields.as_slice() {
                            [_, _, _, tip, _] => Some(*tip),
                            [head, tip, _]
                                if keyword == "click"
                                    && head.split_whitespace().count() >= 2
                                    && !head.contains("href") =>
                            {
                                Some(*tip)
                            }
                            _ => None,
                        };
                        if let Some(label) = tooltip.filter(|t| !t.contains("://")) {
                            a.slot("note", "도움말", label, "\";<>");
                        }
                    }
                    a.partial = true;
                    return true;
                }
                if keyword == "note"
                    && let Some((_, text)) = rest.split_once('"')
                    && let Some(label) = text.strip_suffix('"')
                {
                    a.slot("note", "설명", label, "\";");
                    a.partial = true;
                    return true;
                }
            }
            if a.family == "venn-beta"
                && matches!(keyword, "set" | "union" | "intersection")
                && let Some((_, body)) = rest.split_once('[')
                && let Some((label, _)) = body.split_once(']')
            {
                a.slot("node", "집합 문구", label, "[]:\";");
                return true;
            }
            return false;
        }
        if !matches!(
            a.family,
            "sequence"
                | "activity"
                | "class"
                | "component"
                | "deployment"
                | "usecase"
                | "entity"
                | "object"
                | "state"
        ) {
            return false;
        }
        let end = match keyword {
            "json" if rest.ends_with(" {") => Some("}"),
            "note"
                if !rest.contains(':')
                    && !rest.contains('"')
                    && matches!(
                        rest.split_whitespace().next(),
                        Some("as" | "on" | "over" | "left" | "right" | "top" | "bottom")
                    ) =>
            {
                Some("end note")
            }
            "legend" if !rest.contains('"') => Some("end legend"),
            "title" if rest.is_empty() => Some("end title"),
            "header" if rest.is_empty() => Some("end header"),
            "footer" if rest.is_empty() => Some("end footer"),
            "node" | "folder" | "component" | "participant" | "rectangle" | "artifact"
                if rest.ends_with(" [") =>
            {
                Some("]")
            }
            _ => None,
        };
        if structural(a)
            && !a.mermaid
            && matches!(
                keyword,
                "header" | "footer" | "caption" | "legend" | "mainframe"
            )
        {
            if matches!(keyword, "header" | "footer" | "legend") && rest.is_empty() {
                self.end = end;
                self.attached = annotation(a, keyword, "", "", "");
            } else {
                plain(a, "note", "머리말·꼬리말", rest);
                annotation(a, keyword, "", "", rest);
            }
            return true;
        }
        if structural(a)
            && end == Some("]")
            && let Some(id) = rest
                .strip_suffix('[')
                .map(str::trim)
                .filter(|id| valid_id(id))
        {
            a.node(id, keyword, Some(""));
            let idx = a.indices[id];
            let node = &mut a.d.nodes[idx];
            node.properties.insert("uml.symbol".into(), keyword.into());
            node.properties
                .insert("uml.note.lines".into(), String::new());
            self.attached = Some(idx);
            self.end = end;
            return true;
        }
        if end.is_some() {
            if end == Some("}")
                && let Some((label, id)) = rest.trim_end_matches('{').trim().split_once(" as ")
                && valid_id(id)
            {
                a.node(id, "json", Some(label));
                if !label.contains(['<', '>']) {
                    a.slot("node", id, label, "\";");
                }
            } else if matches!(end, Some("]") | Some("}"))
                && let Some(id) = rest.split_whitespace().next().filter(|id| valid_id(id))
            {
                a.node(id, keyword, None);
            }
            if end == Some("}") {
                self.depth = 1;
                let json_id = rest.trim_end_matches('{').trim();
                self.json_node = a
                    .indices
                    .get(json_id.rsplit_once(" as ").map_or(json_id, |(_, id)| id))
                    .copied();
            }
            self.end = end;
            a.partial = true;
            return true;
        }
        if matches!(keyword, "caption" | "header" | "footer" | "mainframe") && !rest.is_empty() {
            plain(a, "note", "머리말·꼬리말", rest);
            a.partial = true;
            return true;
        }
        if keyword == "note"
            && let Some((label, tail)) = rest.strip_prefix('"').and_then(|v| v.split_once('"'))
            && tail.trim_start().starts_with("as ")
        {
            a.slot("note", "설명", label, "\";");
            a.partial = true;
            return true;
        }
        if matches!(
            keyword,
            "usecase"
                | "actor"
                | "database"
                | "node"
                | "component"
                | "state"
                | "class"
                | "rectangle"
                | "entity"
                | "archimate"
        ) {
            if let Some((id, body)) = rest.split_once(" as \"")
                && valid_id(id.trim())
                && !body.contains('"')
            {
                self.end = Some("\"");
                a.partial = true;
                a.node(
                    id.trim(),
                    keyword,
                    Some(if body.is_empty() { id.trim() } else { body }),
                );
                plain(a, "node", id, body);
                return true;
            }
            if keyword == "archimate"
                && let Some((_, body)) = rest.split_once('"')
                && let Some((label, tail)) = body.split_once("\" as ")
                && let Some(id) = tail.split_whitespace().next().filter(|s| valid_id(s))
            {
                a.slot("node", id, label, "\";");
                a.node(id, "component", Some(label));
                a.partial = true;
                return true;
            }
        }
        false
    }

    fn grammar<'a>(&mut self, a: &mut Analysis<'a>, mut s: &'a str) {
        // Only quoted terminals, never rule names or references. Skip prose
        // inside special sequences and comments, including multiline comments.
        while !s.is_empty() {
            if self.grammar_comment {
                let Some((_, tail)) = s.split_once("*)") else {
                    return;
                };
                self.grammar_comment = false;
                s = tail;
                continue;
            }
            if self.grammar_special {
                let Some((_, tail)) = s.split_once('?') else {
                    return;
                };
                self.grammar_special = false;
                s = tail;
                continue;
            }
            if let Some(rest) = s.strip_prefix("(*") {
                self.grammar_comment = true;
                s = rest;
                continue;
            }
            let c = s.chars().next().unwrap();
            s = &s[c.len_utf8()..];
            if c == '?' && a.family == "ebnf" {
                self.grammar_special = true;
                continue;
            }
            if !matches!(c, '\'' | '"') {
                continue;
            }
            let Some((value, tail)) = s.split_once(c) else {
                return;
            };
            if value.contains('\\') {
                return;
            }
            if value.chars().any(char::is_alphanumeric) && !value.contains("://") {
                a.slot("literal", "문법 터미널", value, "'\"\\");
            }
            s = tail;
        }
    }
}

pub(super) fn salt<'a>(a: &mut Analysis<'a>, part: &'a str) {
    if let Some(values) = part.strip_prefix('^').and_then(|v| v.strip_suffix('^')) {
        for value in values.split("^^") {
            plain(a, "field", "선택 항목", value);
        }
    } else {
        plain(a, "field", "화면 문구", part.trim_start_matches('+'));
    }
}
