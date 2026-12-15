//! Nested C4 boundaries with source-ordered elements, technology and relationship labels.
use super::*;
const BAD: &str = "C4 구성 요소 및 연결을 확인하세요.";
const INK: &str = "#243c54";

fn arguments(s: &str) -> Result<Vec<&str>, String> {
    let mut quote = false;
    let mut escaped = false;
    let mut start = 0;
    let mut args = vec![];
    for (i, c) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' => escaped = true,
            '"' => quote = !quote,
            ',' if !quote => {
                args.push(s[start..i].trim().trim_matches('"'));
                start = i + 1;
            }
            _ => (),
        }
    }
    if quote {
        return Err(BAD.into());
    }
    args.push(s[start..].trim().trim_matches('"'));
    Ok(args)
}
fn wrap(text: &str) -> Vec<String> {
    let mut lines = vec![];
    for row in text
        .replace("<br/>", "\n")
        .replace("<br>", "\n")
        .split('\n')
    {
        let mut buf = String::new();
        for word in row.split_whitespace() {
            if !buf.is_empty() && measure(&buf) + measure(word) > 258 {
                lines.push(std::mem::take(&mut buf));
            }
            if !buf.is_empty() {
                buf.push(' ');
            }
            buf.push_str(word);
        }
        if !buf.is_empty() {
            lines.push(buf);
        }
    }
    lines
}
#[derive(Default, Copy, Clone)]
struct Style<'a> {
    fill: Option<&'a str>,
    line: Option<&'a str>,
    color: Option<&'a str>,
    dx: i32,
    dy: i32,
}
#[derive(Default)]
struct Card<'a> {
    id: &'a str,
    kind: &'a str,
    label: &'a str,
    details: Vec<String>,
    group: bool,
    children: Vec<usize>,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
