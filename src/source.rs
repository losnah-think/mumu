//! Lossless source is the authority. Diagram is a projection for review, never
//! a substitute for the text when saving a Mermaid or PlantUML document.
mod panel;
use crate::{check, compare, foreign, parse};
pub(crate) use panel::rename_reference;
pub use panel::{edit, revision};
use serde_json::{Value, json};

pub fn format(text: &str) -> &'static str {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let first = text
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty() && !s.starts_with('#') && !s.starts_with("//"))
        .unwrap_or_default();
    if first.starts_with("@start")
        || ((first.starts_with('\'') || first.starts_with("/'"))
            && text.lines().any(|s| s.trim_start().starts_with("@start")))
    {
        return "plantuml";
    }
    let word = first
        .split(|c: char| c.is_whitespace() || c == '"')
        .next()
        .unwrap_or("");
    if matches!(
        word,
        "flow"
            | "view"
            | "workflow"
            | "lifecycle"
            | "tree"
            | "waterfall"
            | "dataflow"
            | "sequence"
            | "erd"
            | "class"
            | "c4"
            | "ml"
            | "sysml"
            | "bpmn"
            | "network"
            | "swimlane"
    ) || (matches!(word, "mindmap" | "architecture" | "timeline")
        && (first[word.len()..].trim_start().starts_with('"') || crate::parser::indented(first)))
        || word.is_empty()
    {
        return "flow";
    }
    "mermaid"
}

pub fn validate_size(text: &str) -> Result<(), String> {
    if text.len() > 256 * 1024 || text.contains('\0') {
        return Err("문법 원본은 NUL 문자 없이 256 KiB 이하로 작성하세요.".into());
    }
    Ok(())
}

pub fn inspect(text: &str) -> Result<Value, String> {
    validate_size(text)?;
    let lang = format(text);
    if lang == "flow" {
        let (d, bindings) = crate::parser::with_bindings(text).map_err(|e| e.to_string())?;
        let family = d
            .view
            .as_ref()
            .map(|v| json!(v.family))
            .unwrap_or_else(|| json!(d.kind));
        let partial = d
            .view
            .as_ref()
            .is_some_and(|v| v.partial || v.recovery.is_some() || !v.unsupported.is_empty());
        return Ok(json!({"format":lang,"title":d.title,"diagramType":family,
            "bindings":bindings,"diagram":d,"warnings":check(&d),"partial":partial}));
    }
    let mut data = foreign::inspect(lang, text)?;
    data["fields"] = json!(panel::fields(text, &data));
    data["revision"] = json!(revision(text));
    let title = data["edits"]
        .as_array()
        .and_then(|items| items.iter().find(|x| x["kind"] == "title"))
        .and_then(|t| t["label"].as_str())
        .map(|t| t.chars().take(200).collect::<String>())
        .unwrap_or_else(|| {
            let name = if lang == "mermaid" {
                "Mermaid"
            } else {
                "PlantUML"
            };
            let hint = data["edits"][0]["label"]
                .as_str()
                .or_else(|| data["diagram"]["nodes"][0]["label"].as_str())
                .or_else(|| data["diagramType"].as_str())
                .unwrap_or("");
            format!("{name} · {}", hint.chars().take(80).collect::<String>())
        });
    data["format"] = json!(lang);
    data["title"] = json!(title);
    let mut warnings = vec![];
    if let Some(d) = foreign::model(lang, text)? {
        // External flowcharts may intentionally have no named start/end.
        warnings = check(&d)
            .into_iter()
            .filter(|w| {
                !matches!(
                    w.code,
                    "missing_start"
                        | "missing_end"
                        | "dead_end"
                        | "no_exit"
                        | "branch"
                        | "unreachable"
                        | "after_end"
                )
            })
            .collect();
    }
    data["warnings"] = json!(warnings);
    Ok(data)
}

pub fn changes(before: &str, after: &str) -> Result<Vec<String>, String> {
    validate_size(before)?;
    validate_size(after)?;
    let lang = format(after);
    if lang != format(before) {
        return Err("같은 문법의 버전을 비교하세요.".into());
    }
    if lang == "flow" {
        return Ok(compare(
            &parse(before).map_err(|e| e.to_string())?,
            &parse(after).map_err(|e| e.to_string())?,
        ));
    }
    if before == after {
        return Ok(vec![]);
    }
    let mut changes = vec![];
    if let (Some(old), Some(new)) = (foreign::model(lang, before)?, foreign::model(lang, after)?) {
        changes = compare(&old, &new);
    }
    // A changed style, comment or interaction may have no graph equivalent.
    // Always include the exact edited region, even for partial projections.
    append_source_diff(&mut changes, before, after);
    Ok(changes)
}

pub(crate) fn append_source_diff(changes: &mut Vec<String>, before: &str, after: &str) {
    let (a, b) = (
        before.split_inclusive('\n').collect::<Vec<_>>(),
        after.split_inclusive('\n').collect::<Vec<_>>(),
    );
    let prefix = a.iter().zip(&b).take_while(|(l, r)| l == r).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(l, r)| l == r)
        .count();
    for (kind, lines) in [("이전", &a), ("현재", &b)] {
        let part = &lines[prefix..lines.len() - suffix];
        if !part.is_empty() {
            let excerpt = part.concat();
            changes.push(format!(
                "원문 {kind} {}~{}행 · {}",
                prefix + 1,
                lines.len() - suffix,
                excerpt.trim_end_matches('\n')
            ));
        }
    }
}

pub fn original_preview(text: &str, previous: &str) -> Result<Value, String> {
    let output = crate::standalone::preview(format(text), text)?;
    let mut result = inspect(text)?;
    result["changes"] = if previous.trim().is_empty() {
        json!([])
    } else {
        json!(changes(previous, text)?)
    };
    result["svg"] = Value::String(output.svg);
    result["engine"] = json!("rust");
    if !output.unsupported.is_empty() {
        result["partial"] = Value::Bool(true);
        if let Some(warnings) = result["warnings"].as_array_mut() {
            for message in &output.unsupported {
                warnings.push(json!({"code":"partial_render","line":1,"message":message}));
            }
        }
    }
    result["unsupported"] = json!(output.unsupported);
    Ok(result)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn render_source(text: &str, previous: &str) -> String {
    original_preview(text, previous)
        .unwrap_or_else(|message| {
            let line = message
                .split_once("행")
                .and_then(|(n, _)| n.parse::<usize>().ok());
            json!({"error":message,"line":line,"revision":revision(text)})
        })
        .to_string()
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn inspect_source(text: &str) -> String {
    inspect(text)
        .unwrap_or_else(|e| json!({"error":e}))
        .to_string()
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn edit_source(text: &str, id: &str, label: &str) -> String {
    let result = edit(text, id, label);
    match result {
        Ok(flow) => json!({"flow":flow}),
        Err(e) => json!({"error":e}),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn detect_shared_prefixes_and_comments() {
        for (s, want) in [
            ("\u{feff}\n// test\nmindmap \"구매\" {", "flow"),
            ("mindmap\n root", "mermaid"),
            (r#"flow"이름" {"#, "flow"),
            ("%%{init: {}}%%\nsequenceDiagram", "mermaid"),
            ("' 주석\r\n@startuml", "plantuml"),
            ("@startgantt", "plantuml"),
            ("architecture-beta", "mermaid"),
            ("architecture \"구성\" {", "flow"),
        ] {
            assert_eq!(format(s), want);
        }
        assert!(changes("@startuml", "flowchart TD").is_err());
        assert!(inspect(&"x".repeat(262145)).is_err());
    }
}
