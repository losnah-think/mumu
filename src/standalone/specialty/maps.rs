//! Coordinates and set membership come exclusively from the source.
use super::*;

const INK: &str = "#233b51";
const BAD: &str = "지도 좌표 및 집합 선언을 확인하세요.";

pub(super) fn draw(family: &str, lines: &[&str]) -> ResultSvg {
    match family {
        "wardley" => wardley(lines),
        "venn" => venn(lines),
        _ => Err(BAD.into()),
    }
}

fn split(s: &str) -> (&str, &str) {
    let (key, rest) = s
        .trim()
        .split_once(char::is_whitespace)
        .unwrap_or((s.trim(), ""));
    (key, rest.trim())
}

fn name(s: &str) -> &str {
    s.trim().trim_matches('"')
}
fn centered(page: &mut Page, x: i32, y: i32, label: &str, color: &str) {
    page.label((x - measure(label) / 2).max(8), y, label, color)
}
fn number(s: &str) -> Result<f64, String> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| BAD.into())
}

struct Region<'a> {
    keys: Vec<&'a str>,
    labels: Vec<(&'a str, &'a str)>,
}

// For two measured sets solve the circle intersection area for the center distance.
// Degenerate and incomplete measurements fall back to a labelled schematic.
fn proportional(a: f64, b: f64, common: f64) -> Option<[(i32, i32, i32); 2]> {
    if common <= 0. || common >= a.min(b) {
        return None;
    }
    let scale = a.max(b);
    let r = 196. * (a / scale).sqrt();
    let s = 196. * (b / scale).sqrt();
    let goal = std::f64::consts::PI * 196. * 196. * (common / scale);
    let (mut lo, mut hi) = ((r - s).abs(), r + s);
    for _ in 0..48 {
        let d = (lo + hi) / 2.;
        let x = (d * d + r * r - s * s) / (2. * d);
        let area = r * r * (x / r).clamp(-1., 1.).acos()
            + s * s * ((d - x) / s).clamp(-1., 1.).acos()
            - d * (r * r - x * x).max(0.).sqrt();
        if area > goal {
            lo = d;
        } else {
            hi = d;
        }
    }
    if (lo - (r - s).abs()).min(r + s - lo) < 32. {
        return None;
    }
    let left = r.round() as i32 + 32;
    Some([
        (left, 256, r.round() as i32),
        (left + lo.round() as i32, 256, s.round() as i32),
    ])
}
fn venn(lines: &[&str]) -> ResultSvg {
    let mut page = Page::default();
    let mut fills = HashMap::new();
    let mut inks = HashMap::new();
    let mut weights = HashMap::new();
    let mut partial = false;
    let mut numeric = false;
    let mut sets = HashMap::new();
    let mut regions: Vec<Region> = vec![];
    let mut title = "";
    for line in lines {
        let (op, body) = split(line);
        match op {
            "title" => {
                title = name(body);
                continue;
            }
            "style" => {
                let (id, style) = split(body);
                for kv in style.split(',') {
                    if let Some((key, value)) = kv.trim().split_once(':')
                        && let Some(color) = paint(value.trim())
                    {
                        match key.trim() {
                            "fill" => {
                                fills.insert(id, color);
                            }
                            "color" => {
                                inks.insert(id, color);
                            }
                            _ => partial = true,
                        }
                    } else {
                        partial = true;
                    }
                }
                continue;
            }
            "classDef" | "class" | "accTitle:" | "accDescr:" => {
                partial = true;
                continue;
            }
            "set" | "union" | "text" => (),
            _ => return Err(BAD.into()),
        }
        let (spec, value) = if let Some((spec, n)) = body.rsplit_once(':')
            && !n.contains(']')
        {
            numeric = true;
            if number(n)? < 0. {
                return Err(BAD.into());
            }
            (spec, n.trim())
        } else {
            (body, "")
        };
        let (key, label) = if let Some((key, label)) = spec.split_once('[') {
            (key.trim(), name(label.trim().strip_suffix(']').ok_or(BAD)?))
        } else {
            (spec.trim(), name(spec))
        };
        if key.is_empty() || label.is_empty() {
            return Err(BAD.into());
        }
        if op == "text" {
            partial |= !value.is_empty();
            regions.last_mut().ok_or(BAD)?.labels.push((key, label));
            continue;
        }
        let keys: Vec<_> = key.split(',').map(str::trim).collect();
        if op == "set" {
            let index = sets.len();
            if keys.len() != 1 || sets.insert(key, index).is_some() {
                return Err("집합 식별자를 확인하세요.".into());
            }
        } else if keys.len() < 2 {
            return Err("두 개 이상의 집합을 지정하세요.".into());
        }
        let mut labels = vec![(key, label)];
        if !value.is_empty() {
            weights.insert(
                if op == "set" { sets[key] } else { usize::MAX },
                number(value)?,
            );
            labels.push((key, value))
        }
        regions.push(Region { keys, labels });
    }
    let measured = match (
        sets.len(),
        weights.get(&0),
        weights.get(&1),
        weights.get(&usize::MAX),
    ) {
        (2, Some(&a), Some(&b), Some(&c)) => proportional(a, b, c),
        _ => None,
    };
    numeric &= measured.is_none();
    let circles: &[(i32, i32, i32)] = match sets.len() {
        1 => &[(256, 256, 195)],
        2 => measured
            .as_ref()
            .unwrap_or(&[(236, 256, 196), (474, 256, 196)]),
        3 => &[(240, 256, 208), (480, 256, 208), (360, 462, 208)],
        _ => return Err("벤 다이어그램은 1~3개 집합을 그릴 수 있습니다.".into()),
    };
    let mut colors = PALETTE;
    for (id, fill) in fills {
        if let Some(&index) = sets.get(id) {
            colors[index] = fill;
        } else {
            partial = true;
        }
    }
    for (i, &(x, y, r)) in circles.iter().enumerate() {
        page.circle(x, y, r, colors[i]);
    }
    centered(
        &mut page,
        (circles[0].0 + circles[sets.len().min(2) - 1].0) / 2,
        29,
        title,
        INK,
    );
    partial |= inks.keys().any(|k| {
        !regions
            .iter()
            .any(|r| r.labels.iter().any(|(key, _)| key == k))
    });
    let mut used = [false; 8];
    let mut legend = page.height + 48;
    for region in regions {
        let mut mask = 0;
        for key in region.keys {
            let bit = 1 << sets.get(key).ok_or("선언되지 않은 집합입니다.")?;
            if mask & bit != 0 {
                return Err(BAD.into());
            }
            mask |= bit;
        }
        if used[mask] {
            return Err("같은 영역을 두 번 선언할 수 없습니다.".into());
        }
        used[mask] = true;
        let mut max_width = 145;
        let (x, y) = if let Some([(u, _, r), (v, _, s)]) = measured {
            let (left, right) = match mask {
                1 => (u - r, v - s),
                2 => (u + r, v + s),
                _ => (v - s, u + r),
            };
            max_width = right - left - 22;
            ((right + left) / 2, 256)
        } else {
            match (sets.len(), mask) {
                (1, 1) => (256, 256),
                (2, 1) => (165, 256),
                (2, 2) => (544, 256),
                (2, 3) => (355, 256),
                (3, 1) => (160, 221),
                (3, 2) => (560, 221),
                (3, 4) => (360, 551),
                (3, 3) => (360, 171),
                (3, 5) => (230, 405),
                (3, 6) => (490, 405),
                (3, 7) => (360, 321),
                _ => return Err(BAD.into()),
            }
        };
        let ink = if mask.is_power_of_two() {
            colors[mask.trailing_zeros() as usize]
        } else {
            INK
        };
        if region.labels.len() > 5 || region.labels.iter().any(|(_, v)| measure(v) > max_width) {
            let marker = format!("·{mask}·");
            centered(&mut page, x, y, &marker, ink);
            page.label(24, legend, &marker, ink);
            for (id, label) in region.labels {
                let ink = inks.get(id).copied().unwrap_or(ink);
                page.label(70, legend, label, ink);
                legend += 22;
            }
        } else {
            let mut y = y + 5 - (region.labels.len() as i32 - 1) * 11;
            for (id, label) in region.labels {
                let ink = inks.get(id).copied().unwrap_or(ink);
                centered(&mut page, x, y, label, ink);
                y += 22;
            }
        }
    }
    page.finish(match (numeric, partial) {
        (true, true) => {
            "집합의 수치는 면적에 비례하지 않으며 일부 스타일이나 속성은 적용하지 않았습니다."
        }
        (true, false) => "집합의 수치는 면적에 비례하지 않습니다.",
        (false, true) => "일부 집합 스타일이나 속성은 적용하지 않았습니다.",
        _ => "",
    })
}