struct Link<'a> {
    kind: &'a str,
    a: &'a str,
    b: &'a str,
    details: String,
}
fn size(cards: &mut [Card], index: usize, cols: usize, bounds: usize) -> Result<(), String> {
    if !cards[index].group {
        return Ok(());
    }
    let mut y = cards[index].h + 18;
    for group in [false, true] {
        let children: Vec<_> = cards[index]
            .children
            .iter()
            .copied()
            .filter(|&j| cards[j].group == group)
            .collect();
        for row in children.chunks(if group { bounds } else { cols }) {
            let mut x = 30;
            let mut height = 0;
            for &j in row {
                size(cards, j, cols, bounds)?;
                cards[j].x = x;
                cards[j].y = y;
                height = height.max(cards[j].h);
                x += cards[j].w + 106;
                if x > 100000 {
                    return Err(BAD.into());
                }
            }
            cards[index].w = cards[index].w.max(x - 76);
            y += height + 98;
            if y > 119000 {
                return Err(BAD.into());
            }
        }
    }
    cards[index].h = y - 58.min(y / 4);
    Ok(())
}
pub(super) fn draw(family: &str, rows: &[&str]) -> ResultSvg {
    let mut cards = vec![Card {
        group: true,
        ..Default::default()
    }];
    let mut stack = vec![0];
    let mut ids = HashMap::new();
    let mut links = vec![];
    let mut title = "";
    let mut partial = false;
    let mut node_style = HashMap::new();
    let mut edge_style = HashMap::new();
    let (mut cols, mut boundaries) = (3usize, 2usize);
    for line in rows {
        let s = line.trim().trim_end_matches(';');
        if let Some(name) = s.strip_prefix("title ") {
            title = name;
            continue;
        }
        if s == "}" {
            if stack.len() == 1 {
                return Err(BAD.into());
            }
            stack.pop();
            continue;
        }
        let group = s.ends_with('{');
        let Some((tag, rest)) = s.trim_end_matches('{').trim_end().split_once('(') else {
            partial = true;
            continue;
        };
        let args = arguments(rest.strip_suffix(')').ok_or(BAD)?)?;
        if matches!(
            tag,
            "UpdateElementStyle" | "UpdateRelStyle" | "UpdateLayoutConfig"
        ) {
            let take = match tag {
                "UpdateElementStyle" => 1,
                "UpdateRelStyle" => 2,
                _ => 0,
            };
            let mut style = Style::default();
            for raw in args.get(take..).ok_or(BAD)? {
                let (key, value) = raw.split_once('=').ok_or(BAD)?;
                let value = value.trim().trim_matches('"');
                let offset = || {
                    value
                        .parse::<i32>()
                        .ok()
                        .filter(|n| (-5000..=5000).contains(n))
                        .ok_or(BAD)
                };
                match key.trim().trim_start_matches('$') {
                    "bgColor" if paint(value).is_some() => style.fill = Some(value),
                    "textColor" | "fontColor" if paint(value).is_some() => {
                        style.color = Some(value)
                    }
                    "borderColor" | "lineColor" if paint(value).is_some() => {
                        style.line = Some(value)
                    }
                    "offsetX" => style.dx = offset()?,
                    "offsetY" => style.dy = offset()?,
                    "c4ShapeInRow" => cols = value.parse().map_err(|_| BAD)?,
                    "c4BoundaryInRow" => boundaries = value.parse().map_err(|_| BAD)?,
                    _ => partial = true,
                }
            }
            if take == 1 {
                node_style.insert(args[0], style);
            }
            if take == 2 {
                edge_style.insert((args[0], args[1]), style);
            }
            continue;
        }
        if tag == "BiRel" || tag == "Rel" || tag.starts_with("Rel_") {
            if args.len() < 3 {
                return Err(BAD.into());
            }
            partial |= args.len() > 4 || !matches!(tag, "Rel" | "Rel_Back" | "BiRel");
            let details = args[2..].join(" · ").replace("<br/>", " ");
            links.push(Link {
                kind: tag,
                a: args[0],
                b: args[1],
                details,
            });
            continue;
        }
        let (id, label) = (*args.first().ok_or(BAD)?, *args.get(1).ok_or(BAD)?);
        if id.is_empty() || label.is_empty() || ids.insert(id, cards.len()).is_some() {
            return Err(BAD.into());
        }
        let known = matches!(
            tag.trim_end_matches("_Ext"),
            "Person"
                | "System"
                | "SystemDb"
                | "SystemQueue"
                | "Container"
                | "ContainerDb"
                | "ContainerQueue"
                | "Component"
                | "ComponentDb"
                | "ComponentQueue"
        );
        partial |= if group {
            !(tag.ends_with("Boundary") || tag == "Deployment_Node")
        } else {
            !known
        };
        partial |= args.len() > 4 || args.iter().any(|s| s.starts_with('$'));
        let details = args[2..].iter().flat_map(|s| wrap(s)).collect::<Vec<_>>();
        let w = details
            .iter()
            .map(|s| measure(s) + 42)
            .max()
            .unwrap_or(0)
            .max(measure(label) + 76)
            .max(305);
        let h = if group { 66 } else { 82 } + details.len() as i32 * 21;
        let parent = *stack.last().ok_or(BAD)?;
        let i = cards.len();
        cards[parent].children.push(i);
        cards.push(Card {
            kind: tag,
            id,
            label,
            group,
            details,
            w,
            h,
            ..Default::default()
        });
        if group {
            stack.push(i);
        }
        if stack.len() > 36 || w > 95000 || h > 110000 {
            return Err(BAD.into());
        }
    }
    if stack.len() != 1 || cols == 0 || boundaries == 0 || cards.len() == 1 {
        return Err(BAD.into());
    }
    cards[0].h = if title.is_empty() { 12 } else { 53 };
    size(&mut cards, 0, cols, boundaries)?;
    let mut p = Page::default();
    p.label(30, 30, title, INK);
    for i in 1..cards.len() {
        let c = &cards[i];
        let (x, y, w, h) = (c.x, c.y, c.w, c.h);
        let style = node_style.get(c.id).copied().unwrap_or_default();
        let outside = c.kind.ends_with("_Ext");
        let fill = style.fill.unwrap_or(if c.group {
            "#f5f9fc"
        } else if outside {
            "#5e7183"
        } else if c.kind.starts_with("Person") {
            "#13436c"
        } else {
            "#18659f"
        });
        let ink = style.color.unwrap_or(if c.group { INK } else { "white" });
        let stroke = style.line.unwrap_or(if c.group { "#9ab5cb" } else { fill });
        write!(p.body, r#"<g data-c4-id="{}">"#, escape(c.id)).unwrap();
        if c.group {
            p.body.push_str("<g stroke-dasharray=\"6 4\">");
        }
        p.rect(x, y, w, h, fill, stroke);
        if c.group {
            p.body.push_str("</g>");
        }
        if c.kind.starts_with("Person") {
            p.circle(x + 21, y + 17, 7, ink);
            p.line(x + 21, y + 24, x + 21, y + 35, ink);
            p.line(x + 13, y + 30, x + 29, y + 30, ink);
        } else if c.kind.contains("Db") {
            write!(
                p.body,
                r#"<ellipse cx="{}" cy="{}" rx="12" ry="5" stroke="{ink}" fill="none"/>"#,
                x + 22,
                y + 17
            )
            .unwrap();
            p.line(x + 10, y + 17, x + 10, y + 33, ink);
            p.line(x + 34, y + 17, x + 34, y + 33, ink);
            p.line(x + 10, y + 33, x + 34, y + 33, ink);
        } else if c.kind.contains("Queue") {
            for k in 0..3 {
                p.line(x + 10 + k * 8, y + 13, x + 10 + k * 8, y + 30, ink);
            }
        }
        p.body.push_str("<g font-weight=\"700\">");
        p.label(x + 46, y + 25, c.label, ink);
        p.body.push_str("</g>");
        p.label(x + 16, y + 49, &format!("[{}]", c.kind), ink);
        for (j, detail) in c.details.iter().enumerate() {
            p.label(x + 16, y + 71 + j as i32 * 21, detail, ink);
        }
        p.body.push_str("</g>");
        for j in c.children.clone() {
            cards[j].x += x;
            cards[j].y += y;
        }
    }
    let mut labels = vec![];
    for (i, edge) in links.iter().enumerate() {
        let style = edge_style
            .get(&(edge.a, edge.b))
            .copied()
            .unwrap_or_default();
        let (a, b) = if edge.kind == "Rel_Back" {
            (edge.b, edge.a)
        } else {
            (edge.a, edge.b)
        };
        let src = &cards[*ids.get(a).ok_or(BAD)?];
        let dst = &cards[*ids.get(b).ok_or(BAD)?];
        let ink = style.line.unwrap_or(INK);
        let (x, y) = (src.x + src.w / 2, src.y + src.h / 2);
        let (u, v) = (dst.x + dst.w / 2, dst.y + dst.h / 2);
        let right = (u - x).signum();
        let down = (v - y).signum();
        let (a, b, c, d) = if (u - x).abs() > (v - y).abs() {
            (x + right * src.w / 2, y, u - right * dst.w / 2, v)
        } else {
            (x, y + down * src.h / 2, u, v - down * dst.h / 2)
        };
        let mx = (a + c) / 2;
        let my = (b + d) / 2;
        maps::arrow(&mut p, (a, b), (c, d), ink, false);
        if edge.kind == "BiRel" {
            maps::arrow(&mut p, (c, d), (a, b), ink, false);
        }
        let text = if family == "C4Dynamic" {
            format!("{}. {}", i + 1, edge.details)
        } else {
            edge.details.clone()
        };
        labels.push((
            (mx + style.dx).max(18),
            (my + style.dy).max(22),
            text,
            style,
        ));
    }
    for (x, y, text, style) in labels {
        let rows = wrap(&text);
        let w = rows.iter().map(|s| measure(s)).max().unwrap_or(0) + 20;
        let h = rows.len() as i32 * 20 + 8;
        let x = (x - w / 2).max(8);
        let y = (y - h / 2).max(8);
        p.rect(
            x,
            y,
            w,
            h,
            style.fill.unwrap_or("white"),
            style.line.unwrap_or("#c7d6e5"),
        );
        for (i, t) in rows.iter().enumerate() {
            p.label(
                x + 10,
                y + 18 + i as i32 * 20,
                t,
                style.color.unwrap_or(INK),
            );
        }
    }
    p.finish(if partial {
        "일부 C4 관계 방향, 매크로 또는 추가 설정을 단순화했습니다."
    } else {
        ""
    })
}
