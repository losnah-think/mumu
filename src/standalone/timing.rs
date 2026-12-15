//! Timing diagrams use a shared numeric time axis. Each signal has a separate
//! state scale; an analog trace interpolates samples, a digital one holds them.
use super::{Output, charts::ink, escape};
#[derive(Default, Clone)]
struct Style<'a> {
    fill: Option<&'a str>,
    line: Option<&'a str>,
    font: Option<&'a str>,
    thickness: Option<f64>,
    dash: Option<String>,
    size: Option<i32>,
    font_style: &'a str,
    align: &'a str,
    margin: i32,
    padding: i32,
}
impl<'a> Style<'a> {
    fn set(&mut self, row: &'a str) -> bool {
        let Some((key, v)) = row.split_once(char::is_whitespace) else {
            return false;
        };
        let v = v.trim();
        let px = v.parse::<i32>().ok().filter(|x| (1..=256).contains(x));
        match key.to_ascii_lowercase().as_str() {
            "linecolor" if ink(v).is_some() => self.line = ink(v),
            "backgroundcolor" if ink(v).is_some() => self.fill = ink(v),
            "fontcolor" if ink(v).is_some() => self.font = ink(v),
            "fontsize" if px.is_some() => self.size = px,
            "margin" if px.is_some() => self.margin = px.unwrap(),
            "padding" if px.is_some() => self.padding = px.unwrap(),
            "fontstyle" if matches!(v, "normal" | "italic") => self.font_style = v,
            "horizontalalignment" if matches!(v, "left" | "center" | "right") => self.align = v,
            "linethickness" if number(v).is_some_and(|t| t > 0. && t <= 64.) => {
                self.thickness = number(v)
            }
            "linestyle"
                if let Some((a, b)) = v.split_once('-')
                    && let (Ok(a), Ok(b)) = (a.parse::<u16>(), b.parse::<u16>())
                    && a > 0
                    && b > 0 =>
            {
                self.dash = Some(format!("{a} {b}"))
            }
            _ => return false,
        }
        true
    }
    fn label(&self, svg: &mut String, w: f64, y: i32, label: &str) {
        let size = self.size.unwrap_or(14);
        let color = self.font.unwrap_or("#223955");
        let italic = if self.font_style.is_empty() {
            "normal"
        } else {
            self.font_style
        };
        let pad = label.chars().count() as f64 * size as f64 * 0.5 + 24.;
        let x = match self.align {
            "left" => pad,
            "right" => w - pad,
            _ => w / 2.,
        };
        write!(
            svg,
            r#"<g font-size="{size}" fill="{color}" font-style="{italic}">"#
        )
        .unwrap();
        text(svg, x, y, label);
        svg.push_str("</g>")
    }
}
fn colors(s: &str) -> Option<(&str, &str)> {
    let (fill, line) = s.split_once(";line:").unwrap_or((s, "#36588f"));
    Some((ink(fill)?, ink(line)?))
}
fn stamp(label: &str, format: &str) -> String {
    let parts = label.split('/').collect::<Vec<_>>();
    if let [year, month, day] = parts.as_slice()
        && !format.is_empty()
    {
        let y = year.parse::<u32>().unwrap_or(0);
        return format
            .replace("yyyy", year)
            .replace("YYYY", year)
            .replace("yy", &format!("{:02}", y % 100))
            .replace("YY", &format!("{:02}", y % 100))
            .replace("MM", month)
            .replace("dd", day);
    }
    label.into()
}

use std::{collections::HashMap, fmt::Write};

#[derive(Default)]
struct Signal<'a> {
    kind: &'a str,
    name: &'a str,
    clock: Option<(f64, f64, f64)>,
    range: Option<(f64, f64)>,
    states: Vec<&'a str>,
    aliases: HashMap<&'a str, &'a str>,
    changes: Vec<(f64, &'a str, &'a str)>,
    paints: HashMap<(u64, &'a str), (&'a str, &'a str)>,
    style: Style<'a>,
    compact: bool,
    height: i32,
    ticks: Option<f64>,
    notes: Vec<(f64, bool, &'a str)>,
}

fn number(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.abs() <= 1e12)
}

