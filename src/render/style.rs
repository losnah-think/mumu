use super::*;

pub(super) fn edge(kind: &str) -> &'static str {
    match kind {
        "retry" | "timeout" | "batch" | "dashed" | "dependency" | "async" | "return"
        | "message" | "trace" | "refine" | "derive" | "verify" | "satisfy" => {
            r#"stroke-dasharray="7 4" marker-end="url(#flow-open)""#
        }
        "aggregation" => r#"marker-start="url(#flow-white-diamond)""#,
        "composition" | "contains" => r#"marker-start="url(#flow-diamond)""#,
        "inherits" => r#"marker-end="url(#flow-triangle)""#,
        "implements" => r#"stroke-dasharray="6 4" marker-end="url(#flow-triangle)""#,
        "one_to_many" => r#"marker-start="url(#flow-one)" marker-end="url(#flow-many)""#,
        "many_to_one" => r#"marker-start="url(#flow-many)" marker-end="url(#flow-one)""#,
        "one_to_one" => r#"marker-start="url(#flow-one)" marker-end="url(#flow-one)""#,
        "many_to_many" => r#"marker-start="url(#flow-many)" marker-end="url(#flow-many)""#,
        "binding" | "connector" | "physical" | "association" => "",
        "logical" => r#"stroke-dasharray="5 5""#,
        "vpn" => r#"stroke-dasharray="12 4 2 4""#,
        "conditional" => r#"marker-start="url(#flow-white-diamond)" marker-end="url(#flow-tip)""#,
        "skip" | "default" => r#"stroke-dasharray="8 5" marker-end="url(#flow-tip)""#,
        _ => r#"marker-end="url(#flow-tip)""#,
    }
}

pub(super) fn panel(out: &mut String, p: &Panel) {
    let Bounds { x, y, rx, ry } = p.bounds;
    let (left, top, w, h, head) = (x - rx, y - ry, rx * 2, ry * 2, p.label.h + 20);
    let dash = if p.lane { "none" } else { "7 5" };
    write!(out,r##"<rect x="{left}" y="{top}" width="{w}" height="{h}" rx="8" fill="#f4fbfa" fill-opacity=".52" stroke="#8fbdb8" stroke-dasharray="{dash}"/><rect x="{left}" y="{top}" width="{w}" height="{head}" rx="8" fill="#ddf6f0"/>"##).unwrap();
    let title_x = if p.lane && w > 420 {
        left + 20 + p.label.w / 2
    } else {
        x
    };
    p.label.draw(out, title_x, top + head / 2, 15, "#075f57");
}

pub(super) fn metric(node: &Node, key: &str) -> Option<i32> {
    node.properties
        .get(key)?
        .parse()
        .ok()
        .filter(|v| (0..=4096).contains(v))
}
pub(super) fn gap(d: &Diagram, key: &str, default: i32) -> i32 {
    d.nodes
        .first()
        .and_then(|n| metric(n, key))
        .unwrap_or(default)
}
fn tint(ty: &str) -> &'static str {
    match ty {
        "failure" | "waiting" | "security" => "#fff6df",
        "active" | "frontend" | "backend" | "ingest" | "transform" => "#e6f1ff",
        "success" | "consumer" => "#ddf6f0",
        "input" | "output" | "person" | "system" | "start" | "end" | "user" => "#ddf6f0",
        "gateway" | "queue" | "loss" | "linear" | "firewall" | "gru" | "lstm" | "rnn" => "#fff6df",
        "attention" | "transformer" | "activation" | "requirement" => "#f2ecff",
        "component" | "conv" | "pooling" | "container" | "layer" => "#e6f1ff",
        _ => "#ffffff",
    }
}

