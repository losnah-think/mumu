use serde::Serialize;

pub mod archify;
pub mod archify_export;
pub mod drawio_import;
mod export;
pub mod foreign;
pub use export::{drawio, ir};
pub mod formula;
pub mod icons;
pub mod n8n;
mod parser;
pub mod quality;
mod render;
mod review;
pub mod source;
pub mod standalone;
pub mod viewer;

pub use parser::{Binding, parse};
pub use render::render;
pub use review::{Warning, check, compare};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Flow,
    Mindmap,
    Sequence,
    Erd,
    Class,
    C4,
    Architecture,
    Ml,
    Sysml,
    Bpmn,
    Network,
    Swimlane,
    Dataflow,
    Lifecycle,
    Tree,
    Timeline,
    Waterfall,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Group {
    pub id: String,
    pub label: String,
    pub kind: String,
}

#[derive(Debug, Serialize)]
pub struct Diagram {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<foreign::View>,
    pub kind: Kind,
    pub title: String,
    pub direction: String,
    pub theme: String,
    /// 2.5D view. Positions and routes are the same as in the flat view.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub isometric: bool,
    pub groups: Vec<Group>,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

#[derive(Debug, Serialize)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub line: usize,
    pub pos: Option<(i32, i32)>,
    pub source: Option<usize>,
    pub group: Option<String>,
    pub details: Vec<String>,
    pub shape: Option<String>,
    pub owner: Option<String>,
    pub properties: std::collections::BTreeMap<String, String>,
}

impl Node {
    // Dotted keys cannot collide with identifiers accepted by "property".
    pub(crate) fn palette(&self) -> Option<(&str, &str, &str)> {
        let mut colors = self.properties.get("flow.style")?.split_whitespace();
        let result = (colors.next()?, colors.next()?, colors.next()?);
        [result.0, result.1, result.2]
            .iter()
            .all(|color| is_color(color))
            .then_some(result)
    }

    pub(crate) fn icon(&self) -> Option<&str> {
        self.properties.get("flow.icon").map(String::as_str)
    }
}

fn is_color(color: &str) -> bool {
    color.len() == 7
        && color.starts_with('#')
        && color.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

#[derive(Debug, Serialize)]
pub struct Edge {
    pub kind: String,
    pub from: String,
    pub to: String,
    pub label: String,
    pub line: usize,
}

#[derive(Debug, Serialize)]
pub struct Error {
    pub line: usize,
    pub error: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}행 · {}", self.line, self.error)
    }
}

impl std::error::Error for Error {}

#[derive(Serialize)]
pub struct Preview {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bindings: Option<Vec<Binding>>,
    pub svg: String,
    pub diagram: Diagram,
    pub warnings: Vec<Warning>,
    pub changes: Vec<String>,
}

pub fn analyze_flow(flow: &str, previous: &str) -> Result<Preview, Error> {
    analyze(flow, previous, true)
}

fn analyze(flow: &str, previous: &str, refine: bool) -> Result<Preview, Error> {
    let (diagram, bindings) = parser::with_bindings(flow)?;
    let changes = if previous.trim().is_empty() {
        Vec::new()
    } else {
        let old = parse(previous).map_err(|e| Error {
            line: e.line,
            error: format!("이전 버전 · {}", e.error),
        })?;
        compare(&old, &diagram)
    };
    Ok(Preview {
        bindings,
        svg: render::render_preview(&diagram, refine),
        warnings: check(&diagram),
        diagram,
        changes,
    })
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn preview(flow: &str, previous: &str) -> String {
    preview_json(flow, previous, true)
}

/// Initial worker frame. Exports and the final frame use the full routing pass.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn preview_fast(flow: &str, previous: &str) -> String {
    preview_json(flow, previous, false)
}

#[cfg(target_arch = "wasm32")]
fn preview_json(flow: &str, previous: &str, refine: bool) -> String {
    match analyze(flow, previous, refine) {
        Ok(p) => serde_json::to_string(&p),
        Err(e) => serde_json::to_string(&e),
    }
    .expect("serializable preview")
}

