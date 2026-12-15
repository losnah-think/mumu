//! A single Rust path for the CLI, HTTP service and WebAssembly. No subprocess,
//! filesystem or network input is available to a diagram.
mod blocks;
mod charts;
mod dialect;
mod graph_options;
mod network;
mod preprocessing;
mod sequence;
pub(crate) mod specialty;
mod sprites;
mod timing;
use crate::{foreign, render::xml as escape, source};
use std::fmt::Write;
pub(crate) use timing::time as timing_time;

#[derive(Debug)]
pub struct Output {
    pub svg: String,
    pub unsupported: Vec<String>,
}

pub fn render(lang: &str, source: &str) -> Result<Output, String> {
    source::validate_size(source)?;
    if source.trim().is_empty() || source::format(source) != lang {
        return Err("입력 형식과 문법을 확인하세요.".into());
    }
    let text = source.trim_start_matches('\u{feff}');
    let mut output = match lang {
        "mermaid" => {
            let normalized = dialect::join_markdown(text)?;
            let mut page = page(lang, &normalized)?;
            if normalized != text {
                page.unsupported
                    .push("줄이 여러 개인 Markdown 문구의 행을 합쳐서 표시했습니다.".into());
            }
            page
        }
        "plantuml" => plant(text)?,
        _ => return Err("Mermaid 또는 PlantUML 원문이 필요합니다.".into()),
    };
    if output.svg.len() > 8 * 1024 * 1024 {
        return Err("SVG 결과가 8 MiB를 초과합니다.".into());
    }
    output.unsupported.sort();
    output.unsupported.dedup();
    Ok(output)
}

