//! Optional endpoint marks retain the source notation while Edge.kind keeps
//! the semantic direction used by graph analysis and draw.io export.
use super::*;
#[derive(Default)]
pub(super) struct Ink {
    pub attrs: String,
    pub id: String,
    pub step: Option<u32>,
    pub animation: Option<&'static str>,
    pub linear: bool,
    pub corner: Option<i32>,
    pub bold: bool,
    pub stroke: Option<String>,
    pub width: Option<String>,
    pub hidden: bool,
    pub roles: [String; 2],
    pub qualifier: String,
}

fn weight(node: &Node) -> Option<f32> {
    node.properties
        .get("ink.arrow.weight")?
        .parse()
        .ok()
        .filter(|w| (0.25..=20.).contains(w))
}
fn dash(node: &Node) -> Option<String> {
    let raw = node.properties.get("ink.arrow.dash")?;
    (raw.len() <= 7 && raw.split(',').all(|s| s.parse::<u8>().is_ok()))
        .then(|| raw.replace(',', " "))
}

pub(super) fn tree_style(node: &Node) -> String {
    let color = node
        .properties
        .get("ink.arrow.stroke")
        .map(String::as_str)
        .filter(|s| crate::is_color(s))
        .unwrap_or("#65aea6");
    let width = weight(node).unwrap_or(2.);
    let mut attrs = format!(r#"stroke="{color}" stroke-width="{width}""#);
    if let Some(dash) = dash(node) {
        write!(attrs, r#" stroke-dasharray="{dash}""#).unwrap();
    }
    attrs
}

pub(super) fn ink(node: &Node, index: usize, kind: &str) -> Ink {
    let field = |name: &str| {
        if node.properties.is_empty() {
            return "";
        }
        node.properties
            .get(&format!("edge.{index}.{name}"))
            .map_or("", String::as_str)
    };
    let mut ink = Ink {
        attrs: style::edge(kind).into(),
        id: field("id").into(),
        step: field("step").parse().ok(),
        animation: match field("animation") {
            "fast" => Some("0.6s"),
            "slow" => Some("1.5s"),
            _ => None,
        },
        corner: field("radius")
            .parse()
            .ok()
            .filter(|v| (0..=4096).contains(v)),
        linear: matches!(field("curve"), "linear" | "step"),
        bold: kind == "emphasis",
        stroke: match kind {
            "timeout" | "security" => Some("#bc6241".into()),
            "emphasis" | "stream" => Some("#087f72".into()),
            _ => None,
        },
        roles: [field("left").into(), field("right").into()],
        qualifier: field("qualifier").into(),
        ..Default::default()
    };
    let color = field("stroke");
    if color.len() == 7
        && color.starts_with('#')
        && color[1..].bytes().all(|c| c.is_ascii_hexdigit())
    {
        ink.stroke = Some(color.to_owned());
    }
    ink.width = field("width")
        .parse::<u8>()
        .ok()
        .filter(|w| (1..=32).contains(w))
        .map(|w| w.to_string());
    if ink.width.is_none() {
        ink.width = weight(node).map(|w| w.to_string());
    }
    if !ink.attrs.contains("stroke-dasharray")
        && let Some(dash) = dash(node)
    {
        write!(ink.attrs, r#" stroke-dasharray="{dash}""#).unwrap();
    }
    let pattern = field("line");
    if pattern.is_empty() {
        return ink;
    }
    ink.attrs.clear();
    match pattern {
        "thick" => ink.bold = true,
        "hidden" => ink.hidden = true,
        "dotted" => ink.attrs.push_str(r#" stroke-dasharray="3 5""#),
        "dashed" => ink.attrs.push_str(r#" stroke-dasharray="7 4""#),
        _ => {}
    }
    for end in ["start", "end"] {
        let marker = field(end);
        if matches!(
            marker,
            "tip"
                | "open"
                | "circle"
                | "cross"
                | "triangle"
                | "diamond"
                | "white-diamond"
                | "er-one"
                | "er-many"
                | "er-opt-one"
                | "er-opt-many"
        ) {
            write!(ink.attrs, r#" marker-{end}="url(#flow-{marker})""#).unwrap();
        }
    }
    ink
}

pub(super) fn defs(defs: &mut String, markers: &std::collections::BTreeSet<&str>) {
    for (key, path) in [
        ("circle", r#"<circle cx="6" cy="0" r="4"/>"#),
        ("cross", r#"<path d="M1 -5L11 5M1 5L11 -5"/>"#),
        ("er-one", r#"<path d="M5 -7V7M11 -7V7"/>"#),
        ("er-many", r#"<path d="M5 -7V7M20 -7L9 0L20 7"/>"#),
        (
            "er-opt-one",
            r#"<path d="M13 -7V7"/><circle cx="5" cy="0" r="4"/>"#,
        ),
        (
            "er-opt-many",
            r#"<path d="M20 -7L10 0L20 7"/><circle cx="5" cy="0" r="4"/>"#,
        ),
    ] {
        if markers.contains(key) {
            let tip = if key.starts_with("er-") { 20 } else { 12 };
            write!(defs,r##"<marker id="flow-{key}" markerWidth="22" markerHeight="18" refX="{tip}" refY="0" viewBox="-1 -9 22 18" orient="auto-start-reverse" markerUnits="userSpaceOnUse"><g fill="#ffffff" stroke="#465d71" stroke-width="1.6">{path}</g></marker>"##).unwrap();
        }
    }
}

type Point = (i32, i32);
fn blocked(path: &[Point], b: Bounds, margin: i32) -> bool {
    path.windows(2).any(|s| {
        let ((x, y), (u, v)) = (s[0], s[1]);
        x.max(u) > b.x - b.rx - margin
            && x.min(u) < b.x + b.rx + margin
            && y.max(v) > b.y - b.ry - margin
            && y.min(v) < b.y + b.ry + margin
    })
}
pub(super) fn obstructed(path: &[Point], boxes: &[Bounds], i: usize, j: usize) -> bool {
    boxes
        .iter()
        .enumerate()
        .any(|(n, &b)| n != i && n != j && blocked(path, b, 0))
}

pub(super) fn crowded(boxes: &[Bounds], badge: Option<Bounds>, (x, y): Point) -> bool {
    badge.is_some_and(|b| {
        boxes
            .iter()
            .any(|r| (r.x - x).abs() < r.rx + b.rx && (r.y - y).abs() < r.ry + b.ry)
    })
}

// First look for a clear channel beside either endpoint. When both are
// surrounded by the same rank, leave that rank before following an outer rail.
// Keep the old path and the audit diagnostic if every candidate is obstructed.
pub(super) fn detour(
    boxes: &[Bounds],
    i: usize,
    j: usize,
    margin: i32,
    badge: Option<Bounds>,
    nodes: usize,
) -> Option<(Vec<Point>, Point)> {
    let mut best = None;
    let mut score = (true, i32::MAX);
    for swap in [false, true] {
        let a = boxes[i].oriented(swap);
        let b = boxes[j].oriented(swap);
        let mut try_path = |mut path: Vec<Point>, mid: Point| {
            let len: i32 = path
                .windows(2)
                .map(|s| (s[0].0 - s[1].0).abs() + (s[0].1 - s[1].1).abs())
                .sum();
            let mid = if swap { (mid.1, mid.0) } else { mid };
            let candidate = (crowded(boxes, badge, mid), len);
            if candidate >= score {
                return;
            }
            if swap {
                for p in &mut path {
                    *p = (p.1, p.0)
                }
            }
            if boxes
                .iter()
                .enumerate()
                .any(|(n, &r)| blocked(&path, r, if n == i || n == j { 0 } else { 8 }))
            {
                return;
            }
            score = candidate;
            best = Some((path, mid));
        };
        for side in [-1, 1] {
            let outside = boxes[..nodes]
                .iter()
                .map(|r| r.oriented(swap))
                .map(|r| side * r.x + r.rx)
                .max()
                .unwrap_or(0);
            let rail = side * (outside + margin);
            if (a.y - b.y).abs() >= 16 {
                for x in [a.x + side * (a.rx + 32), b.x + side * (b.rx + 32), rail] {
                    if (x - a.x).abs() < a.rx + 16 || (x - b.x).abs() < b.rx + 16 {
                        continue;
                    }
                    try_path(
                        vec![
                            (a.x + (x - a.x).signum() * a.rx, a.y),
                            (x, a.y),
                            (x, b.y),
                            (b.x + (x - b.x).signum() * b.rx, b.y),
                        ],
                        (x, (a.y + b.y) / 2),
                    );
                }
            }
            // Leave a side port and enter a perpendicular port through
            // the neighboring gap before trying the entire outer perimeter.
            for last in [-1, 1] {
                let from = a.x + side * a.rx;
                let to = b.y + last * b.ry;
                let x = from + side * 32;
                let y = to + last * 24;
                if (x - b.x).abs() >= 16 && (y - a.y).abs() >= 16 {
                    try_path(
                        vec![(from, a.y), (x, a.y), (x, y), (b.x, y), (b.x, to)],
                        (x, (a.y + y) / 2),
                    );
                }
            }
            for first in [-1, 1] {
                for last in [-1, 1] {
                    let start = a.y + first * a.ry;
                    let end = b.y + last * b.ry;
                    let u = start + first * 24;
                    let v = end + last * 24;
                    if (u - v).abs() < 16 {
                        continue;
                    }
                    try_path(
                        vec![
                            (a.x, start),
                            (a.x, u),
                            (rail, u),
                            (rail, v),
                            (b.x, v),
                            (b.x, end),
                        ],
                        (rail, (u + v) / 2),
                    );
                }
            }
        }
    }
    best
}
