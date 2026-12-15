//! Clock-based diagrams have a shared linear scale. A clock position cannot
//! be changed by dragging. Labels can wrap or stack without moving the time.
use super::*;

const LENGTH: i32 = 780;
fn prop<'a>(n: &'a Node, key: &str) -> &'a str {
    n.properties.get(key).map_or("", String::as_str)
}
fn number(n: &Node, key: &str) -> f64 {
    prop(n, key).parse().unwrap_or(0.)
}
fn extent(d: &Diagram) -> (f64, f64) {
    if d.kind == Kind::Waterfall {
        return (
            0.,
            d.nodes
                .iter()
                .map(|n| number(n, "flow.end"))
                .fold(0., f64::max),
        );
    }
    let mut times = d.nodes.iter().map(|n| number(n, "flow.start"));
    let first = times.next().unwrap_or_default();
    times.fold((first, first), |(a, b), t| (a.min(t), b.max(t)))
}
fn role(n: &Node) -> &str {
    match n.kind.as_str() {
        "alert" => "경보",
        "change" => "변경",
        "action" => "조치",
        "recovery" => "복구",
        "error" => "오류",
        "cancelled" => "취소",
        "incomplete" => "미완료",
        "ok" => "정상",
        _ => "",
    }
}
fn colors(n: &Node) -> (&'static str, &'static str) {
    match n.kind.as_str() {
        "alert" | "error" | "cancelled" => ("#fff6df", "#d7972f"),
        "recovery" | "ok" => ("#ddf6f0", "#159581"),
        "action" | "incomplete" => ("#f2ecff", "#8265bb"),
        _ => ("#e6f1ff", "#487eb6"),
    }
}
fn stamp(n: &Node) -> String {
    let at = prop(n, "flow.at");
    if role(n).is_empty() {
        at.into()
    } else {
        format!("{at}  ·  {}", role(n))
    }
}
fn rows(c: &Caption) -> i32 {
    c.title.h + c.details.iter().map(|l| l.h + 3).sum::<i32>()
}
fn depth(n: &Node) -> i32 {
    prop(n, "flow.depth")
        .parse::<i32>()
        .unwrap_or_default()
        .clamp(0, 32)
}

pub(super) fn layout(d: &Diagram, labels: &[Caption], boxes: &mut [Bounds]) -> Vec<Panel> {
    let (lo, hi) = extent(d);
    let x = |t: f64| {
        if hi > lo {
            ((t - lo) / (hi - lo) * f64::from(LENGTH)).round() as i32
        } else {
            0
        }
    };
    let mut top = 0;
    if d.kind == Kind::Waterfall {
        for ((b, n), c) in boxes.iter_mut().zip(&d.nodes).zip(labels) {
            let (left, right) = (x(number(n, "flow.start")), x(number(n, "flow.end")));
            let h = rows(c) + 52;
            *b = Bounds {
                x: (left + right) / 2,
                y: top + h / 2,
                rx: ((right - left) / 2).max(1),
                ry: 10,
            };
            top += h;
        }
        return vec![];
    }
    let mut panels = vec![];
    let mut margin = 100;
    for ((b, n), c) in boxes.iter_mut().zip(&d.nodes).zip(labels) {
        b.x = x(number(n, "flow.start"));
        b.rx = (Label::new(&stamp(n), 410).w / 2 + 14).max(78).max(b.ry);
        b.ry = rows(c) / 2 + 27;
        margin = margin.max(b.rx + 24);
    }
    for group in d.groups.iter().map(Some).chain([None]) {
        let mut lane: Vec<_> = d
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| (n.group.as_ref() == group.map(|g| &g.id)).then_some(i))
            .collect();
        if lane.is_empty() {
            continue;
        }
        let label = Label::new(group.map_or("", |g| &g.label), 460);
        let start = top;
        if group.is_some() {
            top += label.h + 20
        }
        top += 25;
        lane.sort_by_key(|&i| boxes[i].x);
        let mut rows: Vec<Vec<usize>> = vec![];
        for i in lane {
            let b = boxes[i];
            if let Some(row) = rows.iter_mut().find(|row| {
                row.last()
                    .is_some_and(|&j| boxes[j].x + boxes[j].rx + 20 <= b.x - b.rx)
            }) {
                row.push(i);
            } else {
                rows.push(vec![i]);
            }
        }
        for row in rows {
            let half = row.iter().map(|&i| boxes[i].ry).max().unwrap_or_default();
            for i in row {
                boxes[i].y = top + half;
            }
            top += half * 2 + 16;
        }
        if group.is_some() {
            panels.push(Panel {
                label,
                lane: true,
                bounds: Bounds {
                    x: LENGTH / 2,
                    y: (top + start) / 2,
                    rx: LENGTH / 2 + margin,
                    ry: (top - start) / 2,
                },
            });
        }
        top += 18;
    }
    panels
}