pub(crate) fn time(s: &str, at: f64, marks: &HashMap<&str, f64>) -> Option<f64> {
    let s = s.trim().trim_start_matches('@');
    let result = if s.starts_with(':') {
        let i = s.find(['+', '-']).unwrap_or(s.len());
        marks.get(&s[..i])? + if i < s.len() { number(&s[i..])? } else { 0. }
    } else if let Some((clock, n)) = s.split_once('*') {
        marks.get(clock)? * number(n)?
    } else if s.contains(':') {
        let [h, m, s]: [&str; 3] = s.split(':').collect::<Vec<_>>().try_into().ok()?;
        let (h, m, s) = (number(h)?, number(m)?, number(s)?);
        if !(0.0..60.).contains(&m) || !(0.0..60.).contains(&s) {
            return None;
        }
        h * 3600. + m * 60. + s
    } else if s.contains('/') {
        let [y, m, d]: [u32; 3] = s
            .split('/')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()
            .ok()?
            .try_into()
            .ok()?;
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) {
            return None;
        }
        let leap =
            u32::from(y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400)));
        let days = [31, 28 + leap, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let i = m as usize - 1;
        if d == 0 || d > days[i] {
            return None;
        }
        let y = y - 1;
        (y * 365 + y / 4 - y / 100 + y / 400 + days[..i].iter().sum::<u32>() + d) as f64 * 86400.
    } else if s.starts_with('+') {
        at + number(s)?
    } else {
        number(s)?
    };
    (result.abs() <= 1e12).then_some(result)
}

fn text(svg: &mut String, x: f64, y: i32, s: &str) {
    if s.is_empty() {
        return;
    }
    let w = s
        .chars()
        .map(|c| if c.is_ascii() { 7 } else { 13 })
        .sum::<i32>()
        + 4;
    let _ = write!(
        svg,
        r#"<text x="{x:.2}" y="{y}" data-flow-box="{:.2} {} {w} 18">{}</text>"#,
        x - w as f64 / 2.,
        y - 14,
        escape(s)
    );
}