/// An illustration above the text. Details follow the title line by line.
pub(super) fn card(out: &mut String, n: &Node, b: Bounds, c: &Caption, icon: &str, iso: bool) {
    let Bounds { rx, ry, .. } = b;
    let (w, h, fill) = (rx * 2, ry * 2, tint(&n.kind));
    let radius = metric(n, "ink.corner").unwrap_or(12);
    write!(out,r##"<rect x="-{rx}" y="-{ry}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="#91a9bd" stroke-width="1.7"/>"##).unwrap();
    iso::icon(out, icon, b, iso);
    let kind = if c.sub.is_empty() { 0 } else { 18 };
    let text = kind + c.title.h + c.details.iter().map(|l| l.h + 3).sum::<i32>();
    let mut y = (iso::ICON - 2 - text) / 2;
    if kind > 0 {
        Label::new(&c.sub, 210).draw(out, 0, y + kind / 2, 11, "#146c63");
        y += kind;
    }
    c.title.draw(out, 0, y + c.title.h / 2, 16, "#263e59");
    y += c.title.h + 3;
    for line in &c.details {
        line.draw(out, 0, y + line.h / 2, 14, "#263e59");
        y += line.h + 3;
    }
}

pub(super) fn shape(out: &mut String, k: Kind, n: &Node, b: Bounds, c: &Caption, iso: bool) {
    let Bounds { rx, ry, .. } = b;
    let (w, h) = (rx * 2, ry * 2);
    let ty = n.kind.as_str();
    let fill = tint(ty);
    let dash = if matches!(ty, "external" | "annotation" | "constraint") {
        "5 4"
    } else {
        "none"
    };
    let mut y = 0;
    if !c.details.is_empty() || matches!(k, Kind::Erd | Kind::Class | Kind::Sysml) {
        let head_fill = if fill == "#ffffff" { "#ddf6f0" } else { fill };
        let compact =
            c.details.is_empty() && n.properties.get("ink.compact").is_some_and(|s| s == "true");
        let head = h - c.details.iter().map(|l| l.h + 7).sum::<i32>() - if compact { 0 } else { 8 };
        let radius = metric(n, "ink.corner").unwrap_or(6);
        let head_fill = n.palette().map_or(head_fill, |p| p.0);
        write!(out,r##"<rect x="-{rx}" y="-{ry}" width="{w}" height="{h}" rx="{radius}" fill="#ffffff" stroke="#91a9bd" stroke-width="1.6"/><rect x="-{rx}" y="-{ry}" width="{w}" height="{head}" rx="{radius}" fill="{head_fill}"/>"##).unwrap();
        y = -ry + head / 2;
        if let Some(color) = n.properties.get("ink.badge").filter(|v| crate::is_color(v)) {
            let x = 16 - rx;
            write!(
                out,
                r##"<circle cx="{x}" cy="{y}" r="10" fill="{color}" stroke="#315777"/>"##
            )
            .unwrap();
            Label::new("C", 16).draw(out, x, y, 12, "#263e59");
        }
        let mut row = -ry + head + 3;
        for text in &c.details {
            write!(out, r##"<path d="M-{rx} {row} H{rx}" stroke="#c8e6e0"/>"##).unwrap();
            text.draw(out, 0, row + text.h / 2 + 3, 14, "#263e59");
            row += text.h + 7;
        }
    } else if scene::diamond(k, n) {
        write!(out,r##"<path d="M0 -{ry} L{rx} 0 0 {ry} -{rx} 0 Z" fill="#fff6df" stroke="#d7972f" stroke-width="2"/>"##).unwrap();
        let sign = match ty {
            "parallel" => "+",
            "inclusive" => "○",
            "complex" => "✳",
            _ => "×",
        };
        Label::new(sign, 40).draw(out, 0, -ry / 2, 16, "#805218");
        y = 7;
    } else if scene::event(k, n) {
        let stroke = if ty == "end" { 4 } else { 2 };
        let cy = -ry + 20;
        write!(out,r##"<circle cx="0" cy="{cy}" r="18" fill="{fill}" stroke="#087f72" stroke-width="{stroke}"/>"##).unwrap();
        let icon = match ty {
            "timer" => "◷",
            "message" => "✉",
            "event" => "○",
            _ => "",
        };
        Label::new(icon, 40).draw(out, 0, cy, 18, "#075f57");
        y = 20;
    } else if iso && matches!(ty, "database" | "cache" | "storage" | "nas") {
        // The walls of the slab complete the cylinder.
        write!(out,r##"<ellipse cx="0" cy="0" rx="{rx}" ry="{ry}" fill="#ddf6f0" stroke="#159581" stroke-width="1.6"/>"##).unwrap();
    } else if matches!(ty, "database" | "cache" | "storage" | "nas") {
        let top = -ry + 10;
        let bottom = ry - 10;
        write!(out,r##"<path d="M-{rx} {top} V{bottom} A{rx} 10 0 0 0 {rx} {bottom} V{top}" fill="#ddf6f0" stroke="#159581" stroke-width="1.6"/><ellipse cx="0" cy="{top}" rx="{rx}" ry="10" fill="#ffffff" stroke="#159581" stroke-width="1.6"/>"##).unwrap();
        y = 5;
    } else if matches!(ty, "data" | "document" | "io") {
        let path = if ty == "io" {
            format!("M{} -{ry} H{rx} L{} {ry} H-{rx} Z", 14 - rx, rx - 14)
        } else {
            format!(
                "M-{rx} -{ry} H{rx} V{} q-{} -15 -{rx} 0 t-{rx} 0 Z",
                ry - 8,
                rx / 2
            )
        };
        write!(
            out,
            r##"<path d="{path}" fill="#ffffff" stroke="#159581" stroke-width="1.7"/>"##
        )
        .unwrap();
    } else {
        let radius = match ty {
            "input" | "output" | "router" | "person" | "start" | "end" => ry,
            "server" | "switch" | "firewall" => 4,
            _ => 12,
        };
        let radius = metric(n, "ink.corner").unwrap_or(radius);
        write!(out,r##"<rect x="-{rx}" y="-{ry}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="#159581" stroke-width="1.7" stroke-dasharray="{dash}"/>"##).unwrap();
        if matches!(ty, "subprocess" | "process") {
            let x = rx - 10;
            write!(
                out,
                r##"<path d="M-{x} -{ry} V{ry} M{x} -{ry} V{ry}" stroke="#159581"/>"##
            )
            .unwrap();
        }
        if k == Kind::Network || ty == "person" {
            let path = match ty {
                "person" => {
                    "M-5 -5 A5 5 0 1 0 5 -5 A5 5 0 1 0 -5 -5 M-10 9 Q-10 -2 0 0 Q10 -2 10 9"
                }
                "cloud" => "M-10 6 C-22 6 -17 -7 -10 -5 C-6 -16 7 -12 7 -6 C19 -7 20 7 12 6 Z",
                "ap" => "M-13 -2 Q0 -16 13 -2 M-8 3 Q0 -6 8 3 M-3 8 Q0 4 3 8",
                "loadbalancer" => "M-14 0 H0 M0 -8 V8 M0 -8 H14 M0 0 H14 M0 8 H14",
                "switch" => "M-12 -6 H12 V6 H-12 Z M-7 -2 V2 M-2 -2 V2 M3 -2 V2 M8 -2 V2",
                "router" => "M-14 -4 H14 l-5 -5 M14 4 H-14 l5 5",
                "firewall" => "M-13 -8 H13 V8 H-13 Z M-13 0 H13 M0 -8 V0 M-7 0 V8 M7 0 V8",
                "pc" | "laptop" => "M-12 -9 H12 V5 H-12 Z M0 5 V9 M-6 9 H6",
                _ => "M-12 -8 H12 V8 H-12 Z M-12 0 H12 M-7 -4 h3 M-7 4 h3",
            };
            write!(out,r##"<path transform="translate(0 {})" d="{path}" stroke="#087f72" stroke-width="1.8" fill="none"/>"##,-ry+18).unwrap();
            y = 12;
        }
    }
    if !c.sub.is_empty() {
        Label::new(&c.sub, 210).draw(out, 0, y - c.title.h / 2, 11, "#146c63");
        y += 9;
    }
    c.title.draw(out, 0, y, 16, "#263e59");
}

pub(super) fn finish(
    d: &Diagram,
    body: String,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    native: bool,
) -> String {
    let mut defs = String::new();
    links::defs(&mut defs, &body);
    for icon in crate::icons::all() {
        if body.contains(&format!("\"#flow-icon-{}\"", icon.name)) {
            write!(
                defs,
                r#"<g id="flow-icon-{}">{}</g>"#,
                icon.name,
                icon.markup()
            )
            .unwrap();
        }
    }
    if body.contains("url(#flow-shadow)") {
        defs.push_str(r##"<filter id="flow-shadow" x="-20%" y="-20%" width="150%" height="150%"><feDropShadow dx="3" dy="3" stdDeviation="1.5" flood-color="#111827" flood-opacity="0.35"/></filter>"##);
    }
    for (id, path, fill) in [
        ("tip", "M0 -4 L8 0 0 4 Z", "#687f93"),
        ("open", "M0 -5 L9 0 0 5", "none"),
        ("triangle", "M0 -6 L12 0 0 6 Z", "#ffffff"),
        ("white-diamond", "M0 0 L6 -4 12 0 6 4 Z", "#ffffff"),
        ("diamond", "M0 0 L6 -4 12 0 6 4 Z", "#687f93"),
        ("one", "M3 -7 V7", "none"),
        ("many", "M10 -7 L0 0 10 7", "none"),
    ] {
        if body.contains(&format!("url(#flow-{id})")) {
            let tip = if id == "tip" {
                8
            } else if id == "open" {
                9
            } else {
                12
            };
            write!(defs,r##"<marker id="flow-{id}" markerWidth="16" markerHeight="16" refX="{tip}" refY="0" viewBox="-1 -8 16 16" orient="auto-start-reverse" markerUnits="userSpaceOnUse"><path d="{path}" stroke="#687f93" stroke-width="1.5" fill="{fill}"/></marker>"##).unwrap();
        }
    }
    let background = if d.theme == "dark" {
        format!(r##"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="#0f1928"/>"##)
    } else {
        String::new()
    };
    let font = if d.theme == "handdrawn" {
        "Chalkboard, cursive"
    } else {
        "Inter, Noto Sans KR, Apple SD Gothic Neo, Malgun Gothic, system-ui, sans-serif"
    };
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}" role="group" aria-label="{title}" data-theme="{}" font-family="{font}" font-weight="600" text-anchor="middle"><title>{title}</title><defs>{defs}</defs>{background}{body}</svg>"#,
        xml(&d.theme),
        title = xml(&d.title)
    );
    let changes: &[(&str, &str)] = match d.theme.as_str() {
        // Imported graphs apply their source colors after rendering.
        "default" if native => &[
            ("#087f72", "#084CB5"),
            ("#159581", "#084CB5"),
            ("#ddf6f0", "#EAF1FF"),
            ("#f4fbfa", "#F5F8FC"),
            ("#263e59", "#101D38"),
            ("#075f57", "#191A5B"),
            ("#146c63", "#003D9A"),
            ("#91a9bd", "#79899F"),
            ("#8fbdb8", "#79899F"),
            ("#687f93", "#53637B"),
            ("#805218", "#985400"),
        ],
        "dark" => &[
            ("#ffffff", "#213348"),
            ("#263e59", "#e4ecf9"),
            ("#075f57", "#b2fff0"),
            ("#146c63", "#b1f1ea"),
            ("#805218", "#ffdfa3"),
            ("#ddf6f0", "#15413f"),
            ("#f4fbfa", "#1d3142"),
            ("#def5ef", "#213c4c"),
            ("#fff6df", "#453825"),
            ("#f2ecff", "#3c3154"),
            ("#e6f1ff", "#223953"),
            ("#687f93", "#a4b9ce"),
            ("#087f72", "#5fd1be"),
            ("#159581", "#60b9be"),
        ],
        "corporate" => &[
            ("#087f72", "#21447a"),
            ("#159581", "#486791"),
            ("#ddf6f0", "#e8eef8"),
            ("#075f57", "#234471"),
            ("#146c63", "#274f82"),
            ("#f4fbfa", "#f1f5fc"),
        ],
        "colorblind-safe" => &[
            ("#087f72", "#0072b2"),
            ("#159581", "#0072b2"),
            ("#d7972f", "#d55e00"),
            ("#ddf6f0", "#deeff9"),
            ("#fff6df", "#fff3ce"),
            ("#146c63", "#18577a"),
            ("#075f57", "#154768"),
        ],
        "handdrawn" => &[
            ("#ffffff", "#fffdf4"),
            ("#087f72", "#374458"),
            ("#159581", "#475569"),
        ],
        _ => &[],
    };
    for (old, new) in changes {
        for attr in ["stroke", "fill"] {
            let token = format!(r#" {attr}="{old}""#);
            if svg.contains(&token) {
                svg = svg.replace(&token, &format!(r#" {attr}="{new}""#));
            }
        }
    }
    if d.theme == "handdrawn" {
        svg = svg.replace(
            "stroke-width=\"1.7\"",
            r#"stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round""#,
        );
    }
    if d.theme == "colorblind-safe" {
        svg = svg.replace("stroke-width=\"1.", "stroke-width=\"2.");
    }
    svg
}

// Only touch generated shape attributes. Escaped titles and label contents
// cannot match a tag. Single quotes keep explicit colors out of theme swaps.
pub(super) fn paint(out: &mut String, markup: &str, (fill, stroke, text): (&str, &str, &str)) {
    let mut body = true;
    for tag in markup.split_inclusive('>') {
        let mut attrs = tag;
        let colors = if tag.starts_with("<text ") {
            let color = tag
                .split_once(" data-ink-color=\"")
                .and_then(|(_, v)| v.split_once('"'))
                .map(|(v, _)| v)
                .filter(|v| crate::is_color(v))
                .unwrap_or(text);
            [("fill", color), ("stroke", "")]
        } else if body && tag.starts_with('<') && tag.contains(" fill=\"") {
            body = false;
            [("fill", fill), ("stroke", stroke)]
        } else {
            out.push_str(tag);
            continue;
        };
        for (name, color) in colors {
            if !color.is_empty()
                && let Some((before, rest)) = attrs.split_once(&format!(" {name}=\""))
                && let Some((_, after)) = rest.split_once('"')
            {
                write!(out, "{before} {name}='{color}'").unwrap();
                attrs = after;
            }
        }
        out.push_str(attrs);
    }
}

// Numeric stroke properties are revalidated here. No arbitrary CSS is emitted.
pub(super) fn outline(mut svg: String, node: &Node) -> String {
    let Some(spec) = node.properties.get("flow.style") else {
        return svg;
    };
    let Some(pos) = svg.find(" stroke-width=\"") else {
        return svg;
    };
    let start = pos + " stroke-width=\"".len();
    let Some(end) = svg[start..].find('"').map(|n| n + start) else {
        return svg;
    };
    let mut weight = None;
    let mut dash = None;
    for attr in spec.split_whitespace().skip(3) {
        if let Some(raw) = attr.strip_prefix("w=")
            && let Ok(w) = raw.parse::<f32>()
            && (0.25..=20.).contains(&w)
        {
            weight = Some(w)
        }
        if let Some(raw) = attr.strip_prefix("d=")
            && raw.len() <= 32
            && raw.split(',').all(|v| v.parse::<u8>().is_ok())
        {
            dash = Some(raw)
        }
    }
    if let Some(dash) = dash {
        if svg[end..]
            .split('>')
            .next()
            .is_some_and(|s| s.contains(" stroke-dasharray="))
        {
            svg = svg.replacen(
                "stroke-dasharray=\"none\"",
                &format!("stroke-dasharray=\"{}\"", dash.replace(',', " ")),
                1,
            );
        } else {
            svg.insert_str(
                end + 1,
                &format!(" stroke-dasharray=\"{}\"", dash.replace(',', " ")),
            );
        }
    }
    if let Some(weight) = weight {
        svg.replace_range(start..end, &weight.to_string())
    }
    svg
}
