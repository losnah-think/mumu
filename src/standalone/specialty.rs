//! Small, independent layouts with shared escaped SVG primitives.
use super::{Output, escape};
use std::collections::HashMap;
use std::fmt::Write;
mod architecture;
mod c4;
mod chen;
mod git;
pub(super) mod icons;
mod maps;
mod markup;
pub(crate) mod notation;
pub(super) use notation::ebnf_preview;
mod requirement;
pub(crate) mod trees;

type ResultSvg = Result<Output, String>;
const PALETTE: [&str; 6] = [
    "#0b8579", "#3a6cbc", "#b27025", "#9657ad", "#bc475d", "#346778",
];

#[derive(Default)]
struct Page {
    body: String,
    width: i32,
    height: i32,
    labels: usize,
    has_icons: bool,
    missing_icon: bool,
}
fn measure(s: &str) -> i32 {
    let mut width = 0;
    icons::inline(s, |part, path| {
        width += if path.is_some() {
            20
        } else {
            part.chars()
                .map(|c| if c.is_ascii() { 9 } else { 16 })
                .sum::<i32>()
        };
    });
    width
}
impl Page {
    fn bound(&mut self, x: i32, y: i32) {
        self.width = self.width.max(x);
        self.height = self.height.max(y);
    }
    fn label(&mut self, x: i32, y: i32, name: &str, color: &str) {
        let name = name.trim().trim_matches('"');
        if name.is_empty() {
            return;
        }
        let mut pos = x;
        icons::inline(name, |part, path| {
            if let Some(path) = path {
                self.icon(pos + 2, y - 13, part, path, color);
                pos += 20;
            } else {
                self.missing_icon |= part.starts_with("<&");
                self.plain_label(pos, y, part, color);
                pos += measure(part);
            }
        });
    }
    fn plain_label(&mut self, x: i32, y: i32, name: &str, color: &str) {
        let w = measure(name);
        self.bound(x + w, y + 8);
        self.labels += 1;
        write!(
            self.body,
            r#"<text x="{x}" y="{y}" data-flow-box="{x} {} {w} 21" fill="{color}">{}</text>"#,
            y - 16,
            escape(name)
        )
        .unwrap();
    }
    fn line(&mut self, x: i32, y: i32, u: i32, v: i32, color: &str) {
        self.bound(x.max(u), y.max(v));
        write!(
            self.body,
            r#"<path d="M{x} {y} L{u} {v}" stroke="{color}" stroke-width="2" fill="none"/>"#
        )
        .unwrap();
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: &str, border: &str) {
        self.bound(x + w, y + h);
        write!(self.body,r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{color}" stroke="{border}" rx="7"/>"#).unwrap();
    }
    fn circle(&mut self, x: i32, y: i32, r: i32, color: &str) {
        self.bound(x + r, y + r);
        write!(self.body,r#"<circle cx="{x}" cy="{y}" r="{r}" fill="{color}" fill-opacity="0.16" stroke="{color}" stroke-width="2"/>"#).unwrap();
    }
    fn finish(self, why: &str) -> ResultSvg {
        if self.labels == 0
            || self.width > 100_000
            || self.height > 120_000
            || self.body.len() > 8 * 1024 * 1024
        {
            return Err("표시할 데이터가 없거나 그림 범위를 초과했습니다.".into());
        }
        let (w, h) = (self.width + 22, self.height + 22);
        let license = if self.has_icons { icons::LICENSE } else { "" };
        let mut unsupported = Vec::new();
        if !why.is_empty() {
            unsupported.push(why.to_owned())
        }
        if self.missing_icon {
            unsupported.push("등록되지 않은 Open Iconic 이름은 원문을 유지합니다.".into())
        }
        Ok(Output {
            svg: format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-family="system-ui,sans-serif" font-size="14" font-weight="500">{license}{}</svg>"#,
                self.body
            ),
            unsupported,
        })
    }
}
pub(super) fn render(family: &str, text: &str) -> Option<ResultSvg> {
    let kind = family.trim_end_matches(':').trim_end_matches("-beta");
    let render: fn(&str, &[&str]) -> ResultSvg = match kind {
        "creole" | "math" | "latex" => markup::draw,
        "files" | "yaml" | "json" | "treeView" | "ishikawa" => {
            let start = text.lines().position(|l| {
                l.trim_start().starts_with("@start") || l.trim_start().starts_with(family)
            })?;
            let header = text.lines().take(start).collect::<Vec<_>>().join("\n");
            let lines = text
                .lines()
                .skip(start + 1)
                .filter(|l| {
                    !l.trim().is_empty()
                        && !l.trim_start().starts_with("@end")
                        && !l.trim_start().starts_with("%%")
                })
                .collect::<Vec<_>>();
            return Some(trees::draw(kind, &lines, &header));
        }
        "gitGraph" => return Some(git::draw(text)),
        "salt" => salt::draw,
        "chen" => chen::draw,
        "C4Context" | "C4Container" | "C4Component" | "C4Dynamic" | "C4Deployment" => c4::draw,
        "requirementDiagram" => requirement::draw,
        "architecture" => architecture::draw,
        "kanban" | "eventmodeling" | "cynefin" => board::draw,
        "regex" | "ebnf" | "railroad" | "railroad-ebnf" | "railroad-abnf" | "railroad-peg" => {
            notation::draw
        }
        "wardley" | "venn" => maps::draw,
        _ => return None,
    };
    let rows: Vec<_> = text
        .lines()
        .skip_while(|l| {
            let line = l.trim_start();
            !line.starts_with("@start") && !line.starts_with(family)
        })
        .skip(1)
        .filter(|l| {
            !l.trim().is_empty()
                && !l.trim_start().starts_with("@end")
                && !l.trim_start().starts_with("%%")
        })
        .collect();
    if rows.len() > 3000 {
        return Some(Err("한 그림의 행이 너무 많습니다.".into()));
    }
    let unsupported_header = text
        .lines()
        .map(str::trim)
        .take_while(|line| !line.starts_with("@start") && !line.starts_with(family))
        .any(|line| {
            !matches!(
                line,
                "" | "---" | "config:" | "theme: default" | "look: classic"
            ) && !line.starts_with("%%")
        })
        || text
            .lines()
            .any(|line| line.trim_start().starts_with("%%{"));
    Some(render(kind, &rows).map(|mut output| {
        if unsupported_header {
            output
                .unsupported
                .push("일부 머리말 설정 또는 초기화 지시문은 적용되지 않았습니다.".into());
        }
        output
    }))
}

fn paint(color: &str) -> Option<&str> {
    if color
        .strip_prefix('#')
        .is_some_and(|v| matches!(v.len(), 3 | 6) && v.bytes().all(|c| c.is_ascii_hexdigit()))
        || matches!(
            color.to_ascii_lowercase().as_str(),
            "black"
                | "white"
                | "gray"
                | "grey"
                | "red"
                | "green"
                | "blue"
                | "lightblue"
                | "palegreen"
                | "orange"
                | "yellow"
                | "khaki"
                | "purple"
                | "brown"
                | "pink"
                | "navy"
                | "teal"
                | "indigo"
                | "gold"
                | "silver"
                | "lightgreen"
                | "gainsboro"
                | "orangered"
                | "cadetblue"
                | "cyan"
                | "magenta"
        )
    {
        Some(color)
    } else {
        None
    }
}
mod board;
mod salt;

pub(super) fn directives(text: &str) -> Option<ResultSvg> {
    let body = text
        .strip_prefix("@startuml\n")?
        .strip_suffix("@enduml")?
        .trim();
    if body == "listopeniconic" {
        return Some(icons::gallery());
    }
    let mut page = Page::default();
    let palette = [
        ("black", "#000000"),
        ("white", "#ffffff"),
        ("gray", "#808080"),
        ("silver", "#c0c0c0"),
        ("red", "#ff0000"),
        ("crimson", "#dc143c"),
        ("brown", "#a52a2a"),
        ("chocolate", "#d2691e"),
        ("orange", "#ffa500"),
        ("gold", "#ffd700"),
        ("yellow", "#ffff00"),
        ("olive", "#808000"),
        ("lime", "#00ff00"),
        ("green", "#008000"),
        ("teal", "#008080"),
        ("cyan", "#00ffff"),
        ("skyblue", "#87ceeb"),
        ("blue", "#0000ff"),
        ("navy", "#000080"),
        ("purple", "#800080"),
        ("magenta", "#ff00ff"),
        ("pink", "#ffc0cb"),
        ("violet", "#ee82ee"),
        ("indigo", "#4b0082"),
    ];
    if body == "colors" || body.starts_with("colors ") {
        let name = body.strip_prefix("colors").unwrap().trim();
        let mut colors = palette.to_vec();
        if !name.is_empty() {
            let Some((_, rgb)) = palette.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) else {
                return Some(Err("등록되지 않은 색상 이름입니다.".into()));
            };
            let value = |color: &str, k: usize| i32::from_str_radix(&color[k..k + 2], 16).unwrap();
            colors.sort_by_key(|(_, c)| {
                [1, 3, 5]
                    .into_iter()
                    .map(|k| (value(c, k) - value(rgb, k)).pow(2))
                    .sum::<i32>()
            });
        }
        for (i, (label, color)) in colors.iter().enumerate() {
            let (x, y) = (18 + 144 * (i as i32 % 4), 18 + 86 * (i as i32 / 4));
            page.rect(x, y, 130, 34, color, "#bfccd7");
            page.label(x + 4, y + 52, label, "#223b4d");
            page.label(x + 4, y + 70, color, "#607c91");
        }
        return Some(page.finish("Rust 기본 팔레트의 색상만 표시합니다."));
    }
    if body == "help themes" {
        for (i, (name, fill, stroke)) in [
            ("default", "#ddf6f0", "#159581"),
            ("corporate", "#e8eef8", "#486791"),
            ("handdrawn", "#fffdf4", "#475569"),
            ("colorblind-safe", "#deeff9", "#0072b2"),
            ("dark", "#15413f", "#60b9be"),
        ]
        .iter()
        .enumerate()
        {
            let y = 18 + 54 * i as i32;
            page.rect(18, y, 220, 42, fill, stroke);
            page.label(
                35,
                y + 27,
                name,
                if *name == "dark" {
                    "#ffffff"
                } else {
                    "#20364e"
                },
            );
        }
        return Some(
            page.finish("Rust 엔진의 테마 미리보기입니다. PlantUML 테마 목록과 다릅니다."),
        );
    }
    if let Some(prefix) = body.strip_prefix("emoji ")
        && prefix.len() <= 3
        && let Ok(byte) = u32::from_str_radix(prefix, 16)
    {
        for i in 0..256 {
            if let Some(ch) = char::from_u32(byte * 256 + i)
                && !ch.is_control()
            {
                let (x, y) = (18 + 76 * (i as i32 % 16), 18 + 59 * (i as i32 / 16));
                page.rect(x, y, 68, 54, "#f6fbfa", "#cedfdc");
                page.label(x + 23, y + 22, &ch.to_string(), "#183447");
                page.label(x + 9, y + 43, &format!("{:04X}", ch as u32), "#546b82");
            }
        }
        return Some(
            page.finish("유니코드 범위를 표시합니다. 글꼴별 이모지 표시는 달라질 수 있습니다."),
        );
    }
    None
}

