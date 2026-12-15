//! Right-hand editor. The source, including its newline convention, is authoritative.
//! Identifier edits and raw syntax ranges have independent validation rules.
use super::{format, validate_size};
use crate::foreign;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

const STALE: &str = "원문이 바뀌었습니다. 편집할 항목을 다시 선택하세요.";
const INVALID: &str = "수정할 문법 구간을 확인하세요.";

pub fn revision(text: &str) -> String {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    format!("{:016x}", h.finish())
}

#[derive(Serialize)]
pub(super) struct Field<'a> {
    id: String,
    line: usize,
    label: &'a str,
    kind: &'static str,
    hint: String,
    #[serde(skip)]
    offsets: Vec<usize>,
}

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s.chars().all(word)
        && s.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && !matches!(
            s.to_ascii_lowercase().as_str(),
            "startuml"
                | "enduml"
                | "end"
                | "graph"
                | "flowchart"
                | "direction"
                | "subgraph"
                | "class"
                | "state"
                | "actor"
                | "interface"
                | "participant"
                | "component"
                | "object"
                | "entity"
                | "node"
                | "note"
                | "title"
                | "as"
                | "style"
                | "section"
                | "group"
                | "usecase"
                | "rectangle"
                | "package"
                | "skinparam"
                | "block"
                | "columns"
                | "space"
                | "classdef"
                | "click"
                | "linkstyle"
                | "true"
                | "false"
                | "null"
        )
}

// PlantUML can reuse a type keyword as a name in an explicit declaration or
// a bracketed component. Keep bare keywords out of the symbol table.
fn named_slot(line: &str, start: usize, end: usize) -> bool {
    let before = line[..start].trim_start_matches('\u{feff}').trim();
    (before.ends_with('[') && line[end..].starts_with(']'))
        || matches!(
            before,
            "class" | "object" | "actor" | "component" | "interface" | "entity" | "node"
        )
}

fn type_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "class" | "object" | "actor" | "component" | "interface" | "entity" | "node"
    )
}

