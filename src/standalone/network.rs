//! Horizontal network buses. Addresses belong to the (bus, host) connection,
//! not to a single global list attached to the host.
use super::{Output, escape};
use std::{collections::BTreeMap, fmt::Write};

#[derive(Default)]
struct Host<'a> {
    shape: &'a str,
    label: &'a str,
    addr: &'a str,
    color: String,
    ports: BTreeMap<usize, &'a str>,
    group: Option<usize>,
}
#[derive(Default)]
struct Band<'a> {
    name: &'a str,
    color: String,
    addr: &'a str,
    full: bool,
}

fn attrs(mut s: &str) -> Option<Vec<(&str, &str)>> {
    let mut out = vec![];
    while !s.trim().is_empty() {
        let (key, rhs) = s.trim().split_once('=')?;
        let rhs = rhs.trim_start();
        let (v, tail) = if let Some(q) = rhs.strip_prefix('"') {
            q.split_once('"')?
        } else {
            rhs.split_once(',').unwrap_or((rhs, ""))
        };
        out.push((key.trim(), v.trim()));
        s = tail.trim().trim_start_matches(',');
    }
    Some(out)
}
fn measure(s: &str) -> i32 {
    s.chars().map(|c| if c.is_ascii() { 9 } else { 15 }).sum()
}
fn label(out: &mut String, x: i32, y: i32, v: &str) {
    if v.is_empty() {
        return;
    }
    let w = measure(v) + 6;
    write!(
        out,
        r#"<text x="{x}" y="{y}" data-flow-box="{} {} {w} 19">{}</text>"#,
        x - w / 2,
        y - 15,
        escape(v)
    )
    .unwrap();
}
const BAD: &str = "nwdiag 네트워크 선언 또는 속성을 확인하세요.";
pub(super) fn draw(s: &str) -> Result<Output, String> {
    let mut hosts = BTreeMap::<&str, Host>::new();
    let mut buses: Vec<Band> = vec![];
    let mut groups: Vec<Band> = vec![];
    let mut links = vec![];
    let mut stack = vec![];
    let (mut group, mut bus) = (None, None);
    let (mut header, mut title, mut footer, mut caption, mut legend) = ("", "", "", "", false);
    let mut legend_text = vec![];
    let mut style = false;
    let mut warn = vec![];
    for raw in s.lines() {
        let row = raw.trim().trim_end_matches(';').trim();
        if row == "// office icon omitted" {
            warn.push("Office 아이콘은 불러오지 않았습니다.".into());
            continue;
        }
        if row.is_empty() || row.starts_with("//") || row.starts_with('@') {
            continue;
        }
        if style || row.starts_with("<style>") {
            style = !row.contains("</style>");
            warn.push("nwdiag의 사용자 스타일을 모두 적용하지 못했습니다.".into());
            continue;
        }
        if row == "legend" {
            legend = true;
            continue;
        }
        if row == "end legend" {
            legend = false;
            continue;
        }
        if legend {
            legend_text.push(row);
            continue;
        }
        let (op, rest) = row
            .split_once(char::is_whitespace)
            .map_or((row, ""), |(k, v)| (k, v.trim()));
        match op {
            "header" => {
                header = rest;
                continue;
            }
            "title" => {
                title = rest;
                continue;
            }
            "footer" => {
                footer = rest;
                continue;
            }
            "caption" => {
                caption = rest;
                continue;
            }
            "}" => {
                (group, bus) = stack.pop().ok_or(BAD)?;
                continue;
            }
            "network" | "group" | "nwdiag" if rest.ends_with('{') => {
                stack.push((group, bus));
                let name = rest.trim_end_matches('{').trim().trim_matches('"');
                if op == "network" {
                    bus = Some(buses.len());
                    buses.push(Band {
                        name,
                        color: "#319686".into(),
                        ..Default::default()
                    });
                } else if op == "group" {
                    group = Some(groups.len());
                    groups.push(Band {
                        name,
                        color: "#9fc6ed".into(),
                        ..Default::default()
                    });
                }
                continue;
            }
            "address" | "description" | "color" | "width" if rest.starts_with('=') => {
                let band = if let Some(g) = group {
                    &mut groups[g]
                } else {
                    &mut buses[bus.ok_or(BAD)?]
                };
                let v = rest[1..].trim().trim_matches('"');
                match op {
                    "address" => band.addr = v,
                    "description" => band.name = v,
                    "width" if v == "full" => band.full = true,
                    "color" if let Some(color) = crate::foreign::color(v) => band.color = color,
                    _ => warn.push(format!("망 속성 {op} 값을 확인하세요.")),
                }
                continue;
            }
            _ => {}
        }
        if let Some((a, b)) = row.split_once(" -- ") {
            let (a, b) = (a.trim(), b.trim());
            hosts.entry(a).or_default();
            hosts.entry(b).or_default();
            links.push((a, b));
            continue;
        }
        let (id, props) = if let Some((id, tail)) = row.split_once('[') {
            (
                id.trim(),
                attrs(tail.strip_suffix(']').ok_or(BAD)?).ok_or(BAD)?,
            )
        } else {
            (row, vec![])
        };
        if !id.chars().all(|c| c.is_alphanumeric() || "_.-".contains(c)) || id.is_empty() {
            warn.push("일부 프레임과 장치 선언을 해석하지 못했습니다.".into());
            continue;
        }
        let node = hosts.entry(id).or_default();
        if group.is_some() {
            node.group = group
        }
        let mut addr = "";
        for (k, v) in props {
            match k {
                "description" => node.label = v,
                "address" => addr = v,
                "shape" => node.shape = v,
                "color" if let Some(color) = crate::foreign::color(v) => node.color = color,
                _ => warn.push("일부 장치 속성을 확인하세요.".into()),
            }
        }
        if let Some(b) = bus {
            node.ports.insert(b, addr);
        } else if !addr.is_empty() {
            node.addr = addr
        }
    }
    if stack.len() == 1 && bus.is_none() && group.is_none() {
        warn.push("nwdiag의 바깥 블록에 닫는 괄호가 없습니다.".into());
    } else if !stack.is_empty() {
        return Err(BAD.into());
    }
    if buses.is_empty()
        || hosts.len() > 2048
        || buses.len() > 2048
        || groups.len() > 2048
        || links.len() > 4096
    {
        return Err(BAD.into());
    }
    let mut columns = hosts.into_iter().collect::<Vec<_>>();
    columns.sort_by_key(|(_, h)| h.group);
    let key_w = buses
        .iter()
        .map(|b| measure(b.name).max(measure(b.addr)))
        .max()
        .unwrap_or(0)
        .max(110)
        + 44;
    let mut col = columns
        .iter()
        .map(|(id, h)| {
            measure(id)
                .max(measure(h.label))
                .max(measure(h.addr))
                .max(h.ports.values().map(|s| measure(s)).max().unwrap_or(0))
        })
        .max()
        .unwrap_or(0)
        .max(92)
        + 56;
    for (i, g) in groups.iter().enumerate() {
        let n = columns
            .iter()
            .filter(|(_, h)| h.group == Some(i))
            .count()
            .max(1) as i32;
        col = col.max(measure(g.name) / n + 36);
    }
    let w = key_w as i64 + col as i64 * columns.len().max(1) as i64 + 30;
    if w > 120000 {
        return Err("네트워크 가로 범위가 너무 큽니다.".into());
    }
    let w = w as i32;
    let x = |i: usize| key_w + i as i32 * col + col / 2;
    let y0 = if groups.is_empty() { 98 } else { 140 };
    let y = |b: usize| y0 + 110 + b as i32 * 95;
    let bottom = y(buses.len() - 1) + 35;
    let h = bottom + 80 + legend_text.len() as i32 * 22;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-family="system-ui,sans-serif" font-size="14" text-anchor="middle" fill="#203546">"##
    );
    label(&mut svg, w / 2, 19, header);
    label(&mut svg, w / 2, 44, title);
    label(&mut svg, w / 2, bottom + 22, caption);
    label(&mut svg, w / 2, h - 12, footer);
    for (i, v) in legend_text.iter().enumerate() {
        label(&mut svg, w / 2, bottom + 46 + 22 * i as i32, v);
    }
    for (i, g) in groups.iter().enumerate() {
        let mut indices = columns
            .iter()
            .enumerate()
            .filter(|(_, (_, host))| host.group == Some(i))
            .map(|(n, _)| n);
        let Some(first) = indices.next() else {
            warn.push("비어 있는 그룹입니다.".into());
            continue;
        };
        let last = indices.next_back().unwrap_or(first);
        write!(svg,r#"<rect x="{}" y="59" width="{}" height="{}" fill="{}" fill-opacity=".18" stroke="{}" rx="12"/>"#,x(first)-col/2+4,(last-first+1)as i32*col-8,bottom-59,g.color,g.color).unwrap();
        label(&mut svg, (x(first) + x(last)) / 2, 83, g.name);
    }
    for (b, band) in buses.iter().enumerate() {
        let yy = y(b);
        let last = if band.full {
            None
        } else {
            columns.iter().rposition(|(_, h)| h.ports.contains_key(&b))
        };
        let end = last.map_or(w - 24, |idx| x(idx) + col / 2 - 10);
        write!(svg,r#"<rect class="network-bus" x="{key_w}" y="{}" width="{}" height="12" rx="6" fill="{}"/>"#,yy-6,end-key_w,band.color).unwrap();
        label(&mut svg, key_w / 2, yy - 3, band.name);
        label(&mut svg, key_w / 2, yy + 17, band.addr);
    }
    for (a, b) in links {
        let Some(u) = columns.iter().position(|(id, _)| *id == a) else {
            continue;
        };
        let Some(v) = columns.iter().position(|(id, _)| *id == b) else {
            continue;
        };
        let row = y0 - 40;
        write!(
            svg,
            r##"<path d="M{} {y0} V{row} H{} V{y0}" stroke="#536a83" fill="none"/>"##,
            x(u),
            x(v)
        )
        .unwrap();
    }
    for (i, (id, host)) in columns.iter().enumerate() {
        let x = x(i);
        if let Some(last) = host.ports.keys().next_back() {
            write!(
                svg,
                r##"<path d="M{x} {y0} V{}" stroke="#415e77" stroke-width="2"/>"##,
                y(*last)
            )
            .unwrap();
        }
        for (&b, v) in &host.ports {
            let yy = y(b);
            write!(svg,r##"<circle cx="{x}" cy="{yy}" r="5" fill="#fff" stroke="#23496b" stroke-width="2"/>"##).unwrap();
            if !v.is_empty() {
                let dw = measure(v) + 10;
                write!(
                    svg,
                    r##"<rect x="{}" y="{}" width="{dw}" height="22" rx="4" fill="#fff"/>"##,
                    x - dw / 2,
                    yy - 38
                )
                .unwrap();
                label(&mut svg, x, yy - 23, v);
            }
        }
        let fill = if host.color.is_empty() {
            "#eff6ff"
        } else {
            &host.color
        };
        let rx = col / 2 - 16;
        let name = if host.label.is_empty() {
            id
        } else {
            host.label
        };
        if name.contains(['<', '[', '*', '\\']) {
            warn.push("장치 설명의 서식·아이콘을 확인하세요.".into())
        }
        let path = match host.shape.to_ascii_lowercase().as_str() {
            "cloud" => format!(
                "M-{} 21 Q-{} -10 -{} -10 Q0 -46 {} -10 Q{} -10 {} 21Z",
                rx,
                rx,
                rx / 2,
                rx / 2,
                rx,
                rx
            ),
            "folder" => format!("M-{rx} 23 V-28 h{} l10 7 H{rx} V23Z", rx / 2),
            "hexagon" => format!("M-{rx} 0 l14 -24 H{} l14 24 -14 24 H{}Z", rx - 14, 14 - rx),
            "database" => {
                format!("M-{rx} -18 Q0 -32 {rx} -18 V18 Q0 32 -{rx} 18Z M-{rx} -18 Q0 -4 {rx} -18")
            }
            "node" => format!(
                "M-{rx} -20 l8 -8 H{} v42 l-8 8 H-{rx}Z M-{rx} -20 H{rx} v42 M{rx} -20 l8 -8",
                rx + 8
            ),
            "" | "rectangle" | "box" | "server" => format!("M-{rx} -24 H{rx} V24 H-{rx}Z"),
            _ => {
                warn.push("일부 장치 기호를 사각형으로 표시했습니다.".into());
                format!("M-{rx} -24 H{rx} V24 H-{rx}Z")
            }
        };
        write!(svg,r##"<path transform="translate({x} {y0})" d="{path}" stroke="#53739a" stroke-width="1.5" fill="{fill}"/>"##).unwrap();
        label(&mut svg, x, y0 + 5, name);
        label(&mut svg, x, y0 + 44, host.addr);
    }
    if svg.len() > 8 * 1024 * 1024 {
        return Err(BAD.into());
    }
    svg.push_str("</svg>");
    Ok(Output {
        svg,
        unsupported: warn,
    })
}
