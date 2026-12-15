use super::*;
const INK: &str = "#223b53";
const BAD: &str = "보드 항목과 참조를 확인하세요.";
struct Frame<'a> {
    id: &'a str,
    lane: usize,
    label: &'a str,
    fields: Vec<&'a str>,
    parents: Vec<&'a str>,
}
fn events(lines: &[&str]) -> ResultSvg {
    let mut definitions = HashMap::new();
    let mut frames: Vec<Frame> = vec![];
    let mut entries = lines.iter().map(|s| s.trim());
    let mut ids = HashMap::new();
    let mut partial = false;
    while let Some(line) = entries.next() {
        if let Some(name) = line.strip_prefix("data ") {
            let key = name.strip_suffix('{').ok_or(BAD)?.trim();
            let mut fields = vec![];
            loop {
                let field = entries.next().ok_or(BAD)?;
                if field == "}" {
                    break;
                }
                fields.push(field);
            }
            if definitions.insert(key, fields).is_some() {
                return Err(BAD.into());
            }
            continue;
        }
        let mut parts = line.split("->>").map(str::trim);
        let row = parts.next().unwrap();
        let mut parents: Vec<_> = parts.collect();
        let (prefix, tail) = row.find(['{', '[']).map_or((row, ""), |i| row.split_at(i));
        let mut words = prefix.split_whitespace();
        let reset = match words.next() {
            Some("rf" | "resetframe") => true,
            Some("tf" | "timeframe") => false,
            _ => {
                partial = true;
                continue;
            }
        };
        let id = words.next().ok_or(BAD)?;
        if ids.insert(id, frames.len()).is_some() {
            return Err(BAD.into());
        }
        if !reset
            && parents.is_empty()
            && let Some(last) = frames.last()
        {
            parents.push(last.id);
        }
        let lane = match words.next() {
            Some("ui" | "processor" | "pcr") => 0,
            Some("cmd" | "command") => 1,
            Some("rmo" | "readmodel") => 2,
            Some("evt" | "event") => 3,
            _ => return Err(BAD.into()),
        };
        let label = words.next().ok_or(BAD)?;
        partial |= words.next().is_some();
        let fields = if tail.is_empty() {
            vec![]
        } else if let Some(item) = tail.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
            item.split(',').map(str::trim).collect()
        } else {
            vec![tail]
        };
        frames.push(Frame {
            id,
            lane,
            label,
            fields,
            parents,
        });
    }
    let mut width = 170;
    let mut height = 78;
    for frame in &mut frames {
        if let [key] = frame.fields.as_slice()
            && let Some(name) = key.strip_prefix("[[").and_then(|s| s.strip_suffix("]]"))
        {
            frame.fields = definitions.get(name).ok_or(BAD)?.clone();
        }
        partial |= frame.fields.iter().any(|f| !f.contains(':'));
        width = width.max(measure(frame.label) + 32);
        for line in &frame.fields {
            width = width.max(measure(line) + 32);
        }
        height = height.max(75 + frame.fields.len() as i32 * 23);
    }
    if frames.is_empty() || (width as usize + 48) * frames.len() > 99000 {
        return Err(BAD.into());
    }
    let mut p = Page::default();
    for (i, lane) in ["UI / Processor", "Command", "Read model", "Event"]
        .iter()
        .enumerate()
    {
        let y = 56 + height * i as i32;
        p.rect(
            15,
            y,
            140 + (width + 48) * frames.len() as i32,
            height - 3,
            "#f2f6fa",
            "#d9e3ec",
        );
        p.label(25, y + 36, lane, INK);
    }
    let at = |i: usize| {
        (
            160 + i as i32 * (width + 48),
            64 + frames[i].lane as i32 * height,
        )
    };
    for (i, f) in frames.iter().enumerate() {
        let (x, y) = at(i);
        let ink = PALETTE[[3, 1, 0, 2][f.lane]];
        for parent in &f.parents {
            let j = *ids.get(parent).ok_or(BAD)?;
            if j >= i {
                return Err(BAD.into());
            }
            let (u, v) = at(j);
            maps::arrow(&mut p, (u + width, v + 24), (x, y + 24), ink, false);
        }
        p.label(x, 37, f.id, INK);
        p.rect(x, y, width, height - 22, "white", ink);
        p.label(x + 12, y + 25, f.label, ink);
        for (j, line) in f.fields.iter().enumerate() {
            p.label(x + 12, y + 50 + j as i32 * 23, line, INK);
        }
    }
    p.finish(if partial {
        "일부 이벤트 항목의 필드나 문법을 해석하지 못했습니다."
    } else {
        ""
    })
}
pub(super) fn draw(kind: &str, lines: &[&str]) -> ResultSvg {
    if kind == "eventmodeling" {
        return events(lines);
    }
    let cynefin = kind == "cynefin";
    let mut p = Page::default();
    let mut groups: Vec<(&str, Vec<String>)> = vec![];
    let mut title = "";
    let mut partial = false;
    let mut indent = None;
    let mut arrows = vec![];
    let mut width = 196;
    for raw in lines {
        let s = raw.trim();
        if let Some(t) = s.strip_prefix("title ") {
            title = t;
            continue;
        }
        if cynefin && let Some((a, b)) = s.split_once("-->") {
            let (target, caption) = b.split_once(':').unwrap_or((b, ""));
            arrows.push((a.trim(), target.trim(), caption.trim().trim_matches('"')));
            continue;
        }
        let spaces = raw.len() - raw.trim_start().len();
        let is_header = if cynefin {
            matches!(
                s,
                "complex" | "complicated" | "chaotic" | "clear" | "confusion"
            )
        } else {
            spaces <= *indent.get_or_insert(spaces)
        };
        let (base, opts) = s.split_once("@{").unwrap_or((s, ""));
        let mut label = base.trim();
        if let Some((_, v)) = label.split_once('[') {
            label = v.strip_suffix(']').ok_or(BAD)?;
        }
        label = label.trim_matches('"');
        if label.is_empty() {
            return Err(BAD.into());
        }
        width = width.max(measure(label) + 54);
        if is_header {
            groups.push((label, vec![]));
            continue;
        }
        let mut card = label.to_owned();
        if !opts.is_empty() {
            for field in opts.strip_suffix('}').ok_or(BAD)?.split(',') {
                let (key, value) = field.split_once(':').ok_or(BAD)?;
                let value = value.trim().trim_matches(['\'', '"']);
                let prefix = match key.trim() {
                    "ticket" => "#",
                    "priority" => "! ",
                    "assigned" => "@",
                    _ => {
                        partial = true;
                        ""
                    }
                };
                write!(card, "  {prefix}{value}").unwrap();
            }
        }
        width = width.max(measure(&card) + 54);
        groups.last_mut().ok_or(BAD)?.1.push(card);
    }
    let height = 60
        + 52 * groups
            .iter()
            .map(|(_, items)| items.len())
            .max()
            .ok_or(BAD)? as i32;
    if width as usize * groups.len() > 99000 {
        return Err(BAD.into());
    }
    p.label(20, 26, title, INK);
    let mut points = HashMap::new();
    for (i, (header, items)) in groups.iter().enumerate() {
        let (col, row) = match *header {
            "complex" if cynefin => (0, 0),
            "complicated" if cynefin => (2, 0),
            "chaotic" if cynefin => (0, 2),
            "clear" if cynefin => (2, 2),
            "confusion" if cynefin => (1, 1),
            _ => (i as i32 * 2, 0),
        };
        let x = 20 + col * (width + 52) / 2;
        let y = 48
            + row
                * (height
                    + if groups.iter().any(|(k, _)| *k == "confusion") {
                        height + 34
                    } else {
                        52
                    })
                / 2;
        let color = PALETTE[i % 6];
        p.rect(x, y, width, height, "#f3f7fa", "#bccedc");
        p.label(x + 14, y + 27, header, color);
        points.insert(*header, (x, y));
        for (j, t) in items.iter().enumerate() {
            let yy = y + 40 + 52 * j as i32;
            p.rect(x + 9, yy, width - 18, 43, "white", "#c6d6e0");
            p.line(x + 14, yy + 8, x + 14, yy + 35, color);
            p.label(x + 24, yy + 26, t, INK);
        }
    }
    for (i, (a, b, caption)) in arrows.iter().enumerate() {
        let &(x, y) = points.get(a).ok_or(BAD)?;
        let &(u, v) = points.get(b).ok_or(BAD)?;
        let color = PALETTE[i % 6];
        let dx = if u > x {
            width
        } else if u < x {
            0
        } else {
            width / 2
        };
        let dy = if v > y {
            height
        } else if v < y {
            0
        } else {
            height / 2
        };
        maps::arrow(
            &mut p,
            (x + dx, y + dy),
            (u + width - dx, v + height - dy),
            color,
            false,
        );
        p.label(20, p.height + 24, &format!("{a} → {b}  {caption}"), color);
    }
    p.finish(if partial {
        "알 수 없는 카드 속성을 텍스트로 표시했습니다."
    } else {
        ""
    })
}