fn coordinates(s: &str) -> Result<(&str, &str, &str), String> {
    let (key, part) = s.split_once('[').ok_or(BAD)?;
    let (coords, tail) = part.split_once(']').ok_or(BAD)?;
    Ok((name(key), coords, tail.trim()))
}
fn pair(s: &str) -> Result<(f64, f64), String> {
    let (x, y) = s.split_once(',').ok_or(BAD)?;
    Ok((number(x)?, number(y)?))
}
fn fraction(value: f64) -> Result<f64, String> {
    if !(0.0..=1.0).contains(&value) {
        return Err("좌표는 0~1 사이의 값이어야 합니다.".into());
    }
    Ok(value)
}

pub(super) fn arrow(p: &mut Page, from: (i32, i32), to: (i32, i32), ink: &str, dashed: bool) {
    let (x, y) = from;
    let (u, v) = to;
    let angle = f64::from(v - y).atan2(f64::from(u - x));
    let dash = if dashed {
        r#" stroke-dasharray="6 5""#
    } else {
        ""
    };
    write!(
        p.body,
        r#"<path d="M{x} {y} L{u} {v}" fill="none" stroke-width="1.8" stroke="{ink}"{dash}/>"#
    )
    .unwrap();
    let (a, b) = (
        f64::from(u) - 8. * angle.cos(),
        f64::from(v) - 8. * angle.sin(),
    );
    for delta in [-0.46, 0.46] {
        p.line(
            a as i32,
            b as i32,
            (a - 10. * (angle + delta).cos()) as i32,
            (b - 10. * (angle + delta).sin()) as i32,
            ink,
        );
    }
}

