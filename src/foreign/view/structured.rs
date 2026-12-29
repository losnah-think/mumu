//! Source-linked document and syntax trees. Use the renderer’s parsers, including
//! duplicate JSON keys, ordered alternatives and recursively referenced rules.
use super::Record;
use crate::{
    Diagram, Edge, Kind, Node,
    standalone::{
        builtin_json,
        specialty::{
            notation::{self, Item, Rail},
            trees,
        },
    },
};
use std::collections::HashMap;

pub(super) fn project(family: &str, text: &str, records: &[Record]) -> Option<Diagram> {
    let kind = family.trim_end_matches(':').trim_end_matches("-beta");
    let grammar = match kind {
        "json" | "yaml" | "files" | "treeView" => false,
        "regex" | "ebnf" | "railroad" | "railroad-ebnf" | "railroad-abnf" | "railroad-peg" => true,
        _ => return None,
    };
    let mut d = Diagram {
        kind: Kind::Tree,
        title: family.to_owned(),
        direction: "down".into(),
        theme: "default".into(),
        isometric: false,
        groups: vec![],
        nodes: vec![],
        edges: vec![],
        view: None,
    };
    let mut input = vec![];
    let mut lines = vec![];
    let mut header = true;
    let mut style = false;
    for (raw, record) in text.trim_start_matches('\u{feff}').lines().zip(records) {
        let s = raw.trim();
        if header {
            if s.starts_with("@start") || s.split_whitespace().next() == Some(family) {
                header = false;
            } else if let Some(title) = s.strip_prefix("title:") {
                d.title = title.trim().trim_matches(['\'', '"']).into();
            }
            continue;
        }
        if s.is_empty() || s.starts_with("@end") || s.starts_with("%%") {
            continue;
        }
        if !grammar {
            if style || s.starts_with("<style>") {
                style = !s.contains("</style>");
                continue;
            }
            if let Some(title) = s.strip_prefix("title ") {
                d.title = title.trim().trim_matches('"').into();
                continue;
            }
            if s.starts_with(['!', '#']) {
                continue;
            }
        }
        input.push(raw);
        lines.push(record.line);
    }
    if grammar {
        syntax(&mut d, kind, &input, &lines)?;
    } else {
        document(&mut d, kind, input, &lines)?;
    }
    (!d.nodes.is_empty()).then_some(d)
}

fn node(d: &mut Diagram, line: usize, kind: &str, label: &str) -> String {
    let id = format!("row{}_{}", line, d.nodes.len() + 1);
    d.nodes.push(Node {
        id: id.clone(),
        kind: kind.into(),
        label: label.into(),
        line,
        pos: None,
        source: None,
        group: None,
        details: vec![],
        shape: None,
        owner: None,
        properties: Default::default(),
    });
    id
}

fn edge(d: &mut Diagram, line: usize, from: &str, to: &str, kind: &str, order: usize) {
    d.edges.push(Edge {
        from: from.into(),
        to: to.into(),
        kind: kind.into(),
        line,
        label: if order == 0 {
            String::new()
        } else {
            order.to_string()
        },
    })
}