fn json_tokens(input: &str, mut emit: impl FnMut(&str, usize, &'static str)) {
    let (mut quote, mut escape, mut line) = (false, false, 1usize);
    let mut start = None;
    for (n, c) in input
        .char_indices()
        .chain(std::iter::once((input.len(), ' ')))
    {
        if c == '\n' {
            line += 1;
        }
        if escape {
            escape = false;
            continue;
        }
        if quote && c == '\\' {
            escape = true;
            continue;
        }
        if c == '"' {
            quote = !quote;
            continue;
        }
        if quote {
            continue;
        }
        if c.is_whitespace() || "[]{},:".contains(c) {
            if let Some(i) = start.take() {
                let token = &input[i..n];
                if matches!(token, "true" | "false") {
                    emit(token, line - usize::from(c == '\n'), "boolean");
                } else if token.len() <= 64 && token.parse::<serde_json::Number>().is_ok() {
                    emit(token, line - usize::from(c == '\n'), "number");
                }
            }
        } else {
            start.get_or_insert(n);
        }
    }
}

// Only plain tokens can be renamed. Preserve quoted display text, directives,
// links, styles and comments. A second parse verifies the complete node/edge map.
fn symbols<'a>(input: &'a str, family: &str) -> BTreeMap<&'a str, Vec<(usize, usize)>> {
    let mut found = BTreeMap::<&str, Vec<(usize, usize)>>::new();
    let mut block_comment = false;
    let mut opaque = None;
    let mut front = false;
    let git = family.trim_end_matches(':') == "gitGraph";
    for (line, raw) in input.lines().enumerate() {
        let s = raw.trim_start_matches('\u{feff}').trim();
        if block_comment || s.starts_with("/'") {
            block_comment = !s.contains("'/");
            continue;
        }
        if let Some(end) = opaque {
            if s == end || s == "endnote" {
                opaque = None
            }
            continue;
        }
        if s == "---" {
            front = !front;
            continue;
        }
        if front
            || s.is_empty()
            || ["%%", "//", "'", "!", "@", "#"]
                .iter()
                .any(|p| s.starts_with(p))
        {
            continue;
        }
        if s.starts_with("<style>") {
            if !s.contains("</style>") {
                opaque = Some("</style>")
            }
            continue;
        }
        let key = s.split_whitespace().next().unwrap_or("");
        if key == "note" {
            // A multi-line note may carry a URL. Rename its target only.
            let header = s.split("[[").next().unwrap_or(s);
            if !header.contains([':', '"']) {
                opaque = Some("end note");
            }
            let mut parts = header.split_whitespace().skip(1);
            if matches!(parts.next(), Some("left" | "right" | "top" | "bottom"))
                && parts.next() == Some("of")
                && let Some(target) = parts.next().map(|v| v.trim_end_matches(':'))
                && identifier(target)
            {
                found
                    .entry(target)
                    .or_default()
                    .push((line + 1, target.as_ptr() as usize - input.as_ptr() as usize));
            }
            continue;
        }
        if matches!(
            key,
            "title" | "caption" | "footer" | "header" | "note" | "skinparam" | "legend"
        ) {
            continue;
        }
        let mut code = s;
        if git {
            if !matches!(key, "branch" | "checkout" | "switch" | "merge") {
                continue;
            }
            code = s[key.len()..].split_whitespace().next().unwrap_or("");
        } else if key == family
            && matches!(
                family,
                "flowchart"
                    | "graph"
                    | "classDiagram"
                    | "stateDiagram"
                    | "stateDiagram-v2"
                    | "erDiagram"
                    | "sequenceDiagram"
                    | "zenuml"
            )
        {
            continue;
        }
        let mut iter = code.char_indices().peekable();
        let mut quote = None;
        while let Some((i, c)) = iter.next() {
            if let Some(end) = quote {
                if c == end {
                    quote = None
                } else if c == '\\' {
                    iter.next();
                }
                continue;
            }
            if matches!(c, '"' | '\u{60}') {
                quote = Some(c);
                continue;
            }
            if c == '\''
                || code[i..].starts_with("%%")
                || code[i..].starts_with("[[")
                || code[i..].starts_with("//")
            {
                break;
            }
            if c == ':'
                && !code[i..].starts_with(":::")
                && (i == 0 || code[..i].ends_with(char::is_whitespace))
                && !(family == "usecase" && code[i + 1..].contains(':'))
            {
                break;
            }
            if !word(c) {
                continue;
            }
            while iter.peek().is_some_and(|(_, cc)| word(*cc)) {
                iter.next();
            }
            let end = iter.peek().map_or(code.len(), |(n, _)| *n);
            if code[..i].ends_with(['#', '@', '$', '.']) || code[end..].starts_with('.') {
                continue;
            }
            let id = &code[i..end];
            if i == 0
                && matches!(
                    id,
                    "abstract"
                        | "card"
                        | "artifact"
                        | "database"
                        | "cloud"
                        | "actor"
                        | "file"
                        | "folder"
                        | "rectangle"
                        | "enum"
                        | "map"
                        | "queue"
                        | "storage"
                        | "action"
                        | "agent"
                        | "annotation"
                        | "boundary"
                        | "circle"
                        | "control"
                        | "frame"
                        | "collections"
                        | "person"
                        | "stack"
                        | "label"
                        | "interface"
                        | "usecase"
                        | "package"
                )
            {
                continue;
            }
            if identifier(id) || type_name(id) && named_slot(code, i, end) {
                found
                    .entry(id)
                    .or_default()
                    .push((line + 1, id.as_ptr() as usize - input.as_ptr() as usize))
            }
        }
    }
    found
}