pub(crate) fn builtin_json(request: &str) -> Option<(&'static str, &'static str)> {
    // Only the declarations implemented in this engine can be resolved.
    match request.trim() {
        "%get_all_theme()" => Some((
            r#"["default","corporate","handdrawn","colorblind-safe","dark"]"#,
            "테마",
        )),
        "%get_all_stdlib()" => Some((r#"["archimate"]"#, "내장 라이브러리")),
        "%get_all_stdlib(detailed)" => Some((
            r#"{"archimate":{"entry":"archimate/Archimate","implementation":"Rust","support":"partial"}}"#,
            "내장 라이브러리",
        )),
        _ => None,
    }
}

// Diagnostics belong to the interactive preview. CLI validation and source edits
// must still fail if the input contains a false assertion or malformed grammar.
pub fn preview(lang: &str, source: &str) -> Result<Output, String> {
    match render(lang, source) {
        Err(reason) if lang == "plantuml" => {
            let text = source.trim_start_matches('\u{feff}').trim();
            if reason.ends_with("전처리 단언 조건이 거짓입니다.") {
                return preprocessing::assertion_report(text).ok_or(reason);
            }
            if reason.contains("닫는 괄호") {
                return specialty::ebnf_preview(text).unwrap_or(Err(reason));
            }
            Err(reason)
        }
        result => result,
    }
}

fn plant(text: &str) -> Result<Output, String> {
    if let Some(result) = sprites::catalog(text) {
        return result;
    }
    let mut pages = Vec::new();
    let mut body = String::new();
    let mut header = None;
    let mut comment = false;
    let mut total = 0;
    let mut redundant = false;
    let mut ignore_pages = false;
    for (i, line) in text.lines().enumerate() {
        let s = line.trim();
        if comment || s.starts_with("/'") {
            comment = !s.contains("'/");
            continue;
        }
        if s.is_empty() || s.starts_with('\'') {
            continue;
        }
        if s == "@enduml" && header.is_none() && !pages.is_empty()
            || s == "@startuml" && header == Some(s) && body.is_empty()
        {
            redundant = true;
            continue;
        }
        if s.starts_with("@start") && header.is_none() {
            let kind = s.split_whitespace().next().unwrap_or("");
            if kind.len() == 6 {
                return Err(format!("{}행 · 시작 형식이 없습니다.", i + 1));
            }
            header = Some(kind);
            ignore_pages = false;
            continue;
        }
        let Some(kind) = header else {
            return Err(format!("{}행 · @start 지시문을 확인하세요.", i + 1));
        };
        if kind == "@startnwdiag" && s.starts_with("!include <office/") && s.ends_with('>') {
            // Built-in icon references in nwdiag are decorative. No includes are loaded.
            writeln!(body, "// office icon omitted").unwrap();
            continue;
        }
        if s == "!include <archimate/Archimate>" {
            writeln!(body, "{line}").unwrap();
            continue;
        }
        if s.starts_with("!include")
            || s.starts_with("!import")
            || s.starts_with("!pragma graphviz_dot")
            || s.contains("%load_json(")
            || s.contains("%load_yaml(")
            || s.contains("%getenv(")
        {
            return Err(format!(
                "{}행 · 외부 파일·환경 참조를 사용할 수 없습니다.",
                i + 1
            ));
        }
        let next = kind == "@startuml" && s.split_whitespace().next() == Some("newpage");
        if kind == "@startuml" && s.eq_ignore_ascii_case("ignore newpage") {
            ignore_pages = true;
            continue;
        }
        if next && ignore_pages {
            continue;
        }
        if s.starts_with("@end") || next {
            let close = format!("@end{}", &kind[6..]);
            if !next && s != close {
                return Err(format!("{}행 · {close} 지시문이 필요합니다.", i + 1));
            }
            let result = page("plantuml", &format!("{kind}\n{body}{close}"))?;
            total += result.svg.len();
            if total > 8 * 1024 * 1024 {
                return Err("SVG 결과가 8 MiB를 초과합니다.".into());
            }
            pages.push(result);
            body.clear();
            if !next {
                header = None;
            } else if !s[7..].trim().is_empty() {
                writeln!(body, "title {}", s[7..].trim()).unwrap();
            }
        } else {
            writeln!(body, "{line}").unwrap();
        }
    }
    if comment || header.is_some() || pages.is_empty() {
        return Err("PlantUML의 시작·종료 지시문과 주석을 확인하세요.".into());
    }
    if redundant {
        pages[0]
            .unsupported
            .push("중복된 시작 또는 종료 지시문을 건너뛰었습니다.".into());
    }
    if pages.len() == 1 {
        return Ok(pages.remove(0));
    }
    let (mut width, mut height) = (0.0_f64, 0.0_f64);
    let mut svg = String::new();
    let mut unsupported = vec![
        "여러 페이지는 별도로 배치합니다. 페이지 사이의 선언·스타일 상속을 확인하세요.".into(),
    ];
    for (i, mut p) in pages.into_iter().enumerate() {
        let b = p
            .svg
            .split_once("viewBox=\"")
            .and_then(|(_, t)| t.split_once('"'))
            .ok_or("페이지 크기를 확인하세요.")?
            .0;
        let values = b
            .split_whitespace()
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "페이지 좌표 오류")?;
        let [_, _, w, h] = values.as_slice() else {
            return Err("페이지 크기 오류".into());
        };
        if !w.is_finite() || !h.is_finite() || *w <= 0.0 || *h <= 0.0 {
            return Err("페이지 크기 오류".into());
        }
        width = width.max(*w);
        // Nested SVGs have distinct coordinate systems. The editor retains
        // its source list, and only offers click targets in the root frame.
        let pg = p
            .svg
            .replacen("<svg ", &format!("<svg y=\"{height}\" "), 1)
            .replace(" data-flow-box=", " data-page-box=")
            .replace(" id=\"flow-", &format!(" id=\"pg{i}-flow-"))
            .replace("url(#flow-", &format!("url(#pg{i}-flow-"));
        svg.push_str(&pg);
        height += h + 20.0;
        unsupported.append(&mut p.unsupported);
    }
    Ok(Output {
        svg: format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">{svg}</svg>"#
        ),
        unsupported,
    })
}

