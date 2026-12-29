//! Structured Flow statements for diagrams that cannot be reduced to nodes and edges.
//! A statement interleaves named editable values with literal punctuation and
//! formatting. Compile them to the existing in-process Rust dialect front end.
//! The .flow file requires neither the imported file nor a saved image.
mod data;
mod objects;
mod schedules;
mod structured;
use super::{Analysis, analyze, chart_records, model_records};
use crate::{Diagram, Error, Kind, Warning, drawio_import::Page, parser, source, standalone};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Serialize;
use serde_json::{Value, json};
use std::fmt::Write;

#[derive(Debug, Serialize)]
pub struct View {
    pub scene: objects::Scene,
    pub family: String,
    pub language: String,
    pub records: Vec<Record>,
    pub unsupported: Vec<String>,
    pub recovery: Option<String>,
    pub partial: bool,
    pub unresolved: Vec<usize>,
    pub blocks: Vec<Value>,
    #[serde(skip)]
    compiled: String,
    #[serde(skip)]
    svg: String,
}
#[derive(Debug, Serialize)]
pub struct Record {
    pub role: String,
    pub line: usize,
    pub fields: Vec<Field>,
}
#[derive(Debug, Serialize)]
pub struct Field {
    pub id: String,
    #[serde(skip)]
    bytes: std::ops::Range<usize>,
    #[serde(skip)]
    source_start: usize,
    pub kind: String,
    pub value: String,
    pub start: usize,
    pub end: usize,
}

impl View {
    pub fn source(&self) -> &str {
        &self.compiled
    }
    pub fn svg(&self) -> &str {
        &self.svg
    }
    pub fn warnings(&self) -> Vec<Warning> {
        let mut out = Vec::new();
        if let Some(reason) = &self.recovery {
            out.push(Warning {
                code: "view_recovery",
                line: 1,
                message: reason.clone(),
            });
        }
        if !self.unsupported.is_empty() {
            out.push(Warning {
                code: "view_render",
                line: 1,
                message: format!("렌더링 제약 {}건 · 원문 대조 필요", self.unsupported.len()),
            });
        }
        if self.partial {
            out.push(Warning {
                code: "view_projection",
                line: self.unresolved.first().copied().unwrap_or(1),
                message: format!("그래프 분석 범위 제한 · {}개 지점", self.unresolved.len()),
            });
        }
        out
    }
    pub fn audit(&self, d: &Diagram, profile: &str) -> Value {
        let (components, cycles, missing) = data::topology(d);
        let issues:Vec<_>=self.warnings().into_iter().map(|w|json!({"severity":"warning","line":w.line,"code":w.code,"message":w.message,"fix":"세부 필드 및 원문 대조"})).collect();
        json!({"profile":profile,"passed":issues.is_empty()||profile=="standard",
          "errors":0,"warnings":issues.len(),"recommendations":0,
          "coverage":{"nodes":d.nodes.len(),"edges":d.edges.len(),"objects":self.scene.shapes.len(),"unresolved":self.unresolved,"cycles":cycles,"missing":missing,"components":components,"owners":0,"sources":0,
          "records":self.records.len(),"fields":self.records.iter().map(|r|r.fields.len()).sum::<usize>(),"geometryChecked":false},
          "diagnostics":issues,"unsupported":self.unsupported})
    }
    // The vector preview in a draw.io document is portable. The accompanying
    // data-flow stores the actual editable records, and is verified on read.
    pub fn drawio(&self, title: &str) -> String {
        self.scene.drawio(&self.svg, title)
    }
    // Compare old single-image documents only when the complete SVG still matches.
    pub(crate) fn legacy(&self, title: &str) -> String {
        let size = self
            .svg
            .split_once("viewBox=\"")
            .and_then(|(_, s)| s.split_once('"'))
            .map(|(s, _)| {
                let mut dims = s
                    .split_whitespace()
                    .skip(2)
                    .map(|n| n.parse::<f64>().unwrap_or(0.0));
                (dims.next().unwrap_or(0.0), dims.next().unwrap_or(0.0))
            })
            .filter(|(w, h)| w.is_finite() && h.is_finite() && *w > 0. && *h > 0.)
            .unwrap_or((960., 640.));
        let (w, h) = size;
        let encoded = STANDARD.encode(&self.svg);
        let name = crate::render::xml(title);
        format!(
            r#"<mxfile host="MUMU"><diagram id="flow" name="{name}"><mxGraphModel grid="1" page="0"><root><mxCell id="0"/><mxCell id="1" parent="0"/><mxCell id="view" vertex="1" parent="1" style="shape=image;aspect=fixed;image=data:image/svg+xml,{encoded};"><mxGeometry x="20" y="20" width="{w}" height="{h}" as="geometry"/></mxCell></root></mxGraphModel></diagram></mxfile>"#
        )
    }
}