pub(super) fn fields<'a>(input: &'a str, data: &Value) -> Vec<Field<'a>> {
    let family = data["diagramType"].as_str().unwrap_or("");
    let rev = revision(input);
    let mut out = Vec::new();
    let mut add = |value: &'a str, line, kind, hint: String, offsets: Vec<usize>| {
        out.push(Field {
            id: format!("field:{rev}:{}", offsets[0]),
            line,
            kind,
            label: value,
            hint,
            offsets,
        });
    };
    if family == "json"
        && let Some((_, body)) = input.split_once('\n')
        && let Some((body, _)) = body.rsplit_once("@endjson")
        && serde_json::from_str::<Value>(body).is_ok()
    {
        json_tokens(body, |v, line, kind| {
            let pos = v.as_ptr() as usize - input.as_ptr() as usize;
            add(
                &input[pos..pos + v.len()],
                line + 1,
                kind,
                "JSON".into(),
                vec![pos],
            );
        });
    }
    if matches!(
        family.trim_end_matches(':'),
        "gitGraph"
            | "flowchart"
            | "graph"
            | "block"
            | "block-beta"
            | "classDiagram"
            | "classDiagram-v2"
            | "class"
            | "interface"
            | "state"
            | "stateDiagram"
            | "stateDiagram-v2"
            | "erDiagram"
            | "entity"
            | "object"
            | "chen"
            | "component"
            | "deployment"
            | "usecase"
            | "usecase-beta"
            | "sequenceDiagram"
            | "sequence"
            | "zenuml"
            | "nwdiag"
    ) {
        let git = family.trim_end_matches(':') == "gitGraph";
        let node_ids: HashSet<_> = data["diagram"]["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|n| n["id"] == n["label"])
            .filter_map(|n| n["id"].as_str())
            .collect();
        if git || !node_ids.is_empty() {
            let declared = if git {
                input
                    .lines()
                    .filter_map(|s| s.trim().strip_prefix("branch ")?.split_whitespace().next())
                    .collect::<HashSet<_>>()
            } else {
                HashSet::new()
            };
            for (id, refs) in symbols(input, family) {
                let line = refs[0].0;
                if git {
                    if id == "main" || !declared.contains(id) {
                        continue;
                    }
                } else if !node_ids.contains(id) {
                    continue;
                }
                add(
                    id,
                    line,
                    if git { "branch" } else { "identifier" },
                    format!("참조 {}곳 함께 변경", refs.len()),
                    refs.into_iter().map(|(_, pos)| pos).collect(),
                );
            }
        }
    }
    out.sort_by_key(|v| v.offsets[0]);
    out
}

// Resolve by the exact byte position in the reconstructed document. A label,
// comment or similarly named token must never become an identifier edit.
pub(crate) fn rename_reference(
    text: &str,
    start: usize,
    old: &str,
    value: &str,
) -> Result<Option<String>, String> {
    let info = foreign::inspect(format(text), text)?;
    let Some(symbol) = fields(text, &info).into_iter().find(|f| {
        matches!(f.kind, "identifier" | "branch") && f.label == old && f.offsets.contains(&start)
    }) else {
        return Ok(None);
    };
    field(text, &symbol.id, value).map(Some)
}

fn field(text: &str, id: &str, label: &str) -> Result<String, String> {
    let lang = format(text);
    let info = foreign::inspect(lang, text)?;
    let field = fields(text, &info)
        .into_iter()
        .find(|v| v.id == id)
        .ok_or(STALE)?;
    if field.label == label {
        return Ok(text.into());
    }
    match field.kind {
        "number" if label.len() <= 64 && label.parse::<serde_json::Number>().is_ok() => {}
        "boolean" if matches!(label, "true" | "false") => {}
        "identifier" | "branch"
            if identifier(label)
                || (lang == "plantuml"
                    && field.kind == "identifier"
                    && type_name(label)
                    && field.offsets.iter().all(|&pos| {
                        let start = text[..pos].rfind('\n').map_or(0, |i| i + 1);
                        named_slot(&text[start..], pos - start, pos - start + field.label.len())
                    })) =>
        {
            if field.kind == "branch" && label == "main"
                || symbols(text, info["diagramType"].as_str().unwrap_or("")).contains_key(label)
            {
                return Err("이미 사용 중인 이름입니다. 다른 이름을 입력하세요.".into());
            }
        }
        _ => return Err("값의 형식 또는 식별자를 확인하세요.".into()),
    }
    let mut next = String::new();
    let mut cursor = 0;
    for pos in &field.offsets {
        next.push_str(&text[cursor..*pos]);
        next.push_str(label);
        cursor = *pos + field.label.len();
        if next.len() > 256 * 1024 {
            return Err("수정 결과가 256 KiB를 초과합니다.".into());
        }
    }
    next.push_str(&text[cursor..]);
    validate_size(&next)?;
    let new = foreign::inspect(lang, &next)?;
    if new["diagramType"] != info["diagramType"] {
        return Err(INVALID.into());
    }
    if field.kind == "identifier" {
        let mut expected = info["diagram"].clone();
        for n in expected["nodes"].as_array_mut().ok_or(INVALID)? {
            if n["id"] == field.label {
                n["id"] = label.into();
                n["label"] = label.into();
            }
            if n["kind"] == "annotation" && n["properties"]["uml.note.target"] == field.label {
                n["properties"]["uml.note.target"] = label.into();
            }
        }
        for edge in expected["edges"].as_array_mut().ok_or(INVALID)? {
            for name in ["from", "to"] {
                if edge[name] == field.label {
                    edge[name] = label.into()
                }
            }
        }
        let same_literals = info["edits"]
            .as_array()
            .ok_or(INVALID)?
            .iter()
            .map(|e| (&e["line"], &e["kind"], &e["label"]))
            .eq(new["edits"]
                .as_array()
                .ok_or(INVALID)?
                .iter()
                .map(|e| (&e["line"], &e["kind"], &e["label"])));
        if !same_literals || expected != new["diagram"] {
            return Err("연결 또는 다른 항목이 바뀌어 식별자를 수정하지 않았습니다.".into());
        }
    }
    Ok(next)
}