fn wardley(lines: &[&str]) -> ResultSvg {
    let mut p = Page::default();
    let mut partial = false;
    let mut points = HashMap::new();
    let mut labels = vec![];
    let mut notes = vec![];
    let mut edges = vec![];
    let mut moves = vec![];
    let mut stages = "Genesis -> Custom -> Product -> Commodity";
    let mut size = (1040, 600);
    let mut title = "";
    let mut pipeline = None;
    let mut pipeline_bounds = vec![];
    let mut legend = None;
    let content = lines
        .iter()
        .map(|row| row.split_once("%%").map_or(*row, |(s, _)| s).trim());
    for s in content.clone() {
        if let Some(rest) = s.strip_prefix("size ") {
            let (w, h) = pair(coordinates(rest)?.1)?;
            if !(160.0..=100000.0).contains(&w) || !(160.0..=100000.0).contains(&h) {
                return Err(BAD.into());
            }
            size = (w as i32, h as i32)
        }
    }
    let right = size.0 - 52;
    let bottom = size.1 - 83;
    let x = |e: f64| 88 + ((right - 88) as f64 * e).round() as i32;
    let y = |v: f64| bottom - ((bottom - 71) as f64 * v).round() as i32;
    let pos = |s: &str| -> Result<(i32, i32), String> {
        let (v, e) = pair(s)?;
        Ok((x(fraction(e)?), y(fraction(v)?)))
    };
    let annotation_pos = |s: &str| -> Result<(i32, i32), String> {
        let (a, b) = pair(s)?;
        Ok((x(fraction(a)?), y(fraction(b)?)))
    };
    for s in content {
        let (op, body) = split(s);
        match op {
            "title" => title = name(body),
            "size" => (),
            "evolution" => stages = body,
            "pipeline" => {
                let key = name(body.strip_suffix('{').ok_or(BAD)?);
                let (_, cy) = *points
                    .get(key)
                    .ok_or("파이프라인 항목을 먼저 선언하세요.")?;
                pipeline = Some((cy + 40, right, 88));
            }
            "}" => pipeline_bounds.push(pipeline.take().ok_or(BAD)?),
            "anchor" | "component" => {
                let (key, coords, opts) = coordinates(body)?;
                let location = if let Some((cy, left, right)) = &mut pipeline {
                    let cx = x(fraction(number(coords)?)?);
                    *left = (*left).min(cx);
                    *right = (*right).max(cx);
                    (cx, *cy)
                } else {
                    pos(coords)?
                };
                if key.is_empty() || points.insert(key, location).is_some() {
                    return Err(BAD.into());
                }
                labels.push((key, location, op == "anchor", opts));
            }
            "evolve" => {
                let (key, next) = body.rsplit_once(char::is_whitespace).ok_or(BAD)?;
                moves.push((name(key), x(fraction(number(next)?)?)))
            }
            "annotations" => legend = Some(annotation_pos(coordinates(body)?.1)?),
            "annotation" | "note" | "accelerator" | "deaccelerator" => {
                let (key, coords, tail) = coordinates(body)?;
                let label = if op == "annotation" { name(tail) } else { key };
                if label.is_empty() {
                    return Err(BAD.into());
                }
                let location = if op == "annotation" {
                    key.trim_end_matches(',')
                        .parse::<usize>()
                        .map_err(|_| BAD)?;
                    annotation_pos(coords)?
                } else {
                    partial |= !tail.is_empty();
                    pos(coords)?
                };
                notes.push((op, key.trim_end_matches(','), location, label));
            }
            _ => {
                let (from, tail, mode, caption) = if let Some((a, b)) = s.split_once("->") {
                    (a, b, "->", "")
                } else if let Some((a, b)) = s.split_once("+<>") {
                    (a, b, "+<>", "")
                } else if let Some((a, b)) = s.split_once("+>") {
                    (a, b, "+>", "")
                } else if let Some((a, b)) = s.split_once("+'") {
                    let (label, to) = b.split_once("'>").ok_or(BAD)?;
                    (a, to, "+>", label)
                } else {
                    return Err(BAD.into());
                };
                edges.push((name(from), name(tail), mode, caption));
            }
        }
    }
    if pipeline.is_some() || points.is_empty() && title.is_empty() {
        return Err(BAD.into());
    }
    p.bound(size.0 - 22, size.1 - 22);
    centered(&mut p, size.0 / 2, 30, title, INK);
    let mut prior = 0.;
    let stage_count = stages.split("->").count();
    for (i, s) in stages.split("->").enumerate() {
        let (label, stop) = if let Some((key, v)) = s.split_once('@') {
            (key.trim(), fraction(number(v)?)?)
        } else {
            (s.trim(), (i + 1) as f64 / stage_count as f64)
        };
        if stop <= prior || label.is_empty() {
            return Err(BAD.into());
        }
        let a = x(prior);
        let b = x(stop);
        p.rect(
            a,
            71,
            b - a,
            bottom - 71,
            if i % 2 == 0 { "#f3f7fa" } else { "#fdfefe" },
            "#d4dee9",
        );
        let (main, detail) = label.split_once('/').unwrap_or((label, ""));
        centered(&mut p, (a + b) / 2, bottom + 21, main.trim(), INK);
        centered(&mut p, (a + b) / 2, bottom + 41, detail.trim(), INK);
        prior = stop;
    }
    p.line(88, 71, 88, bottom, INK);
    p.line(88, bottom, right, bottom, INK);
    p.label(12, 64, "Visible", INK);
    p.label(12, bottom, "Hidden", INK);
    centered(&mut p, (88 + right) / 2, bottom + 65, "Evolution →", INK);
    for (cy, a, b) in pipeline_bounds {
        if b < a {
            return Err(BAD.into());
        }
        p.rect(a - 16, cy - 20, b - a + 32, 41, "#f1f9f8", PALETTE[0]);
    }
    let get = |key: &str| {
        points
            .get(key)
            .copied()
            .ok_or("연결 대상의 이름을 확인하세요.")
    };
    for (a, b, mode, caption) in edges {
        let from = get(a)?;
        let to = get(b)?;
        let ink = if mode == "->" { "#7890a4" } else { PALETTE[1] };
        arrow(&mut p, from, to, ink, false);
        if mode == "+<>" {
            arrow(&mut p, to, from, ink, false)
        }
        centered(
            &mut p,
            (from.0 + to.0) / 2,
            (from.1 + to.1) / 2 - 6,
            caption,
            ink,
        );
    }
    for (key, x) in moves {
        let from = get(key)?;
        arrow(&mut p, from, (x, from.1), PALETTE[4], true);
        p.circle(x, from.1, 5, PALETTE[4]);
    }
    for (key, (cx, cy), anchor, opts) in labels {
        let mut offset = if cx + measure(key) + 18 > right {
            (-measure(key) - 12, -8)
        } else {
            (12, -8)
        };
        let mut flags = opts.to_owned();
        if let Some((before, option)) = opts.split_once("label") {
            let (key, coords, after) = coordinates(option)?;
            partial |= !key.is_empty();
            flags = format!("{before} {after}");
            let (dx, dy) = pair(coords)?;
            if dx.abs() > 100000. || dy.abs() > 100000. {
                return Err(BAD.into());
            }
            offset = (dx as i32, dy as i32);
        }
        let ink = if anchor {
            INK
        } else if opts.contains("(buy)") {
            PALETTE[1]
        } else if opts.contains("(outsource)") {
            PALETTE[2]
        } else if opts.contains("(market)") {
            PALETTE[3]
        } else {
            PALETTE[0]
        };
        let mut shape = "component";
        for flag in flags.split_whitespace() {
            match flag {
                "(inertia)" => continue,
                "(build)" | "(buy)" | "(outsource)" | "(market)"
                    if shape == "component" && !anchor =>
                {
                    shape = flag.trim_matches(['(', ')'])
                }
                _ => partial = true,
            }
        }
        if anchor {
            shape = "anchor";
        }
        write!(p.body,r#"<g data-source-type="{shape}" transform="translate({cx} {cy})" fill="white" stroke="{ink}" stroke-width="2">"#).unwrap();
        p.body.push_str(match shape {
            "build" => r#"<path d="M0 -9L9 7H-9Z"/>"#,
            "buy" => r#"<path d="M0 -9L9 0L0 9L-9 0Z"/>"#,
            "outsource" => r#"<rect x="-7" y="-7" width="14" height="14"/>"#,
            "market" => r#"<circle r="8"/><path d="M-8 0H8M0 -8V8"/>"#,
            "anchor" => r#"<circle r="10"/><circle r="4"/>"#,
            _ => r#"<circle r="7"/>"#,
        });
        p.body.push_str("</g>");
        if opts.contains("(inertia)") {
            p.line(cx + 11, cy - 8, cx + 11, cy + 8, PALETTE[4])
        }
        p.label((cx + offset.0).max(6), (cy + offset.1).max(16), key, ink);
    }
    let mut listing = legend.unwrap_or((90, size.1 + 22));
    for (op, code, (px, py), label) in notes {
        if op == "annotation" {
            p.circle(px, py, 12, PALETTE[2]);
            centered(&mut p, px, py + 5, code, INK);
            p.label(listing.0, listing.1, code, PALETTE[2]);
            p.label(listing.0 + 26, listing.1, label, INK);
            listing.1 += 23;
        } else {
            let ink = match op {
                "accelerator" => PALETTE[0],
                "deaccelerator" => PALETTE[4],
                _ => PALETTE[2],
            };
            if op != "note" {
                let direction = if op == "accelerator" { 1 } else { -1 };
                arrow(&mut p, (px, py), (px + 48 * direction, py), ink, true)
            }
            centered(&mut p, px, py - 8, label, ink)
        }
    }
    p.finish(if partial {
        "알 수 없는 공급 유형이나 주석의 옵션은 적용하지 않았습니다."
    } else {
        ""
    })
}