// Multiline component descriptions, standalone notes and Creole compartments.
// Only accept complete blocks; ordinary object relations stay in the graph parser.
pub(super) fn compartments(text: &str) -> Option<ResultSvg> {
    let body = text
        .strip_prefix("@startuml\n")?
        .strip_suffix("@enduml")?
        .trim();
    let mut iter = body.lines().map(str::trim).filter(|s| !s.is_empty());
    let mut panels = Vec::new();
    while let Some(row) = iter.next() {
        let (kind, rest) = row.split_once(' ')?;
        let (name, initial, close) = match kind {
            "note" if !row.contains(':') => ("note", "", "end note"),
            "rectangle" | "component" | "usecase" | "database" | "class" | "actor" | "artifact"
            | "node" => {
                if let Some(id) = rest.strip_suffix(" [") {
                    (id, "", "]")
                } else {
                    let (id, start) = rest.split_once(" as \"")?;
                    if start.ends_with('"') {
                        return None;
                    }
                    (id, start, "\"")
                }
            }
            _ => return None,
        };
        let mut details = Vec::new();
        if !initial.is_empty() {
            details.push(initial);
        }
        loop {
            let line = iter.next()?;
            if line == close {
                break;
            }
            if close == "\""
                && let Some(v) = line.strip_suffix('"')
            {
                details.push(v);
                break;
            }
            details.push(line);
        }
        panels.push((kind, name, details));
    }
    if panels.is_empty() {
        return None;
    }
    let mut p = Page::default();
    let mut x = 20;
    for (kind, id, details) in panels {
        let label = format!("{kind} · {id}");
        let w = details
            .iter()
            .map(|t| measure(t))
            .max()
            .unwrap_or_default()
            .max(measure(&label))
            .max(152)
            + 48;
        p.rect(
            x,
            20,
            w,
            details.len() as i32 * 29 + 64,
            "#ffffff",
            "#9ab5c4",
        );
        p.rect(x, 20, w, 38, "#dff6f1", "#9ab5c4");
        p.label(x + 14, 45, &label, "#136859");
        let mut y = 80;
        let mut nested = false;
        for item in details {
            if item == "{{" {
                nested = true;
                continue;
            }
            if item == "}}" {
                nested = false;
                continue;
            }
            if nested {
                if let Some(name) = item.strip_prefix("rectangle ") {
                    p.rect(x + 20, y - 18, w - 40, 26, "#f0f7fe", "#6887a6");
                    p.label(x + 28, y, name, "#193b5d");
                    y += 29;
                }
                continue;
            }
            let part = item.trim_matches(['-', '=', '_', '.', '*', '#', '/', ' ']);
            if ["--", "==", "..", "__"].iter().any(|v| item.starts_with(v)) {
                p.line(x, y - 6, x + w, y - 6, "#acc2cd");
                if !part.is_empty() {
                    p.rect(x + 10, y - 18, measure(part) + 16, 22, "#ffffff", "none");
                }
            }
            if !part.is_empty() {
                p.label(x + 16, y, part, "#1c3651");
            }
            y += 29;
        }
        x += w + 24;
    }
    Some(
        p.finish(
            "여러 줄 설명과 구분선을 표시합니다. 도형 장식과 중첩 스타일은 일부만 지원합니다.",
        ),
    )
}