/// Browser file exchange uses bounded commands in WASM.
/// No file names from the client reach filesystem operations.
pub fn exchange(format: &str, input: &str) -> Result<serde_json::Value, String> {
    use serde_json::json;
    // In the update request the original JSON is itself a string. Check the
    // decoded document and Flow separately after allowing for escaped bytes.
    let limit = if matches!(format, "archify-update" | "drawio-update") {
        2 * drawio_import::MAX_BYTES + 2 * 1024 * 1024
    } else {
        drawio_import::MAX_BYTES
    };
    if input.len() > limit {
        return Err("교환 파일은 8 MiB 이하여야 합니다.".into());
    }
    let content = match format {
        "icons" => {
            let list = |icons: &[icons::Icon]| -> Vec<_> {
                icons
                    .iter()
                    .map(|i| json!({"name":i.name, "label":i.label, "svg":i.svg()}))
                    .collect()
            };
            let icons = json!([
                {"label":"일러스트", "icons":list(icons::ICONS)},
                {"label":"로고", "icons":list(icons::LOGOS)},
            ]);
            return Ok(icons);
        }
        "n8n" => n8n::import(input)?,
        "formula" => {
            let (text, variables): (String, String) =
                serde_json::from_str(input).map_err(|_| "수식과 외부 값을 확인하세요.")?;
            let (flow, defaults) = formula::compile_with_inputs(&text, &variables)?;
            return Ok(json!({"content":flow, "inputs":defaults}));
        }
        profile @ ("standard" | "showcase") => {
            let (flow, lines): (String, Vec<String>) =
                serde_json::from_str(input).map_err(|_| "문법과 근거 행을 확인하세요.")?;
            let d = parse(&flow).map_err(|e| e.to_string())?;
            return if lines.is_empty() {
                quality::audit(&d, profile)
            } else {
                quality::audit_with_lines(&d, profile, &lines)
            };
        }
        "view-source" => {
            let d = parse(input).map_err(|e| e.to_string())?;
            return Ok(json!({"content":d.view.ok_or("구조화된 Flow 문법 필요")?.source()}));
        }
        "foreign-flow" => return Ok(json!(foreign::to_flow(input)?)),
        "drawio-recover" => return Ok(json!(drawio_import::recover(input)?)),
        "archify-recover" => return Ok(json!([archify::recover(input)?])),
        "archify-audit" => return archify::audit(input),
        "drawio-update" => {
            let (original, pages): (String, Vec<drawio_import::Page>) = serde_json::from_str(input)
                .map_err(|_| "draw.io 원본과 편집한 페이지를 확인하세요.")?;
            drawio_import::update(&original, &pages)?
        }
        "archify-new" => archify_export::export(&parse(input).map_err(|e| e.to_string())?)?,
        "archify-update" => {
            let (original, flow): (String, String) = serde_json::from_str(input)
                .map_err(|_| "Archify 원본과 Flow 수정본을 확인하세요.")?;
            archify::update(&original, &flow)?
        }
        "archify" => return Ok(json!([archify::import(input)?])),
        "pages" => return Ok(json!(drawio_import::import(input)?)),
        "book" => {
            let pages: Vec<drawio_import::Page> =
                serde_json::from_str(input).map_err(|_| "페이지 목록을 확인하세요.")?;
            drawio_import::book(&pages)?
        }
        "drawio" => drawio_import::export(input)?,
        "drawio.svg" => drawio_import::svg(input)?,
        "ir" | "html" => {
            let d = parse(input).map_err(|e| e.to_string())?;
            if format == "ir" {
                ir(&d)
            } else {
                viewer::html(&d)
            }
        }
        _ => return Err("지원하지 않는 교환 형식입니다.".into()),
    };
    Ok(json!({"content":content}))
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn exchange_source(format: &str, input: &str) -> String {
    exchange(format, input)
        .unwrap_or_else(|error| serde_json::json!({"error":error}))
        .to_string()
}