fn page(lang: &str, text: &str) -> Result<Output, String> {
    if lang == "plantuml"
        && let Some(result) = sprites::render(text)
    {
        return result;
    }
    if lang == "plantuml"
        && text
            .lines()
            .any(|l| l.trim() == "!include <archimate/Archimate>")
    {
        return dialect::archimate(text);
    }
    if let Some(body) = text
        .strip_prefix("@startuml\n")
        .and_then(|v| v.strip_suffix("@enduml"))
    {
        let body = body.trim();
        if body.starts_with("title\n") && body.ends_with("end title")
            || body.starts_with(":<code>")
            || body.starts_with(":* ") && body.ends_with(';')
        {
            return specialty::render("creole", text).unwrap();
        }
    }
    if let Some(request) = text
        .strip_prefix("@startjson\n")
        .and_then(|s| s.strip_suffix("@endjson"))
        && let Some((json, category)) = builtin_json(request)
    {
        let mut result =
            specialty::render("json", &format!("@startjson\n{json}\n@endjson")).unwrap()?;
        result.unsupported.push(format!(
            "현재 Rust 엔진이 제공하는 {category} 목록만 표시합니다."
        ));
        return Ok(result);
    }
    let (expanded, warnings) = if lang == "plantuml"
        && (text.lines().any(|l| l.trim_start().starts_with('!'))
            || text.contains("%get_all_stdlib("))
    {
        let (expanded, warnings) = preprocessing::expand(text)?;
        (Some(expanded), warnings)
    } else {
        (None, vec![])
    };
    let text = expanded.as_deref().unwrap_or(text);
    if let Some(result) = preprocessing::salt_activity(text) {
        let mut out = result?;
        out.unsupported.extend(warnings);
        return Ok(out);
    }
    if let Some(result) = specialty::compartments(text) {
        let mut out = result?;
        out.unsupported.extend(warnings);
        return Ok(out);
    }
    let mut result = draw_page(lang, text)?;
    result.unsupported.extend(warnings);
    Ok(result)
}
fn draw_page(lang: &str, text: &str) -> Result<Output, String> {
    let plant = if lang == "plantuml" {
        dialect::plant(text)
    } else {
        None
    };
    let text = plant.as_ref().map_or(text, |p| p.source.as_str());
    let mut result = draw_normalized(lang, text, plant.as_ref())?;
    if let Some(plant) = plant {
        if plant.has_links() {
            result
                .unsupported
                .push("링크 문구 표시 · 외부 이동 비활성".into());
        }
        if plant.partial {
            result
                .unsupported
                .push("UML 중첩 네임스페이스 일부 평면 표시".into());
        }
    }
    Ok(result)
}
fn draw_normalized(
    lang: &str,
    text: &str,
    plant: Option<&dialect::Plant>,
) -> Result<Output, String> {
    let data = foreign::inspect(lang, text)?;
    let family = data["diagramType"]
        .as_str()
        .ok_or("다이어그램 종류를 확인하세요.")?;
    if lang == "plantuml"
        && let Some(result) = specialty::directives(text)
    {
        return result;
    }
    if matches!(family, "block" | "block-beta") {
        return blocks::render(text);
    }
    if family == "nwdiag" {
        return network::draw(text);
    }
    if family == "timing" {
        return timing::render(text);
    }
    if let Some(result) = charts::render(lang, family, text) {
        return result;
    }
    if let Some(result) = specialty::render(family, text) {
        return result;
    }
    if matches!(family, "sequenceDiagram" | "sequence" | "zenuml") {
        if lang == "plantuml"
            && let Some(relations) = dialect::relations(text)
        {
            return relations;
        }
        return sequence::render(lang, text);
    }
    if matches!(
        family,
        "flowchart" | "graph" | "agentflow" | "agentflow-beta" | "swimlane-beta" | "usecase-beta"
    ) {
        check_flow(text)?;
    }
    let mut options = graph_options::Options::default();
    let normalized = if lang == "plantuml"
        && (text.contains("skinparam ")
            || text.contains("<style>")
            || text.contains("!theme ")
            || text.contains("!option handwritten "))
    {
        Some(options.plant(text))
    } else if lang == "mermaid" && text.trim_start().starts_with("---") && text.contains("config:")
    {
        Some(options.mermaid(text))
    } else {
        None
    };
    let text = normalized.as_deref().unwrap_or(text);
    let prepared;
    let data = if normalized.is_some() {
        prepared = foreign::inspect(lang, text)?;
        &prepared
    } else {
        &data
    };
    let mut d = foreign::model(lang, text)?
        .ok_or_else(|| format!("{family}의 구조를 해석할 수 없습니다. 원문을 확인하세요."))?;
    let mut unsupported = vec![];
    if data["partial"] == true
        || !matches!(
            family,
            "flowchart"
                | "graph"
                | "agentflow"
                | "agentflow-beta"
                | "swimlane-beta"
                | "activity"
                | "mindmap"
                | "wbs"
                | "classDiagram"
                | "classDiagram-v2"
                | "state"
                | "stateDiagram"
                | "stateDiagram-v2"
                | "object"
                | "component"
                | "deployment"
                | "usecase"
                | "usecase-beta"
                | "class"
                | "erDiagram"
        )
    {
        unsupported.push(format!(
            "{family}의 지원되는 노드와 연결만 표시합니다. 세부 표기와 원문을 대조하세요."
        ));
    }
    if let Some(plant) = plant {
        plant.apply(&mut d);
    }
    options.apply(&mut d, text);
    if options.partial
        || text.contains("%%{")
        || text.contains("skinparam ")
        || text.contains("config:")
        || text.contains("<style>")
        || text.contains("!theme")
    {
        unsupported.push("원본 엔진의 테마·레이아웃 설정은 일부만 적용됩니다.".into());
    }

    if lang == "plantuml" && text.contains("left to right direction") {
        d.direction = "right".into();
    }
    if d.nodes.iter().any(|n| n.label.len() > 8192) {
        return Err("노드 문구가 너무 깁니다.".into());
    }
    let captions = data["edits"].as_array().ok_or("원문 표시 항목 오류")?;
    let anchored: std::collections::HashSet<u64> = d
        .nodes
        .iter()
        .filter_map(|n| n.properties.get("uml.note.lines"))
        .flat_map(|v| v.split(','))
        .filter_map(|v| v.parse().ok())
        .collect();
    let mut notes = Vec::new();
    let mut title = None;
    for slot in captions {
        if let (Some(kind), Some(label)) = (slot["kind"].as_str(), slot["label"].as_str()) {
            match kind {
                "title" => title = Some(label),
                "note" if !slot["line"].as_u64().is_some_and(|n| anchored.contains(&n)) => {
                    notes.push(label)
                }
                _ => {}
            }
        }
    }
    if !notes.is_empty() {
        unsupported.push("주석과 도움말을 본문 아래에 원문 순서로 모아 표시합니다. 링크와 콜백은 실행하지 않습니다.".into());
    }
    Ok(Output {
        svg: options.finish(crate::render::annotated(&d, title, &notes)),
        unsupported,
    })
}

