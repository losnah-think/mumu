//! SALT form controls. Account for expanded drop-downs before drawing the next row.
use super::*;
const INK: &str = "#213954";
const BORDER: &str = "#94acbf";
const BAD: &str = "SALT 양식과 구분자를 확인하세요.";
fn choices(v: &str) -> impl Iterator<Item = &str> {
    v.split('^').map(str::trim).filter(|s| !s.is_empty())
}

fn control(p: &mut Page, x: i32, y: i32, w: i32, v: &str, partial: &mut bool) {
    if v == "." || v.is_empty() {
        return;
    }
    let mut ink = INK;
    let mut label = v;
    let mut left = x + 8;
    match v {
        _ if ["()", "(X)", "(x)", "( )", "[]", "[X]", "[x]", "[ ]"]
            .iter()
            .any(|m| v.starts_with(m)) =>
        {
            let radio = v.starts_with('(');
            let (mark, title) = v.split_once(if radio { ')' } else { ']' }).unwrap();
            let active = mark.ends_with(['X', 'x']);
            write!(
                p.body,
                r#"<g data-control="{}" data-checked="{active}">"#,
                if radio { "radio" } else { "checkbox" }
            )
            .unwrap();
            if radio {
                p.circle(x + 16, y + 15, 8, PALETTE[0]);
                if active {
                    write!(
                        p.body,
                        r#"<circle cx="{}" cy="{}" r="4" fill="{}"/>"#,
                        x + 16,
                        y + 15,
                        PALETTE[0]
                    )
                    .unwrap();
                }
            } else {
                write!(p.body,r#"<rect x="{}" y="{}" width="16" height="16" fill="white" stroke="{BORDER}"/>"#,x+8,y+7).unwrap();
                if active {
                    p.line(x + 10, y + 14, x + 15, y + 20, PALETTE[0]);
                    p.line(x + 15, y + 20, x + 22, y + 10, PALETTE[0]);
                }
            }
            p.labels += 1;
            p.body.push_str("</g>");
            label = title;
            left += 24;
        }
        _ if v.starts_with('^') && v.ends_with('^') => {
            for (i, item) in choices(v).enumerate() {
                let yy = y + 30 * i as i32;
                p.rect(
                    x,
                    yy,
                    w,
                    30,
                    if i == 0 { "#f2f8fc" } else { "white" },
                    BORDER,
                );
                if let Some((name, text)) =
                    item.strip_prefix("<color:").and_then(|s| s.split_once('>'))
                    && let Some(color) = paint(name)
                {
                    p.label(left, yy + 20, text.trim_end_matches("</color>"), color);
                } else {
                    *partial |= item.contains('<') && !item.contains("<&");
                    p.label(left, yy + 20, item, INK);
                }
                if i == 0 {
                    p.line(x + w - 22, yy + 12, x + w - 16, yy + 18, INK);
                    p.line(x + w - 16, yy + 18, x + w - 10, yy + 12, INK);
                }
            }
            return;
        }
        _ if v.starts_with('[') && v.ends_with(']') => {
            p.rect(x, y, w, 30, "#deeff7", BORDER);
            label = v[1..v.len() - 1].trim();
            left = x + (w - measure(label)) / 2;
        }
        _ if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') => {
            p.rect(x, y, w, 30, "white", BORDER);
            p.plain_label(left, y + 20, v[1..v.len() - 1].trim_end(), ink);
            return;
        }
        _ if v.starts_with('+') => {
            label = v.trim_start_matches('+');
            let levels = (v.len() - label.len()) as i32;
            left += levels * 16;
            p.line(left - 13, y - 6, left - 13, y + 15, BORDER);
            p.line(left - 13, y + 15, left - 3, y + 15, BORDER);
        }
        _ => {
            *partial |= v.starts_with(['[', '^', '"', '(']);
        }
    }
    if let Some((c, tail)) = label
        .trim()
        .strip_prefix("<color:")
        .and_then(|s| s.split_once('>'))
        && let Some(color) = paint(c)
    {
        ink = color;
        label = tail.trim_end_matches("</color>");
    }
    *partial |= label.contains(['{', '}']) || label.starts_with("<<");
    if [
        "<b>", "**", "//", "<i>", "<color:", "<size:", "__", "~~", "<back:",
    ]
    .iter()
    .any(|m| label.contains(m))
    {
        match markup::rich(p, left, y + 20, label, false) {
            Ok(incomplete) => *partial |= incomplete,
            Err(_) => {
                *partial = true;
                p.label(left, y + 20, label, ink);
            }
        }
    } else {
        p.label(left, y + 20, label, ink);
    }
}
pub(super) fn draw(_: &str, lines: &[&str]) -> ResultSvg {
    let mut partial = false;
    let mut bg = "white";
    let mut rows = vec![];
    let mut box_type = "";
    let mut heading = "";
    let mut depth = 0;
    let mut styling = false;
    let mut skip_style = false;
    let mut tree = false;
    let mut seen = false;
    let mut above = Vec::new();
    let mut below = Vec::new();
    let mut scale = 1.;
    let mut legend = false;
    let mut font_family = "sans-serif";
    let mut font_size = 14;
    let mut font_style = "normal";
    for line in lines {
        let s = line.trim();
        if s.starts_with('\'') || s == "salt" {
            continue;
        }
        if s == "<style>" {
            styling = true;
            continue;
        }
        if s == "</style>" {
            styling = false;
            continue;
        }
        if s == "@startsalt" {
            partial = true;
            continue;
        }
        if styling {
            if let Some(scope) = s.strip_suffix('{') {
                skip_style = scope.trim() != "saltDiagram";
                partial |= skip_style;
                continue;
            }
            if s == "}" {
                skip_style = false;
                continue;
            }
            if skip_style {
                continue;
            }
        }
        if s == "legend" {
            legend = true;
            continue;
        }
        if matches!(s, "end legend" | "endlegend") {
            legend = false;
            continue;
        }
        if legend {
            below.push(s);
            continue;
        }
        if let Some((prefix, text)) = s.split_once(' ') {
            match prefix {
                "title" | "header" => {
                    above.push(text);
                    continue;
                }
                "caption" | "footer" => {
                    below.push(text);
                    continue;
                }
                "scale" => {
                    scale = text.trim().parse::<f64>().map_err(|_| BAD)?;
                    continue;
                }
                _ => {}
            }
        }
        if styling || s.starts_with("skinparam ") {
            if matches!(s, "saltDiagram {" | "}") {
                continue;
            }
            let (property, value) = s
                .trim_start_matches("skinparam ")
                .split_once(char::is_whitespace)
                .unwrap_or((s, ""));
            let value = value.trim();
            match property.to_ascii_lowercase().as_str() {
                "backgroundcolor" if paint(value).is_some() => bg = value,
                "dpi" => scale = value.parse::<f64>().map_err(|_| BAD)? / 96.,
                "defaultfontname" | "fontname"
                    if matches!(
                        value.to_ascii_lowercase().as_str(),
                        "monospaced" | "monospace"
                    ) =>
                {
                    font_family = "monospace"
                }
                "fontsize" => {
                    font_size = value.parse::<i32>().map_err(|_| BAD)?;
                    if !(8..=20).contains(&font_size) {
                        return Err(BAD.into());
                    }
                }
                "fontstyle" if value.eq_ignore_ascii_case("italic") => font_style = "italic",
                _ => partial = true,
            }
            continue;
        }
        if ["skinparam ", "!", "scale "]
            .iter()
            .any(|m| s.starts_with(m))
        {
            partial = true;
            continue;
        }
        if let Some(kind) = s.strip_prefix('{') {
            depth += 1;
            if kind.starts_with('T') {
                tree = true;
                partial |= kind != "T";
            } else if !seen {
                if let Some(name) = kind.strip_prefix('^') {
                    heading = name.trim_matches('"');
                    box_type = "+";
                } else {
                    box_type = kind;
                }
                partial |= !matches!(box_type, "" | "+" | "#" | "SI" | "S-" | "S");
            } else {
                partial = true;
            }
            seen = true;
            if !kind.contains(['|', '}']) && !kind.contains(' ') || kind.starts_with("^\"") {
                continue;
            }
            partial = true;
        }
        if s == "}" {
            depth -= 1;
            continue;
        }
        partial |= depth <= 0;
        let s = if depth > 0
            && let Some(content) = s.strip_suffix('}')
        {
            depth -= 1;
            content.trim_end()
        } else {
            s
        };
        rows.push(s.split('|').map(str::trim).collect::<Vec<_>>());
    }
    if rows.is_empty() {
        return Err(BAD.into());
    }
    partial |= depth != 0 || !seen;
    if styling || legend || !(0.01..=100.).contains(&scale) {
        return Err(BAD.into());
    }
    let mut widths = vec![68; rows.iter().map(Vec::len).max().unwrap()];
    let mut heights = vec![];
    for row in &rows {
        let mut h = 40;
        for (col, w) in row.iter().zip(&mut widths) {
            let max = if col.starts_with('^') {
                h = h.max(10 + 30 * choices(col).count() as i32);
                choices(col).map(measure).max().unwrap_or(0)
            } else {
                measure(col) + (col.len() - col.trim_start_matches('+').len()) as i32 * 8
            };
            *w = (*w).max(52 + max);
        }
        heights.push(h);
    }
    let mut p = Page::default();
    let width = widths.iter().sum::<i32>().max(measure(heading) + 38);
    let height = heights.iter().sum::<i32>();
    write!(p.body,r#"<g transform="scale({scale})" font-family="{font_family}" font-size="{font_size}" font-style="{font_style}">"#).unwrap();
    for (i, line) in above.iter().enumerate() {
        p.label(20, 27 + i as i32 * 26, line, INK);
    }
    let top = if heading.is_empty() { 20 } else { 35 } + above.len() as i32 * 26;
    let vertical = matches!(box_type, "SI" | "S");
    let horizontal = matches!(box_type, "S-" | "S");
    p.rect(
        20,
        top,
        width + if vertical { 16 } else { 0 },
        height + if horizontal { 16 } else { 0 },
        bg,
        if box_type.is_empty() { bg } else { BORDER },
    );
    if vertical {
        p.rect(width + 22, top + 3, 11, height - 6, "#edf2f8", BORDER);
        p.rect(width + 22, top + 6, 11, height / 3, BORDER, BORDER);
    }
    if horizontal {
        p.rect(23, top + height + 2, width - 6, 11, "#edf2f8", BORDER);
        p.rect(26, top + height + 2, width / 3, 11, BORDER, BORDER);
    }
    if !heading.is_empty() {
        p.rect(27, top - 13, measure(heading) + 15, 22, bg, bg);
        p.label(34, top + 4, heading, INK);
    }
    let mut y = top;
    for (row, h) in rows.iter().zip(heights) {
        let mut x = 20;
        if row.len() == 1 && matches!(row[0], ".." | "--" | "==" | "~~") {
            let dash = match row[0] {
                ".." => "2 5",
                "~~" => "7 4",
                _ => "none",
            };
            write!(p.body,r#"<path d="M25 {}h{}" stroke="{BORDER}" stroke-width="2" stroke-dasharray="{dash}"/>"#,y+18,width-10).unwrap();
            if row[0] == "==" {
                p.line(25, y + 22, width + 15, y + 22, BORDER);
            }
        } else {
            let mut i = 0;
            while i < row.len() {
                let mut j = i + 1;
                while row.get(j) == Some(&"*") {
                    j += 1;
                }
                let w = widths[i..j].iter().sum::<i32>();
                if box_type == "#" {
                    write!(p.body,r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="none" stroke="{BORDER}"/>"#).unwrap();
                }
                partial |= row[i].starts_with('+') && !tree;
                control(&mut p, x + 5, y + 5, w - 10, row[i], &mut partial);
                x += w;
                i = j;
            }
        }
        y += h;
    }
    for line in below {
        p.label(20, p.height + 25, line, INK);
    }
    p.body.push_str("</g>");
    p.height = (p.height as f64 * scale).ceil() as i32;
    p.width = (p.width as f64 * scale).ceil() as i32;
    p.finish(if partial {
        "중첩 프레임, 추가 서식 또는 알 수 없는 SALT 옵션은 일부만 표시했습니다."
    } else {
        ""
    })
}