// A range replaces only selected row contents. Mixed LF / CRLF delimiters
// outside the selection and the first BOM are byte-for-byte preserved.
fn range(text: &str, id: &str, value: &str) -> Result<String, String> {
    let mut parts = id.split(':').skip(1);
    if parts.next() != Some(&revision(text)) {
        return Err(STALE.into());
    }
    let first = parts
        .next()
        .and_then(|v| v.parse::<usize>().ok())
        .ok_or(INVALID)?;
    let last = parts
        .next()
        .and_then(|v| v.parse::<usize>().ok())
        .ok_or(INVALID)?;
    if first == 0 || last < first || parts.next().is_some() || value.contains(['\r', '\u{feff}']) {
        return Err(INVALID.into());
    }
    let body = text.strip_prefix('\u{feff}').unwrap_or(text);
    let start = body
        .split_inclusive('\n')
        .take(first - 1)
        .map(str::len)
        .sum::<usize>();
    let rows = body[start..]
        .split_inclusive('\n')
        .take(last - first + 1)
        .collect::<Vec<_>>();
    if rows.len() != last - first + 1 {
        return Err(INVALID.into());
    }
    let count = rows.iter().map(|s| s.len()).sum::<usize>();
    let newline = if rows.iter().any(|v| v.ends_with("\r\n"))
        || !rows[0].contains('\n') && text.contains("\r\n")
    {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = text[..text.len() - body.len() + start].to_owned();
    for (i, s) in value.split('\n').enumerate() {
        if i > 0 {
            out.push_str(
                rows.get(i - 1)
                    .and_then(|r| terminator(r))
                    .unwrap_or(newline),
            );
        }
        out.push_str(s)
    }
    out.push_str(terminator(rows.last().ok_or(INVALID)?).unwrap_or(""));
    out.push_str(&body[start + count..]);
    if format(&out) != format(text) {
        return Err("원문 편집은 같은 언어에서만 가능합니다.".into());
    }
    Ok(out)
}
fn terminator(s: &str) -> Option<&'static str> {
    if s.ends_with("\r\n") {
        Some("\r\n")
    } else if s.ends_with('\n') {
        Some("\n")
    } else {
        None
    }
}

pub fn edit(text: &str, id: &str, value: &str) -> Result<String, String> {
    validate_size(text)?;
    validate_size(value)?;
    let lang = format(text);
    if lang == "flow" && id.starts_with("view:") {
        return crate::foreign::view::edit(text, id, value);
    }
    if lang == "flow" {
        return Err(INVALID.into());
    }
    let result = if id.starts_with("range:") {
        range(text, id, value)?
    } else if id.starts_with("field:") {
        field(text, id, value)?
    } else {
        return foreign::edit(lang, text, id, value);
    };
    validate_size(&result)?;
    crate::standalone::render(lang, &result)?;
    Ok(result)
}