// Reject unfinished graph edits before replacing the last valid preview.
fn check_flow(text: &str) -> Result<(), String> {
    let mut groups = 0;
    for (line, row) in text.lines().enumerate() {
        let s = row.trim();
        if s.starts_with("%%") || s.is_empty() {
            continue;
        }
        let mut words = s.split_whitespace();
        if matches!(words.next(), Some("flowchart" | "graph" | "direction"))
            && let Some(dir) = words.next()
            && !matches!(
                dir.split(';').next(),
                Some("LR" | "RL" | "TD" | "TB" | "BT")
            )
        {
            return Err(format!("{}행 · 배치 방향을 확인하세요.", line + 1));
        }
        let mut mismatch = false;
        let mut quote = false;
        let mut brackets = Vec::new();
        let mut escape = false;
        for c in s.chars() {
            if escape {
                escape = false;
                continue;
            }
            if c == '\\' && quote {
                escape = true;
                continue;
            }
            if c == '"' {
                quote = !quote;
            }
            if quote {
                continue;
            }
            match c {
                '[' | '{' | '(' => brackets.push(c),
                ']' | '}' | ')' => {
                    if let Some(open) = brackets.pop() {
                        mismatch |= !matches!((open, c), ('[', ']') | ('{', '}') | ('(', ')'));
                    } else if c == ')' || (c == ']' && !s.contains('>')) {
                        mismatch = true;
                    }
                }
                _ => {}
            }
        }
        if quote
            || mismatch
            || (!brackets.is_empty() && !s.ends_with('{') && !s.contains("@{"))
            || ["-->", "-.->", "==>", "---"].contains(&s.split_whitespace().last().unwrap_or(""))
                && s != "---"
            || s.ends_with("-->")
        {
            return Err(format!(
                "{}행 · 노드 또는 연결이 완성되지 않았습니다.",
                line + 1
            ));
        }
        if s.starts_with("subgraph ") || s.starts_with("systemBoundary ") {
            groups += 1;
        }
        if s == "end" && groups > 0 {
            groups -= 1;
        }
    }
    if groups > 0 {
        return Err("그룹을 닫는 end가 필요합니다.".into());
    }
    Ok(())
}
