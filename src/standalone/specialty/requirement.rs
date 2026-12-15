//! SysML requirement cards retain the source type, field order and relationship polarity.
use super::*;
use std::collections::VecDeque;
const BAD: &str = "요구사항 선언, 속성 또는 관계를 확인하세요.";
const INK: &str = "#234263";

#[derive(Default)]
struct Style<'a> {
    fill: Option<&'a str>,
    stroke: Option<&'a str>,
    ink: Option<&'a str>,
    weight: Option<u16>,
    thickness: Option<u16>,
}
impl<'a> Style<'a> {
    fn apply(&mut self, raw: &'a str) -> bool {
        let mut partial = false;
        for prop in raw.split(',') {
            let Some((k, v)) = prop.trim().split_once(':') else {
                partial = true;
                continue;
            };
            let v = v.trim();
            let px = || {
                v.trim_end_matches("px")
                    .parse::<u16>()
                    .ok()
                    .filter(|n| (1..=16).contains(n))
            };
            match k.trim() {
                "fill" if paint(v).is_some() => self.fill = Some(v),
                "stroke" if paint(v).is_some() => self.stroke = Some(v),
                "color" if paint(v).is_some() => self.ink = Some(v),
                "stroke-width" if px().is_some() => self.thickness = px(),
                "font-weight" if matches!(v, "bold" | "normal") => {
                    self.weight = Some(if v == "bold" { 700 } else { 400 })
                }
                _ => partial = true,
            }
        }
        partial
    }
}
struct Card<'a> {
    name: &'a str,
    kind: &'a str,
    fields: Vec<(&'a str, &'a str)>,
    class: &'a str,
}
fn unquote(s: &str) -> Result<&str, String> {
    let s = s.trim();
    if let Some(v) = s.strip_prefix('"') {
        return v.strip_suffix('"').ok_or(BAD.into());
    }
    if s.is_empty() || s.ends_with('"') {
        return Err(BAD.into());
    }
    Ok(s)
}
fn markdown(p: &mut Page, mut x: i32, y: i32, mut s: &str, color: &str) -> bool {
    if !s.contains('*') && !s.contains("__") {
        p.plain_label(x, y, s, color);
        return false;
    }
    let mut partial = false;
    while !s.is_empty() {
        let Some(i) = s.find(['*', '_']) else {
            p.plain_label(x, y, s, color);
            break;
        };
        if i > 0 {
            p.plain_label(x, y, &s[..i], color);
            x += measure(&s[..i]);
            s = &s[i..];
        }
        let bold = s.starts_with("**") || s.starts_with("__");
        let sep = &s[..if bold { 2 } else { 1 }];
        if sep == "_" || !s[sep.len()..].contains(sep) {
            if sep != "_" {
                partial = true;
            }
            p.plain_label(x, y, sep, color);
            x += measure(sep);
            s = &s[sep.len()..];
            continue;
        }
        let (part, tail) = s[sep.len()..].split_once(sep).unwrap();
        p.body.push_str(if bold {
            "<g font-weight=\"bold\">"
        } else {
            "<g font-style=\"italic\">"
        });
        p.plain_label(x, y, part, color);
        p.body.push_str("</g>");
        x += measure(part);
        s = tail;
    }
    partial
}
fn relation(s: &str) -> Result<(&str, &str, &str), String> {
    let (src, body, reverse) = if let Some((a, b)) = s.split_once(" <- ") {
        (a, b, true)
    } else if let Some((a, b)) = s.split_once(" - ") {
        (a, b, false)
    } else {
        return Err(BAD.into());
    };
    let (kind, dst) = body
        .split_once(if reverse { " - " } else { " -> " })
        .ok_or(BAD)?;
    if !matches!(
        kind.trim().to_ascii_lowercase().as_str(),
        "contains" | "copies" | "derives" | "satisfies" | "verifies" | "refines" | "traces"
    ) {
        return Err(BAD.into());
    }
    let (from, to) = if reverse { (dst, src) } else { (src, dst) };
    Ok((unquote(from)?, unquote(to)?, kind.trim()))
}
pub(super) fn draw(_: &str, lines: &[&str]) -> ResultSvg {
    let mut ids = HashMap::new();
    let mut cards = vec![];
    let mut styles = HashMap::new();
    let mut classes = HashMap::new();
    let mut assignments = HashMap::new();
    let mut links = vec![];
    let mut current: Option<Card> = None;
    let mut direction = "TB";
    let mut partial = false;
    let mut title = "";
    for line in lines {
        let s = line.trim().trim_end_matches(';').trim();
        if s == "}" {
            let card = current.take().ok_or(BAD)?;
            if ids.insert(card.name, cards.len()).is_some() {
                return Err("중복된 요구사항 이름입니다.".into());
            }
            cards.push(card);
            continue;
        }
        if let Some(card) = &mut current {
            let (key, value) = s.split_once(':').ok_or(BAD)?;
            let key = key.trim();
            let value = unquote(value)?;
            if card.fields.iter().any(|(k, _)| k.eq_ignore_ascii_case(key)) {
                return Err("요구사항 속성을 중복 선언했습니다.".into());
            }
            let element = card.kind.eq_ignore_ascii_case("element");
            match (element, key.to_ascii_lowercase().as_str()) {
                (false, "id" | "text") | (true, "type" | "docref") => {}
                (false, "risk") => {
                    if !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "high" | "medium" | "low"
                    ) {
                        return Err("risk 값은 high, medium, low를 사용하세요.".into());
                    }
                }
                (false, "verifymethod") => {
                    if !matches!(
                        value.to_ascii_lowercase().as_str(),
                        "test" | "analysis" | "demonstration" | "inspection"
                    ) {
                        return Err("검증 방식을 확인하세요.".into());
                    }
                }
                _ => partial = true,
            }
            card.fields.push((key, value));
            continue;
        }
        if let Some(decl) = s.strip_suffix('{') {
            let (kind, name) = decl.trim().split_once(char::is_whitespace).ok_or(BAD)?;
            if !matches!(
                kind.to_ascii_lowercase().as_str(),
                "requirement"
                    | "functionalrequirement"
                    | "performancerequirement"
                    | "interfacerequirement"
                    | "physicalrequirement"
                    | "designconstraint"
                    | "element"
            ) {
                return Err(BAD.into());
            }
            let (name, class) = name.split_once(":::").unwrap_or((name, ""));
            current = Some(Card {
                name: unquote(name)?,
                kind,
                fields: vec![],
                class: class.trim(),
            });
        } else if let Some(t) = s.strip_prefix("title ") {
            title = t;
        } else if let Some(d) = s.strip_prefix("direction ") {
            direction = d.trim();
            if !matches!(direction, "LR" | "RL" | "TB" | "BT") {
                return Err(BAD.into());
            }
        } else if let Some((cmd, rest)) = s.split_once(char::is_whitespace)
            && matches!(cmd, "class" | "classDef" | "style")
        {
            let (names, arg) = rest.trim().split_once(char::is_whitespace).ok_or(BAD)?;
            for name in names.split(',') {
                let key = unquote(name)?;
                match cmd {
                    "class" => {
                        assignments.insert(key, arg.trim());
                    }
                    "classDef" => {
                        classes.insert(key, arg.trim());
                    }
                    _ => {
                        styles.insert(key, arg.trim());
                    }
                }
            }
        } else if s.contains("->") || s.contains("<-") {
            links.push(relation(s)?);
        } else {
            partial = true;
        }
    }
    if current.is_some() || cards.is_empty() {
        return Err(BAD.into());
    }
    partial |= assignments
        .keys()
        .chain(styles.keys())
        .any(|k| !ids.contains_key(k));
    let mut next = vec![vec![]; cards.len()];
    let mut incoming = vec![0; cards.len()];
    for &(from, to, _) in &links {
        let a = *ids.get(from).ok_or("출발 요소가 선언되지 않았습니다.")?;
        let b = *ids.get(to).ok_or("도착 요소가 선언되지 않았습니다.")?;
        next[a].push(b);
        incoming[b] += 1;
    }
    let mut levels = vec![0; cards.len()];
    let mut queue: VecDeque<_> = (0..cards.len()).filter(|&i| incoming[i] == 0).collect();
    while let Some(i) = queue.pop_front() {
        for &j in &next[i] {
            levels[j] = levels[j].max(levels[i] + 1);
            incoming[j] -= 1;
            if incoming[j] == 0 {
                queue.push_back(j);
            }
        }
    }
    if incoming.iter().any(|&n| n > 0) {
        partial = true;
        for (i, level) in levels.iter_mut().enumerate() {
            *level = i;
        }
    }
    let w = cards
        .iter()
        .map(|c| {
            measure(c.name).max(measure(c.kind) + 38).max(
                c.fields
                    .iter()
                    .map(|(k, v)| measure(k) + measure(v) + 22)
                    .max()
                    .unwrap_or(0),
            ) + 40
        })
        .max()
        .unwrap()
        .max(228);
    let h = cards.iter().map(|c| c.fields.len() as i32).max().unwrap() * 25 + 82;
    let reverse = matches!(direction, "RL" | "BT");
    let horizontal = matches!(direction, "RL" | "LR");
    let max = levels.iter().copied().max().unwrap();
    let mut counts = vec![0; max + 1];
    let mut points = vec![];
    let mut p = Page::default();
    p.label(26, 27, title, INK);
    for level in levels {
        let rank = if reverse { max - level } else { level };
        let side = counts[level];
        counts[level] += 1;
        let (col, row) = if horizontal {
            (rank, side)
        } else {
            (side, rank)
        };
        if (col + 1) * (w as usize + 160) > 99000 || (row + 1) * (h as usize + 105) > 118000 {
            return Err("요구사항 도식이 너무 큽니다.".into());
        }
        points.push((
            28 + col as i32 * (w + if horizontal { 160 } else { 60 }),
            if title.is_empty() { 24 } else { 51 }
                + row as i32 * (h + if horizontal { 52 } else { 105 }),
        ));
    }
    for &(from, to, kind) in &links {
        let (x, y) = points[ids[from]];
        let (u, v) = points[ids[to]];
        let (a, b, c, d) = if horizontal {
            (
                x + if reverse { 0 } else { w },
                y + h / 2,
                u + if reverse { w } else { 0 },
                v + h / 2,
            )
        } else {
            (
                x + w / 2,
                y + if reverse { 0 } else { h },
                u + w / 2,
                v + if reverse { h } else { 0 },
            )
        };
        let (mx, my) = ((a + c) / 2, (b + d) / 2);
        let path = if horizontal {
            format!("M{a} {b}H{mx}V{d}H{c}")
        } else {
            format!("M{a} {b}V{my}H{c}V{d}")
        };
        let contains = kind.eq_ignore_ascii_case("contains");
        let dash = if contains { "none" } else { "6 4" };
        write!(p.body,r#"<path d="{path}" stroke="{INK}" fill="none" stroke-dasharray="{dash}" stroke-width="2"/>"#).unwrap();
        if contains {
            let x = a + if horizontal { (c - a).signum() * 8 } else { 0 };
            let y = b + if horizontal { 0 } else { (d - b).signum() * 8 };
            p.circle(x, y, 7, INK);
            p.line(x - 6, y, x + 6, y, INK);
            p.line(x, y - 6, x, y + 6, INK);
        } else {
            let (dx, dy) = if horizontal {
                ((a - c).signum() * 10, 0)
            } else {
                (0, (b - d).signum() * 10)
            };
            p.line(c, d, c + dx - dy / 2, d + dy + dx / 2, INK);
            p.line(c, d, c + dx + dy / 2, d + dy - dx / 2, INK);
        }
        let width = measure(kind) + 20;
        p.rect(mx - width / 2, my - 14, width, 28, "white", "#aec9db");
        p.label(mx - width / 2 + 10, my + 5, kind, INK);
    }
    for (card, (x, y)) in cards.iter().zip(points) {
        let mut style = Style::default();
        let class = assignments.get(card.name).copied().unwrap_or(card.class);
        if !class.is_empty() {
            if let Some(raw) = classes.get(class) {
                partial |= style.apply(raw);
            } else {
                partial = true;
            }
        }
        if let Some(raw) = styles.get(card.name) {
            partial |= style.apply(raw);
        }
        let fill = style
            .fill
            .unwrap_or(if card.kind.eq_ignore_ascii_case("element") {
                "#e6f4f2"
            } else {
                "#f4f8ff"
            });
        let stroke = style.stroke.unwrap_or("#5586ab");
        let color = style.ink.unwrap_or(INK);
        write!(
            p.body,
            r#"<g data-requirement="{}" font-weight="{}" stroke-width="{}">"#,
            escape(card.name),
            style.weight.unwrap_or(500),
            style.thickness.unwrap_or(2)
        )
        .unwrap();
        p.rect(x, y, w, h, fill, stroke);
        let tag = format!("«{}»", card.kind);
        p.label(x + (w - measure(&tag)) / 2, y + 23, &tag, color);
        partial |= markdown(
            &mut p,
            x + (w - measure(card.name)) / 2,
            y + 47,
            card.name,
            color,
        );
        p.line(x, y + 61, x + w, y + 61, stroke);
        for (j, (key, value)) in card.fields.iter().enumerate() {
            let yy = y + 85 + j as i32 * 25;
            if value.contains('*') || value.contains("__") {
                p.label(x + 15, yy, &format!("{key}: "), color);
                partial |= markdown(&mut p, x + measure(key) + 34, yy, value, color);
            } else {
                p.label(x + 15, yy, &format!("{key}: {value}"), color);
            }
        }
        p.body.push_str("</g>");
    }
    p.finish(if partial {
        "요구사항 속성·서식 중 미지원 항목 또는 순환 관계를 단순화했습니다."
    } else {
        ""
    })
}