pub(super) fn render(src: &str) -> Result<Output, String> {
    let mut signals: Vec<Signal> = Vec::new();
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut marks = HashMap::new();
    let mut ticks = Vec::new();
    let mut arrows = Vec::new();
    let mut highlights = Vec::new();
    let mut selected = None;
    let mut now = 0.;
    let mut axis = true;
    let mut title = "";
    let mut scale = None;
    let mut date_format = "";
    let mut manual = false;
    let mut compact = false;
    let mut frame = "";
    let mut legend = Vec::new();
    let mut styles: HashMap<&str, Style> = HashMap::new();
    let (mut header, mut footer, mut caption) = ("", "", "");
    let mut unsupported = vec![];
    let mut lines = src.lines().map(str::trim).enumerate();
    while let Some((n, line)) = lines.next() {
        if line.is_empty()
            || line.starts_with('\'')
            || line.starts_with("@start")
            || line.starts_with("@end")
        {
            continue;
        }
        let error = || format!("{}행 · 타이밍 신호·시간·상태 값을 확인하세요.", n + 1);
        if n > 8192 {
            return Err("타이밍 입력이 너무 깁니다.".into());
        }
        if line == "<style>" || line == "legend" {
            let mut closed = false;
            let mut scopes = vec![];
            for (_, row) in lines.by_ref() {
                if (line == "legend" && matches!(row, "end legend" | "endlegend"))
                    || (line == "<style>" && row == "</style>")
                {
                    closed = true;
                    break;
                }
                if row.is_empty() {
                    continue;
                }
                if line == "legend" {
                    legend.push(row);
                    continue;
                }
                if let Some(name) = row.strip_suffix('{') {
                    scopes.push(name.trim());
                    continue;
                }
                if row == "}" {
                    scopes.pop().ok_or_else(error)?;
                    continue;
                }
                let group = scopes.last().copied().unwrap_or("");
                if !(group.starts_with('.')
                    || matches!(
                        group,
                        "title"
                            | "legend"
                            | "header"
                            | "caption"
                            | "footer"
                            | "document"
                            | "constraintArrow"
                            | "timeline"
                    ))
                    || !styles.entry(group).or_default().set(row)
                {
                    unsupported.push("타이밍 스타일".into())
                }
            }
            if !closed || !scopes.is_empty() {
                return Err(error());
            }
            continue;
        }
        let is_compact = compact || line.starts_with("compact ");
        let line = line.strip_prefix("compact ").unwrap_or(line);
        let (key, rest) = line
            .split_once(char::is_whitespace)
            .map_or((line, ""), |(k, r)| (k, r.trim()));
        if matches!(key, "title" | "Title") {
            title = rest;
            continue;
        }
        match key.trim_end_matches(':') {
            "header" if !rest.is_empty() => {
                header = rest;
                continue;
            }
            "footer" if !rest.is_empty() => {
                footer = rest;
                continue;
            }
            "caption" if !rest.is_empty() => {
                caption = rest;
                continue;
            }
            _ => {}
        }
        if line == "hide time-axis" {
            axis = false;
            continue;
        }
        if key == "mainframe" {
            frame = rest;
            continue;
        }
        if line == "mode compact" {
            compact = true;
            continue;
        }
        if line == "manual time-axis" {
            manual = true;
            continue;
        }
        if let Some(fmt) = line.strip_prefix("use date format ") {
            let fmt = fmt.trim_matches('"');
            if matches!(
                fmt,
                "YY-MM-dd" | "yy-MM" | "yyyy-MM-dd" | "YYYY-MM-dd" | "yy-MM-dd" | "yyyy/MM/dd"
            ) {
                date_format = fmt;
                continue;
            }
        }
        if key == "scale" && rest.ends_with(" pixels") {
            let (units, px) = rest
                .trim_end_matches(" pixels")
                .split_once(" as ")
                .ok_or_else(error)?;
            let a = number(units).ok_or_else(error)?;
            let b = number(px).ok_or_else(error)?;
            if a <= 0. || b <= 0. {
                return Err(error());
            }
            scale = Some(b / a);
            continue;
        }
        if let Some(step) = rest.strip_prefix("ticks num on multiple ") {
            signals[*ids.get(key).ok_or_else(error)?].ticks =
                Some(number(step).filter(|v| *v > 0.).ok_or_else(error)?);
            continue;
        }
        if let Some(h) = rest
            .strip_prefix("is ")
            .and_then(|t| t.strip_suffix(" pixels height"))
        {
            signals[*ids.get(key).ok_or_else(error)?].height = h
                .parse::<i32>()
                .ok()
                .filter(|n| (20..=5000).contains(n))
                .ok_or_else(error)?;
            continue;
        }
        if key == "note"
            && let Some((where_, body)) = rest.split_once(':')
            && let Some((side, id)) = where_.trim().split_once(" of ")
            && matches!(side, "top" | "bottom")
        {
            signals[*ids.get(id).ok_or_else(error)?]
                .notes
                .push((now, side == "top", body.trim()));
            continue;
        }
        if matches!(
            key,
            "scale"
                | "manual"
                | "use"
                | "mainframe"
                | "header"
                | "footer"
                | "header:"
                | "footer:"
                | "caption"
                | "note"
                | "mode"
                | "skinparam"
        ) || rest.starts_with("ticks ")
            || rest.ends_with("pixels height")
        {
            unsupported.push(format!("타이밍 부가 설정 · {key}"));
            continue;
        }
        if matches!(
            key,
            "binary" | "analog" | "robust" | "concise" | "clock" | "rectangle"
        ) {
            let mut signal = Signal {
                kind: key,
                compact: is_compact,
                ..Default::default()
            };
            let spec = if let Some((head, raw)) = rest.split_once(" <<") {
                let (tag, tail) = raw.split_once(">>").ok_or_else(error)?;
                if let Some(st) = styles.get(format!(".{tag}").as_str()) {
                    signal.style = st.clone()
                } else {
                    unsupported.push("신호 스타일".into())
                }
                if !tail.trim().is_empty() {
                    if let Some(color) = ink(tail.trim()) {
                        signal.style.fill = Some(color)
                    } else {
                        unsupported.push("신호 색상".into())
                    }
                }
                head
            } else {
                rest
            };
            let name = if key == "clock" {
                let (name, opts) = spec.split_once(" with period ").ok_or_else(error)?;
                let mut args = opts.split_whitespace();
                let period = number(args.next().ok_or_else(error)?).ok_or_else(error)?;
                let (mut pulse, mut offset) = (period / 2., 0.);
                while let Some(k) = args.next() {
                    let value = number(args.next().ok_or_else(error)?).ok_or_else(error)?;
                    match k {
                        "pulse" => pulse = value,
                        "offset" => offset = value,
                        _ => return Err(error()),
                    }
                }
                if period <= 0. || pulse <= 0. || pulse >= period {
                    return Err(error());
                }
                signal.clock = Some((period, pulse, offset));
                name.trim()
            } else {
                spec
            };
            let (label, id) = name.rsplit_once(" as ").unwrap_or((name, name));
            let id = id.trim().trim_matches('"');
            signal.name = if let Some((label, range)) = label.split_once(" between ") {
                let (a, b) = range.split_once(" and ").ok_or_else(error)?;
                let (a, b) = (number(a).ok_or_else(error)?, number(b).ok_or_else(error)?);
                if b <= a {
                    return Err(error());
                }
                signal.range = Some((a, b));
                label
            } else {
                label
            }
            .trim()
            .trim_matches('"');
            if id.is_empty() || ids.insert(id, signals.len()).is_some() || signals.len() >= 128 {
                return Err(error());
            }
            if let Some((period, ..)) = signal.clock {
                marks.insert(id, period);
            }
            signals.push(signal);
            continue;
        }
        if let Some((id, states)) = line.split_once(" has ") {
            let signal = &mut signals[*ids.get(id).ok_or_else(error)?];
            for part in states.split(',') {
                let (label, id) = part.split_once(" as ").unwrap_or((part, part));
                signal.states.push(id.trim());
                signal
                    .aliases
                    .insert(id.trim(), label.trim().trim_matches('"'));
            }
            continue;
        }
        if key == "highlight" {
            let (a, b) = rest.split_once(" to ").ok_or_else(error)?;
            let b = b.split_whitespace().next().ok_or_else(error)?;
            let (a, b) = (
                time(a, now, &marks).ok_or_else(error)?,
                time(b, now, &marks).ok_or_else(error)?,
            );
            if a >= b {
                return Err(error());
            }
            let (fill, border, label) = if let Some((_, spec)) = rest.split_once(" #") {
                let (value, label) = if let Some(pair) = spec.split_once(" :") {
                    pair
                } else if spec.contains(";line:") {
                    (spec, "")
                } else {
                    spec.split_once(':').unwrap_or((spec, ""))
                };
                let full = &rest[rest.find(" #").unwrap() + 1..];
                if let Some((color, line)) = colors(&full[..value.len() + 1]) {
                    (color, line, label.trim())
                } else {
                    unsupported.push("강조 색상".into());
                    ("#fff0c7", "none", label.trim())
                }
            } else {
                (
                    "#fff0c7",
                    "none",
                    rest.split_once(" :").map_or("", |(_, v)| v.trim()),
                )
            };
            highlights.push((a, b, label, fill, border));
            ticks.extend([(a, ""), (b, "")]);
            continue;
        }
        if let Some((left, right)) = line.split_once("->") {
            let both = left.ends_with('<');
            let left = left.trim_end_matches('<').trim();
            let (right, msg) = right.split_once(" :").unwrap_or((right, ""));
            let endpoint = |s: &str, base: f64| {
                let (id, t) = s.trim().split_once('@').unwrap_or((s.trim(), ""));
                let i = if id.is_empty() {
                    selected.or(Some(0))
                } else {
                    ids.get(id).copied()
                }?;
                let t = if t.is_empty() {
                    base
                } else {
                    time(t, base, &marks)?
                };
                Some((i, t))
            };
            let (a, t) = endpoint(left, now).ok_or_else(error)?;
            let (b, u) = endpoint(right, t).ok_or_else(error)?;
            arrows.push((a, t, b, u, both, msg.trim()));
            ticks.extend([(t, ""), (u, "")]);
            continue;
        }
        if let Some(s) = line.strip_prefix('@') {
            if let Some(&i) = ids.get(s) {
                selected = Some(i);
                now = 0.;
                continue;
            }
            let (value, alias) = s.split_once(" as ").unwrap_or((s, ""));
            now = time(value, now, &marks).ok_or_else(error)?;
            if !alias.is_empty() {
                marks.insert(alias.trim(), now);
            }
            ticks.push((
                now,
                if manual || value.contains('/') || value.matches(':').count() == 2 {
                    value
                } else {
                    ""
                },
            ));
            continue;
        }
        let (who, state) = line.split_once(" is ").ok_or_else(error)?;
        let i = if let Some(&i) = ids.get(who.trim()) {
            i
        } else {
            now = time(who, now, &marks).ok_or_else(error)?;
            selected.ok_or_else(error)?
        };
        let (state, paint) = if let Some(n) = state.find(" #") {
            let paint = colors(&state[n + 1..]);
            if paint.is_none() {
                unsupported.push("상태별 색상".into())
            }
            (&state[..n], paint)
        } else {
            (state, None)
        };
        let (state, note) = state.split_once(':').unwrap_or((state, ""));
        let state = state.trim().trim_matches('"');
        if state.is_empty() || signals[i].kind == "analog" && number(state).is_none() {
            return Err(error());
        }
        if let Some(paint) = paint {
            signals[i].paints.insert((now.to_bits(), state), paint);
        }
        if state.contains(',')
            && (!state.starts_with('{') || !state.ends_with('}') || state.matches(',').count() != 1)
        {
            unsupported.push("다중 상태 범위".into())
        }
        signals[i].changes.push((now, state, note.trim()));
        ticks.push((now, ""));
    }
    if signals.is_empty() || ticks.is_empty() {
        return Err("타이밍 신호와 시점을 지정하세요.".into());
    }
    ticks.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.len().cmp(&a.1.len())));
    ticks.dedup_by(|a, b| a.0 == b.0);
    let first = ticks[0].0;
    let last = ticks[ticks.len() - 1].0;
    let span = if first < last { last - first } else { 1. };
    let left = signals
        .iter()
        .map(|s| s.name.chars().count() * 14 + 50)
        .max()
        .unwrap_or(180)
        .max(180) as f64;
    let width = scale.map_or((ticks.len() * 112).clamp(600, 10000) as f64, |rate| {
        span * rate
    });
    if !(1.0..=100000.).contains(&width) {
        return Err("타이밍 시간 눈금 범위를 확인하세요.".into());
    }
    let empty = Style::default();
    let style = |key: &str| styles.get(key).unwrap_or(&empty);
    let mut top = 28;
    for (kind, label) in [("header", header), ("frame", frame), ("title", title)] {
        if !label.is_empty() {
            top += style(kind).size.unwrap_or(16) + 12
        }
    }
    let mut rows = Vec::new();
    let mut bottom = top + 40;
    for sig in &signals {
        let pad = |side: bool| {
            sig.notes
                .iter()
                .filter(|(_, a, _)| *a == side)
                .map(|(_, _, v)| v.split(r"\n").count() as i32 * 18 + 16)
                .sum::<i32>()
        };
        let half = if sig.height > 0 {
            sig.height / 2 + 32
        } else if sig.compact {
            40
        } else {
            59
        };
        bottom += half + pad(true);
        rows.push(bottom);
        bottom += half + pad(false)
    }
    let x = |t: f64| left + ((t - first) / span) * width;
    let y = |i: usize| rows[i];
    let w = left + width + 126.;
    let ls = style("legend");
    let lh = if legend.is_empty() {
        0
    } else {
        (ls.padding + ls.margin) * 2 + (ls.size.unwrap_or(14) + 8) * legend.len() as i32
    };
    let h = bottom
        + 52
        + lh
        + style("footer").size.unwrap_or(14)
        + style("caption").size.unwrap_or(14)
        + 20;
    let bg = style("document").fill.unwrap_or("white");
    let arr = style("constraintArrow");
    let arrow = arr.line.unwrap_or("#973775");
    let tl = style("timeline");
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-size="13" text-anchor="middle" font-family="Arial, sans-serif" fill="#223955"><defs><marker id="flow-timing" refX="6" refY="4" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0 0L7 4L0 8Z" fill="{arrow}"/></marker></defs><rect width="100%" height="100%" fill="{bg}"/>"##
    );
    let mut dy = 8;
    for (kind, label) in [("header", header), ("frame", frame), ("title", title)] {
        if label.is_empty() {
            continue;
        }
        dy += style(kind).size.unwrap_or(16) + 12;
        if kind == "frame" {
            write!(
                svg,
                r##"<rect x="4" y="4" width="{}" height="{}" fill="none" stroke="#43668a"/>"##,
                w - 8.,
                h - 8
            )
            .unwrap();
            svg.push_str("<g font-weight=\"700\">")
        }
        style(kind).label(&mut svg, w, dy, &label.replace("**", ""));
        if kind == "frame" {
            svg.push_str("</g>")
        }
    }
    if !legend.is_empty() {
        let y = bottom + 32 + ls.margin;
        write!(
            svg,
            r#"<rect x="{}" y="{y}" width="{}" height="{}" fill="{}"/>"#,
            ls.margin + 8,
            w - (ls.margin * 2 + 16) as f64,
            lh - 2 * ls.margin,
            ls.fill.unwrap_or("#edf3fa")
        )
        .unwrap();
        for (i, row) in legend.iter().enumerate() {
            ls.label(
                &mut svg,
                w,
                y + ls.padding + (i as i32 + 1) * (ls.size.unwrap_or(14) + 8) - 4,
                row,
            )
        }
    }
    style("caption").label(
        &mut svg,
        w,
        bottom + 48 + lh + style("caption").size.unwrap_or(14),
        caption,
    );
    style("footer").label(&mut svg, w, h - 12, footer);
    if let Some(fill) = tl.fill {
        write!(
            svg,
            r#"<rect x="{left}" y="{bottom}" width="{width}" height="30" fill="{fill}"/>"#
        )
        .unwrap()
    }
    for (a, b, label, fill, border) in highlights {
        write!(
            svg,
            r#"<rect x="{:.2}" y="{}" width="{:.2}" height="{}" fill="{fill}" stroke="{border}"/>"#,
            x(a),
            top + 26,
            x(b) - x(a),
            bottom - top - 26
        )
        .unwrap();
        for (j, row) in label.split(r"\n").enumerate() {
            text(&mut svg, (x(a) + x(b)) / 2., top + 16 + j as i32 * 17, row)
        }
    }
    let mut prev = 0.;
    for (t, label) in ticks {
        let p = x(t);
        if manual && label.is_empty() {
            continue;
        }
        write!(svg,r#"<path d="M{p:.2} {}V{bottom}" stroke="{}" stroke-width="{}" stroke-dasharray="{}"/>"#,top+26,tl.line.unwrap_or("#d8e1ed"),tl.thickness.unwrap_or(1.),tl.dash.as_deref().unwrap_or("4 5")).unwrap();
        if axis && (manual || p - prev >= 50.) {
            let value = if label.is_empty() {
                t.to_string()
            } else {
                stamp(label, date_format)
            };
            tl.label(&mut svg, 2. * p, bottom + 24, &value);
            prev = p
        }
    }
    let end = left + width + 90.;
    for (i, s) in signals.iter_mut().enumerate() {
        let cy = y(i);
        let amp = if s.height > 0 { s.height / 2 } else { 19 };
        let mut offsets = [cy - amp - 34, cy + amp + 34];
        for &(t, above, body) in &s.notes {
            let index = usize::from(!above);
            let n = body.split(r"\n").count() as i32 * 18;
            let yy = if above {
                offsets[index] - n
            } else {
                offsets[index]
            };
            let px = x(t);
            let nw = body
                .split(r"\n")
                .map(super::sequence::width)
                .max()
                .unwrap_or(10)
                + 20;
            write!(svg,r##"<rect class="note" x="{}" y="{yy}" width="{nw}" height="{}" fill="#fff3c8" stroke="#c9b464"/>"##,px-nw as f64/2.,n+6).unwrap();
            for (j, row) in body.split(r"\n").enumerate() {
                text(&mut svg, px, yy + 16 + j as i32 * 18, row)
            }
            offsets[index] += if above { -n - 16 } else { n + 16 }
        }
        text(&mut svg, left / 2., cy + 4, s.name);
        let _ = write!(
            svg,
            r##"<path d="M16 {}H{end}" stroke="#d8e1ed"/>"##,
            cy + amp + if s.compact { 18 } else { 35 }
        );
        let mut path = String::new();
        if let Some((period, pulse, offset)) = s.clock {
            let duration = span * (1. + 90. / width);
            let count = (duration / period).ceil();
            if !count.is_finite() || count > 1024. {
                return Err("클록 주기와 표시 범위를 확인하세요.".into());
            }
            let mut start = first - (first - offset).rem_euclid(period);
            let level = if start + pulse > first {
                cy - 20
            } else {
                cy + 20
            };
            let _ = write!(path, "M{left} {level}");
            for _ in 0..count as usize + 2 {
                for (t, level) in [(start, cy - 20), (start + pulse, cy + 20)] {
                    if t > first && x(t) < end {
                        let _ = write!(path, "H{:.2}V{level}", x(t));
                    }
                }
                start += period;
            }
            let _ = write!(path, "H{end}");
        } else {
            s.changes.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut range = (0.0_f64, 0.0_f64);
            for (_, state, _) in &s.changes {
                if let Some(value) = number(state) {
                    range = (range.0.min(value), range.1.max(value))
                }
                for name in state.trim_matches(['{', '}']).split(',').map(str::trim) {
                    if !s.states.contains(&name) {
                        s.states.push(name)
                    }
                }
            }
            let (min, max) = s.range.unwrap_or(range);
            if let Some(step) = s.ticks
                && max > min
            {
                let count = ((max - min) / step).ceil();
                if count > 512. {
                    return Err("신호 눈금 간격이 너무 좁습니다.".into());
                }
                for j in 0..=count as i32 {
                    let v = ((min / step).ceil() + j as f64) * step;
                    if v > max {
                        break;
                    }
                    let yy = cy + amp - ((v - min) / (max - min) * 2. * amp as f64).round() as i32;
                    text(&mut svg, left - 20., yy + 5, &v.to_string());
                    write!(svg,r##"<path d="M{left} {yy}H{end}" stroke="#cad5df" stroke-dasharray="3 3"/>"##).unwrap();
                }
            }
            let mut gap = true;
            for (j, &(t, state, note)) in s.changes.iter().enumerate() {
                let p = x(t);
                let q = s.changes.get(j + 1).map_or(end, |next| x(next.0));
                if state == "{hidden}" {
                    gap = true;
                    continue;
                }
                if state == "{-}" {
                    write!(
                        svg,
                        r##"<path d="M{p} {cy}H{q}" stroke="#436485" stroke-dasharray="3 3"/>"##
                    )
                    .unwrap();
                    gap = true;
                    continue;
                }
                if !note.is_empty() {
                    text(&mut svg, p + 24., cy - 37, note)
                }
                let label = s.aliases.get(state).copied().unwrap_or(state);
                let (fill, line) = s.paints.get(&(t.to_bits(), state)).copied().unwrap_or((
                    s.style.fill.unwrap_or("#e4edff"),
                    s.style.line.unwrap_or("#36588f"),
                ));
                if let Some((a, b)) = state
                    .strip_prefix('{')
                    .and_then(|v| v.strip_suffix('}'))
                    .and_then(|v| v.split_once(','))
                {
                    let level = |name: &str| {
                        let idx = s.states.iter().position(|v| *v == name.trim()).unwrap_or(0);
                        cy + amp - 2 * amp * idx as i32 / (s.states.len() as i32 - 1).max(1)
                    };
                    let (u, v) = (level(a), level(b));
                    write!(svg,r#"<rect class="state-range" x="{p}" y="{}" width="{}" height="{}" fill="{fill}" stroke="{line}"/>"#,u.min(v),q-p,(u-v).abs().max(1)).unwrap();
                    text(&mut svg, (p + q) / 2., u.min(v) - 5, state);
                    gap = true;
                    continue;
                }
                if matches!(s.kind, "concise" | "rectangle") {
                    let cut = if s.kind == "concise" {
                        ((q - p) / 4.).min(7.)
                    } else {
                        0.
                    };
                    let _ = write!(
                        svg,
                        r##"<path class="state" d="M{p:.2} {cy}L{:.2} {}H{:.2}L{q:.2} {cy}L{:.2} {}H{:.2}Z" fill="{fill}" stroke="{line}"/>"##,
                        p + cut,
                        cy - 20,
                        q - cut,
                        q - cut,
                        cy + 20,
                        p + cut
                    );
                    text(&mut svg, (p + q) / 2., cy + 5, label);
                    continue;
                }
                let value = match s.kind {
                    "binary" => {
                        if matches!(state, "1" | "high" | "up" | "HIGH") {
                            1.
                        } else {
                            0.
                        }
                    }
                    "analog" => {
                        if max > min {
                            ((number(state).ok_or("아날로그 입력 오류")? - min) / (max - min))
                                .clamp(0., 1.)
                        } else {
                            0.
                        }
                    }
                    _ => {
                        s.states.iter().position(|&v| v == state).unwrap_or(0) as f64
                            / (s.states.len() - 1).max(1) as f64
                    }
                };
                let level = cy + amp - (2. * amp as f64 * value).round() as i32;
                if s.paints.contains_key(&(t.to_bits(), state)) {
                    write!(svg,r#"<rect class="interval" x="{p}" y="{}" width="{}" height="12" fill="{fill}" stroke="{line}"/>"#,level-6,q-p).unwrap();
                }
                if gap {
                    let _ = write!(path, "M{p:.2} {level}");
                    gap = false;
                } else if s.kind == "analog" {
                    let _ = write!(path, "L{p:.2} {level}");
                } else {
                    let _ = write!(path, "V{level}");
                }
                if s.kind != "analog" || j + 1 == s.changes.len() {
                    let _ = write!(path, "H{q:.2}");
                }
                text(
                    &mut svg,
                    if s.kind == "analog" { p } else { (p + q) / 2. },
                    level - 5,
                    label,
                );
            }
        }
        if !path.is_empty() {
            let _ = write!(
                svg,
                r##"<path class="waveform" d="{path}" fill="none" stroke="{}" stroke-width="{}"/>"##,
                s.style.line.unwrap_or("#3164a5"),
                s.style.thickness.unwrap_or(2.2)
            );
        }
    }
    for (a, t, b, u, both, msg) in arrows {
        let (p, q) = (x(t), x(u));
        let (ya, yb) = (y(a) + 36, y(b) + 36);
        let marker = if both {
            r#" marker-start="url(#flow-timing)""#
        } else {
            ""
        };
        let _ = write!(
            svg,
            r##"<path d="M{p:.2} {ya}L{q:.2} {yb}" stroke="{arrow}" stroke-width="{}" stroke-dasharray="{}"{marker} marker-end="url(#flow-timing)"/>"##,
            arr.thickness.unwrap_or(1.),
            arr.dash.as_deref().unwrap_or("none")
        );
        for (j, row) in msg.split(r"\n").enumerate() {
            text(
                &mut svg,
                (p + q) / 2.,
                (ya + yb) / 2 - 5 + j as i32 * 17,
                row,
            )
        }
    }
    svg.push_str("</svg>");
    Ok(Output { svg, unsupported })
}

#[cfg(test)]
mod tests {
    use super::render;
    #[test]
    fn styled_scale_and_multistate_intervals() {
        let input = r#"@startuml
<style>
timingDiagram {
  .fast {
    LineColor blue
    LineThickness 4
  }
}
</style>
mainframe Test
legend
Signal levels
end legend
scale 5 as 100 pixels
compact binary "Data" as D <<fast>>
@0
D is low
@5
D is {low,high} #SlateGrey
note top of D : test\nline
@10
D is high
highlight 5 to 10 #Gold;line:DimGrey : region
@enduml"#;
        let out = render(input).unwrap();
        assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
        for token in [
            "Signal levels",
            "state-range",
            "SlateGrey",
            "Gold",
            "DimGrey",
            "stroke=\"blue\"",
            "stroke-width=\"4\"",
            "line</text>",
            "width=\"100.00\"",
        ] {
            assert!(out.svg.contains(token), "{token}");
        }
        let invalid = render(&input.replace("SlateGrey", "url(invalid)")).unwrap();
        assert!(!invalid.unsupported.is_empty());
        assert!(!invalid.svg.contains("url(invalid)"));
        assert!(render(&input.replace("scale 5", "scale 0")).is_err());
    }

    #[test]
    fn date_labels_and_analog_ticks() {
        let input = "@startuml\nmanual time-axis\nuse date format \"yy-MM-dd\"\nanalog \"전압\" between -4 and 7 as V\nV ticks num on multiple 3\nV is 200 pixels height\n@2028/02/28\nV is 2\n@2028/02/29\nV is 4\n@enduml";
        let out = render(input).unwrap();
        for token in ["28-02-28", "28-02-29", ">-3<", ">6<"] {
            assert!(out.svg.contains(token), "{token}")
        }
        assert!(render(&input.replace("multiple 3", "multiple 0")).is_err());
    }
}