pub(super) fn axis(canvas: &mut Canvas, d: &Diagram, scene: &Scene) {
    let boxes = &scene.actual;
    let Some(first) = d.nodes.first() else { return };
    let (_, hi) = extent(d);
    let evidence = match prop(first, "flow.evidence") {
        "observed" => "관측",
        "measured" => "측정",
        _ => "예시",
    };
    let mut caption = format!("{}  ·  {evidence}", d.title);
    if d.kind == Kind::Waterfall {
        write!(caption, "  ·  {}", prop(first, "flow.unit")).unwrap();
    }
    let title = Label::new(&caption, LENGTH);
    let left = if d.kind == Kind::Waterfall {
        -d.nodes.iter().map(depth).max().unwrap_or(0) * 14 - 282
    } else {
        0
    };
    let bottom = boxes
        .last()
        .zip(scene.labels.last())
        .map_or(0, |(b, c)| b.y + (rows(c) + 52) / 2);
    canvas.include(left, -title.h - 58, 0, 0);
    canvas.include(LENGTH, 0, 0, 0);
    title.draw(
        &mut canvas.body,
        LENGTH / 2,
        -title.h / 2 - 58,
        18,
        "#263e59",
    );
    if d.kind == Kind::Waterfall {
        canvas.include(LENGTH + 172, bottom, 0, 0);
        for i in 0..=5 {
            if hi == 0. && i > 0 {
                break;
            }
            let x = LENGTH * i / 5;
            let tick = format!("{:.4}", hi * f64::from(i) / 5.);
            let tick = tick.trim_end_matches('0').trim_end_matches('.');
            write!(canvas.body,r##"<path d="M{x} -7V{bottom}" stroke="#91a9bd" stroke-opacity=".5" stroke-dasharray="4 5"/><text x="{x}" y="-20" font-size="13" fill="#146c63">{tick}</text>"##).unwrap();
        }
        write!(
            canvas.body,
            r##"<text x="{}" y="-20" font-size="13" fill="#146c63">소요 시간</text>"##,
            LENGTH + 96
        )
        .unwrap();
    } else {
        let lo = extent(d).0;
        let caption = if hi == lo {
            "동일 시각".to_string()
        } else {
            format!("경과 {}초", (hi - lo) / 1000.)
        };
        Label::new(&caption, LENGTH).draw(&mut canvas.body, LENGTH / 2, -26, 13, "#146c63");
        write!(
            canvas.body,
            r##"<path d="M0 -8H{LENGTH}" stroke="#91a9bd"/>"##
        )
        .unwrap();
        for b in boxes {
            write!(
                canvas.body,
                r##"<circle cx="{}" cy="-8" r="4" fill="#087f72"/>"##,
                b.x
            )
            .unwrap();
        }
    }
}

pub(super) fn draw(out: &mut String, d: &Diagram, n: &Node, b: Bounds, c: &Caption) {
    let Bounds { x, rx, ry, .. } = b;
    let (fill, stroke) = colors(n);
    let w = 2 * rx;
    let h = 2 * ry;
    write!(out,r#"<rect x="-{rx}" y="-{ry}" width="{w}" height="{h}" rx="7" fill="{fill}" stroke="{stroke}" stroke-width="1.5"/>"#).unwrap();
    let (text_x, mut y) = if d.kind == Kind::Timeline {
        write!(
            out,
            r##"<text x="0" y="{}" fill="#146c63" font-size="12">{}</text>"##,
            21 - ry,
            xml(&stamp(n))
        )
        .unwrap();
        (0, 31 - ry)
    } else {
        let left = -x - 260 - 14 * (d.nodes.iter().map(depth).max().unwrap_or(0) - depth(n));
        let start = prop(n, "flow.start");
        let end = prop(n, "flow.end");
        let duration = prop(n, "flow.duration");
        let unit = prop(n, "flow.unit");
        let meta = format!("{start} – {end} {unit}   {}", role(n));
        write!(out,r##"<text x="{left}" y="{}" text-anchor="start" font-size="12" fill="#146c63">{}</text><text x="{}" y="5" font-size="14" fill="#263e59">{} {}</text>"##,rows(c)/2+19,xml(meta.trim_end()),LENGTH+96-x,xml(duration),xml(unit)).unwrap();
        (left, -rows(c) / 2 - 6)
    };
    for (i, label) in std::iter::once(&c.title).chain(&c.details).enumerate() {
        let x = if d.kind == Kind::Timeline {
            text_x
        } else {
            text_x + label.w / 2
        };
        label.draw(
            out,
            x,
            y + label.h / 2,
            if i == 0 { 15 } else { 13 },
            "#263e59",
        );
        y += label.h + 3;
    }
}