// The ordered serde visitor has already validated the input. Locate each value's
// first byte, skipping escapes and removing key tokens when their colon arrives.
fn json_rows(input: &[&str]) -> Option<Vec<usize>> {
    let mut positions = vec![];
    for (row, raw) in input.iter().enumerate() {
        let mut bytes = raw.bytes().peekable();
        while let Some(ch) = bytes.next() {
            match ch {
                b':' => {
                    positions.pop()?;
                }
                b'[' | b'{' => positions.push(row),
                b']' | b'}' | b',' | b' ' | b'\r' | b'\t' => {}
                b'"' => {
                    positions.push(row);
                    loop {
                        match bytes.next()? {
                            b'\\' => {
                                bytes.next()?;
                            }
                            b'"' => break,
                            _ => {}
                        }
                    }
                }
                _ => {
                    positions.push(row);
                    while bytes
                        .next_if(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.'))
                        .is_some()
                    {}
                }
            }
        }
    }
    Some(positions)
}

fn document(d: &mut Diagram, kind: &str, mut input: Vec<&str>, lines: &[usize]) -> Option<()> {
    if kind == "json"
        && input.len() == 1
        && let Some((json, _)) = builtin_json(input[0])
    {
        input[0] = json;
    }
    let (mut rows, partial) = trees::parse_rows(kind, input.clone()).ok()?;
    if kind == "json" {
        let indices = json_rows(&input)?;
        if indices.len() != rows.len() {
            return None;
        }
        for (row, index) in rows.iter_mut().zip(indices) {
            row.source_row = index;
        }
    }
    let mut parents = Vec::<String>::new();
    for (index, row) in rows.iter().enumerate() {
        let line = *lines.get(row.source_row)?;
        let child = rows.get(index + 1).filter(|next| next.depth > row.depth);
        let category = match kind {
            "files" if row.key == "ⓘ" && !row.value.is_empty() => "note",
            "files" | "treeView" if row.folder || child.is_some_and(|c| c.key != "ⓘ") => "folder",
            "files" | "treeView" => "file",
            "json" if row.value.starts_with('{') => "object",
            "json" if row.value.starts_with('[') => "array",
            "json" if row.value.starts_with('"') => "string",
            "json" if row.value == "null" => "null",
            "json" if matches!(row.value.as_str(), "true" | "false") => "boolean",
            "json" => "number",
            "yaml" if child.is_some_and(|c| c.key.starts_with('[')) => "array",
            "yaml" if child.is_some() => "object",
            _ => "scalar",
        };
        let label = if category == "note" {
            &row.value
        } else {
            &row.key
        };
        let id = node(d, line, category, label);
        let entry = d.nodes.last_mut()?;
        if matches!(kind, "json" | "yaml") {
            entry.properties.insert("key".into(), row.key.clone());
            entry.properties.insert("value".into(), row.value.clone());
        } else if !row.value.is_empty() {
            entry.details.push(row.value.clone());
        }
        if let Some(icon) = &row.icon {
            entry.properties.insert("icon".into(), icon.clone());
        }
        if row.emphasis {
            entry.properties.insert("highlight".into(), "true".into());
        }
        if row.incomplete || (kind == "files" && partial && index == 0) {
            entry
                .properties
                .insert("flow.incomplete".into(), "true".into());
        }
        parents.truncate(row.depth);
        if let Some(parent) = parents.last() {
            let relation = if category == "note" {
                "annotation"
            } else {
                "contains"
            };
            edge(d, line, parent, &id, relation, 0);
        }
        parents.push(id);
    }
    Some(())
}

fn syntax(d: &mut Diagram, kind: &str, rows: &[&str], lines: &[usize]) -> Option<()> {
    let grammar = notation::parse_grammar(kind, rows, kind == "ebnf").ok()?;
    if let Some(title) = grammar.titles.last() {
        d.title = title.trim_matches('"').into();
    }
    let mut declarations = HashMap::new();
    let mut definitions = vec![];
    for rule in &grammar.rules {
        let line = *lines.get(rule.source_row)?;
        let id = node(
            d,
            line,
            if kind == "regex" {
                "regex"
            } else {
                "production"
            },
            &rule.name,
        );
        let record = d.nodes.last_mut()?;
        record.details.clone_from(&rule.notes);
        if rule.incomplete {
            record
                .properties
                .insert("flow.incomplete".into(), "true".into());
        }
        if !rule.diagnostics.is_empty() {
            record
                .properties
                .insert("flow.diagnostic".into(), rule.diagnostics.join(" · "));
        }
        // An ambiguous declaration must never bind arbitrarily to the last rule.
        declarations
            .entry(rule.name.as_str())
            .and_modify(|value| *value = None)
            .or_insert(Some(id.clone()));
        definitions.push((line, id));
    }
    for (rule, (line, root)) in grammar.rules.iter().zip(definitions) {
        let mut stack: Vec<(&Rail, String, usize, &str, usize)> =
            vec![(&rule.rail, root, line, "defines", 0)];
        while let Some((rail, parent, source, relation, order)) = stack.pop() {
            let line = rail
                .source_row
                .and_then(|index| lines.get(index).copied())
                .unwrap_or(source);
            let (category, label) = match &rail.item {
                Item::Atom(value, true) => ("literal", value.as_str()),
                Item::Atom(value, false) if kind == "regex" => ("pattern", value.as_str()),
                Item::Atom(value, false) => ("nonterminal", value.as_str()),
                Item::Row(_) => ("sequence", "순서"),
                Item::Choice(_) => ("choice", "선택"),
                Item::Repeat(_, mode) => ("repeat", mode.as_str()),
                Item::Annotated(_, note) => ("annotation", note.as_str()),
            };
            let id = node(d, line, category, label);
            edge(d, line, &parent, &id, relation, order);
            match &rail.item {
                Item::Row(children) | Item::Choice(children) => {
                    let link = if category == "choice" {
                        "alternative"
                    } else {
                        "member"
                    };
                    for (index, child) in children.iter().enumerate().rev() {
                        stack.push((child, id.clone(), line, link, index + 1));
                    }
                }
                Item::Repeat(child, _) => stack.push((child, id, line, "repeats", 0)),
                Item::Annotated(child, _) => stack.push((child, id, line, "annotates", 0)),
                Item::Atom(value, false) if kind != "regex" => {
                    if let Some(target) = declarations.get(value.as_str()) {
                        if let Some(to) = target {
                            edge(d, line, &id, to, "references", 0);
                        } else {
                            d.nodes
                                .last_mut()?
                                .properties
                                .insert("flow.incomplete".into(), "true".into());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Some(())
}