fn identifier(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}
fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}
type Span = (usize, usize, &'static str);

// Keep delimiters, indentation, escaped text and comments in their own ranges.
// Additional analysis slots use actual borrowed byte offsets, never a find by label.
fn fields(line: &str, family: &str, known: &[Span]) -> (&'static str, Vec<Span>) {
    let t = line.trim();
    if t.is_empty() {
        return ("space", vec![]);
    }
    if t.starts_with("@start")
        || t.starts_with("@end")
        || t == family
        || t.starts_with("%%")
        || t.starts_with("//")
        || t.starts_with('\'')
    {
        return (
            if t.starts_with("@end") {
                "end"
            } else if t.starts_with('@') || t == family {
                "begin"
            } else {
                "comment"
            },
            vec![],
        );
    }
    if matches!(
        t,
        "listsprite" | "listsprites" | "colors" | "listopeniconic" | "help themes" | "commit"
    ) || t.starts_with("%get_all_") && t.ends_with(')')
    {
        let begin = line.len() - line.trim_start().len();
        let command = t.split(['(', ' ']).next().unwrap_or(t);
        return (
            if t == "commit" { "commit" } else { "catalog" },
            vec![(begin, begin + command.len(), "command")],
        );
    }
    let (role, mut spans) = chart_records::classify(family, line)
        .or_else(|| model_records::classify(family, line))
        .unwrap_or(("statement", vec![]));
    if matches!(role, "link" | "directive" | "resource") || t.starts_with("<svg") {
        return (role, vec![]);
    }
    spans.retain(|(s, e, k)| s < e && line.get(*s..*e).is_some() && identifier(k));
    for &(s, e, k) in known {
        if s < e && line.get(s..e).is_some() && !spans.iter().any(|(a, b, _)| s < *b && e > *a) {
            spans.push((s, e, k));
        }
    }
    if spans.is_empty() && !t.starts_with('!') && !t.contains("://") {
        // Numeric and quoted scalar values are still editable on extension lines.
        let mut chars = line.char_indices();
        while let Some((s, c)) = chars.next() {
            if c == '"' {
                while let Some((e, b)) = chars.next() {
                    if b == '\\' {
                        chars.next();
                    } else if b == '"' {
                        if e > s + 1 {
                            spans.push((s + 1, e, "text"));
                        }
                        break;
                    }
                }
            } else if c.is_ascii_digit()
                && (s == 0 || line[..s].ends_with([' ', ':', ',', '=', '[', '(']))
            {
                let e = s + line.as_bytes()[s..]
                    .iter()
                    .take_while(|b| b.is_ascii_digit())
                    .count();
                if e == line.len() || line[e..].starts_with([' ', ',', ']', ')', ';']) {
                    spans.push((s, e, "number"))
                }
            }
        }
    }
    spans.sort_unstable();
    (role, spans)
}

pub(super) fn convert(input: &str, lang: &str, a: Analysis<'_>) -> Result<Page, String> {
    let family = a.family.trim_end_matches(':');
    if !identifier(family) {
        return Err("알 수 없는 문서 유형".into());
    }
    let mut flow = format!(
        "view {lang} {family}{}:\n",
        if input.starts_with('\u{feff}') {
            " bom"
        } else {
            ""
        }
    );
    let mut absolute = usize::from(input.starts_with('\u{feff}')) * 3;
    let mut slots = a.edits.iter().peekable();
    for (i, raw) in input[absolute..].split_inclusive('\n').enumerate() {
        let (line, ending) = if let Some(s) = raw.strip_suffix("\r\n") {
            (s, " crlf")
        } else if let Some(s) = raw.strip_suffix('\n') {
            (s, "")
        } else {
            (raw, " eof")
        };
        let mut known = vec![];
        while slots.peek().is_some_and(|s| s.line <= i + 1) {
            let slot = slots.next().unwrap();
            if slot.start >= absolute && slot.line == i + 1 {
                let start = slot.start - absolute;
                known.push((start, start + slot.label.len(), slot.kind));
            }
        }
        absolute += raw.len();
        let (role, ranges) = fields(line, family, &known);
        write!(flow, "    {role}").unwrap();
        let mut at = 0;
        for (begin, end, kind) in ranges {
            if begin < at {
                continue;
            }
            if begin > at {
                write!(flow, " {}", quote(&line[at..begin])).unwrap();
            }
            write!(flow, " {kind} {}", quote(&line[begin..end])).unwrap();
            at = end;
        }
        if at < line.len() {
            write!(flow, " {}", quote(&line[at..])).unwrap();
        }
        writeln!(flow, "{ending}").unwrap();
    }
    let d = crate::parse(&flow).map_err(|e| e.to_string())?;
    if !d.view.as_ref().is_some_and(|v| v.source() == input) {
        return Err("원문 복원 불일치".into());
    }
    let warnings = crate::check(&d).into_iter().map(|w| w.message).collect();
    Ok(Page {
        name: d.title,
        flow,
        warnings,
    })
}

fn err(line: usize, msg: impl Into<String>) -> Error {
    Error {
        line,
        error: msg.into(),
    }
}
pub(crate) fn parse(flow: &str) -> Result<Diagram, Error> {
    let mut lines = flow
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, s)| !s.trim().is_empty());
    let (at, header) = lines.next().ok_or_else(|| err(1, "view 헤더 누락"))?;
    let head = header
        .trim()
        .strip_suffix(':')
        .ok_or_else(|| err(at + 1, "view 헤더 끝 콜론 누락"))?;
    let tokens = head.split_whitespace().collect::<Vec<_>>();
    let (lang, family, bom) = match tokens.as_slice() {
        ["view", lang, family] => (*lang, *family, false),
        ["view", lang, family, "bom"] => (*lang, *family, true),
        _ => return Err(err(at + 1, "view 언어 유형 형식 오류")),
    };
    if !matches!(lang, "mermaid" | "plantuml") || !identifier(family) {
        return Err(err(at + 1, "지원 형식 외 view 헤더"));
    }
    let revision = source::revision(flow);
    let mut compiled = String::new();
    if bom {
        compiled.push('\u{feff}');
    }
    let mut records = Vec::new();
    let mut eof = false;
    let mut adjustments = std::collections::BTreeMap::new();
    for (idx, row) in lines {
        let line = idx + 1;
        let fail = |s: &str| err(line, s);
        if !row.starts_with([' ', '\t']) {
            return Err(fail("view 들여쓰기 또는 마지막 행 오류"));
        }
        let mut tokens = parser::tokens(row, line)?;
        if tokens.is_empty() {
            continue;
        }
        let role = tokens[0];
        if role == "adjust" {
            let [_, key, color, x, y] = tokens.as_slice() else {
                return Err(fail("도형 조정 문법 오류"));
            };
            let value = objects::adjustment(line, &[color.trim_matches('"'), x, y])
                .map_err(|message| fail(&message))?;
            if adjustments.insert((*key).to_owned(), value).is_some() {
                return Err(fail("도형 조정 중복"));
            }
            continue;
        }
        if eof || !adjustments.is_empty() {
            return Err(fail("도형 조정 또는 마지막 행 순서 오류"));
        }
        if !identifier(role) {
            return Err(fail("항목 유형 오류"));
        }
        let ending = match tokens.last().copied() {
            Some("eof") if tokens.len() > 1 => {
                tokens.pop();
                eof = true;
                ""
            }
            Some("crlf") if tokens.len() > 1 => {
                tokens.pop();
                "\r\n"
            }
            _ => "\n",
        };
        let mut fields = Vec::new();
        let mut cursor = 1;
        let mut offset = 0;
        let mut pos = 0;
        while cursor < tokens.len() {
            let word = tokens[cursor];
            let kind = if word.starts_with('"') {
                None
            } else {
                if !identifier(word) {
                    return Err(fail("필드명 오류"));
                }
                cursor += 1;
                Some(word)
            };
            let token = tokens.get(cursor).ok_or_else(|| fail("필드 값 누락"))?;
            let value =
                serde_json::from_str::<String>(token).map_err(|_| fail("필드 따옴표 오류"))?;
            if value.contains(['\n', '\0']) {
                return Err(fail("필드 내 개행·NUL 차단"));
            }
            let source_start = compiled.len();
            compiled.push_str(&value);
            if let Some(kind) = kind {
                let span = row
                    .as_bytes()
                    .subslice_range(token.as_bytes())
                    .ok_or_else(|| fail("필드 위치 오류"))?;
                pos += row[offset..span.start].encode_utf16().count();
                let end = pos + token.encode_utf16().count();
                fields.push(Field {
                    id: format!("view:{revision}:{line}:{pos}"),
                    bytes: span.start..span.end,
                    source_start,
                    kind: kind.to_owned(),
                    value,
                    start: pos,
                    end,
                });
                pos = end;
                offset = span.end;
            }
            cursor += 1;
        }
        compiled.push_str(ending);
        records.push(Record {
            role: role.to_owned(),
            line,
            fields,
        });
    }
    if records.is_empty() || source::format(&compiled) != lang {
        return Err(err(1, "view 본문 형식 불일치"));
    }
    source::validate_size(&compiled).map_err(|e| err(1, e))?;
    let mut a = analyze(lang, &compiled).map_err(|e| err(1, e))?;
    // Earlier imports classified card-only deployment diagrams as sequences.
    let legacy_card = lang == "plantuml"
        && family == "sequence"
        && a.family == "deployment"
        && compiled.lines().any(|s| s.trim().starts_with("card "));
    if a.family.trim_end_matches(':') != family && !legacy_card {
        return Err(err(1, "view 도표 유형 불일치"));
    }
    let mut output = standalone::preview(lang, &compiled).map_err(|e| err(1, e))?;
    let mut scene = objects::Scene::read(&output.svg, &revision).map_err(|e| err(1, e))?;
    if !adjustments.is_empty() {
        output.svg = scene
            .apply(&output.svg, adjustments)
            .map_err(|e| err(1, e))?;
    }
    let gaps = std::mem::take(&mut a.gaps);
    let contexts = std::mem::take(&mut a.blocks);
    let projected = a.project();
    let base = projected.is_some();
    let mut d = projected.unwrap_or_else(|| Diagram {
        kind: Kind::Flow,
        title: family.into(),
        direction: "down".into(),
        theme: "default".into(),
        isometric: false,
        groups: vec![],
        nodes: vec![],
        edges: vec![],
        view: None,
    });
    if d.title.trim().is_empty()
        || d.title.chars().count() > 200
        || d.title.chars().any(char::is_control)
    {
        d.title = family.into();
    }
    for n in &mut d.nodes {
        if let Some(rec) = records.get(n.line.saturating_sub(1)) {
            n.line = rec.line;
        }
    }
    for e in &mut d.edges {
        if let Some(rec) = records.get(e.line.saturating_sub(1)) {
            e.line = rec.line;
        }
    }
    let (blocks, mut unresolved) = if base {
        data::context(&compiled, &records, &d, contexts, &gaps)
    } else if let Some(native) = structured::project(family, &compiled, &records)
        .or_else(|| schedules::project(family, &compiled, &records))
    {
        d = native;
        let partial = d
            .nodes
            .iter()
            .filter(|n| n.properties.contains_key("flow.incomplete"))
            .map(|n| n.line)
            .collect();
        (vec![], partial)
    } else {
        (vec![], data::project(family, &compiled, &records, &mut d))
    };
    if d.nodes.is_empty() {
        unresolved.push(1);
    }
    unresolved.sort_unstable();
    unresolved.dedup();
    if d.title.trim().is_empty()
        || d.title.chars().count() > 200
        || d.title.chars().any(char::is_control)
    {
        d.title = family.into();
    }
    let partial = !unresolved.is_empty();
    d.view = Some(View {
        blocks,
        unresolved,
        language: lang.to_owned(),
        family: family.to_owned(),
        compiled,
        records,
        partial,
        unsupported: output.unsupported,
        scene,
        recovery: None,
        svg: output.svg,
    });
    Ok(d)
}
// Replace only the chosen JSON literal. Revision binding prevents a stale panel
// from applying an edit to a similarly named field in a different statement.
pub(crate) fn edit(flow: &str, id: &str, value: &str) -> Result<String, String> {
    let old = crate::parse(flow).map_err(|e| e.to_string())?;
    let view = old.view.as_ref().ok_or("구조 문법 필요")?;
    if id.contains(":object:") {
        return view.scene.edit(flow, id, value);
    }
    let (record, field) = view
        .records
        .iter()
        .find_map(|r| r.fields.iter().find(|f| f.id == id).map(|f| (r, f)))
        .ok_or("편집 기준 변경 · 항목 재선택 필요")?;
    if field.value == value {
        return Ok(flow.to_owned());
    }
    if value.trim().is_empty()
        || value.chars().any(char::is_control)
        || (field.kind == "number"
            && field.value.parse::<f64>().is_ok()
            && !value.parse::<f64>().is_ok_and(f64::is_finite))
        || (field.kind == "boolean" && !matches!(value, "true" | "false"))
        || (field.kind == "command"
            && !matches!(
                value,
                "listsprite"
                    | "listsprites"
                    | "colors"
                    | "listopeniconic"
                    | "help"
                    | "commit"
                    | "%get_all_theme"
                    | "%get_all_stdlib"
            ))
    {
        return Err("필드 값 또는 자료형 오류".into());
    }
    // Reuse the source editor's symbol table and its full graph comparison
    // so that a renamed endpoint keeps every inbound and outbound link.
    if (view.family == "gitGraph"
        || old
            .nodes
            .iter()
            .any(|n| n.id == field.value && n.label == field.value))
        && matches!(
            field.kind.as_str(),
            "source"
                | "target"
                | "identifier"
                | "key"
                | "name"
                | "label"
                | "branch"
                | "node"
                | "participant"
        )
        && let Some(renamed) =
            source::rename_reference(view.source(), field.source_start, &field.value, value)?
    {
        let analysis = analyze(&view.language, &renamed)?;
        let mut page = convert(&renamed, &view.language, analysis)?;
        for row in flow
            .lines()
            .filter(|line| line.trim_start().starts_with("adjust "))
        {
            writeln!(page.flow, "{row}").unwrap();
        }
        let result = crate::parse(&page.flow).map_err(|e| e.to_string())?;
        let new = result.view.ok_or("구조 문법 누락")?;
        if new.unsupported.len() > view.unsupported.len()
            || new.recovery.is_some() && view.recovery.is_none()
        {
            return Err("식별자 변경 후 렌더링 제약 증가".into());
        }
        return Ok(page.flow);
    }
    let row = flow.lines().nth(record.line - 1).ok_or("대상 행 누락")?;
    let base = flow
        .as_bytes()
        .subslice_range(row.as_bytes())
        .ok_or("행 위치 오류")?
        .start;
    let mut next = flow.to_owned();
    next.replace_range(
        base + field.bytes.start..base + field.bytes.end,
        &quote(value),
    );
    let d = crate::parse(&next).map_err(|e| e.to_string())?;
    let new = d.view.as_ref().ok_or("구조 문법 누락")?;
    if view.recovery.is_none() && new.recovery.is_some()
        || old.nodes.len() != d.nodes.len()
        || old.edges.len() != d.edges.len()
        || old
            .edges
            .iter()
            .zip(&d.edges)
            .any(|(a, b)| a.from != b.from || a.to != b.to)
        || new.unsupported.len() > view.unsupported.len()
    {
        return Err("구조 변경 감지 · 문법에서 참조 관계 동시 수정 필요".into());
    }
    Ok(next)
}
