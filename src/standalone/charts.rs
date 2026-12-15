//! Local SVG chart renderers. Only escaped labels and parsed numbers reach SVG.
mod area;
mod gantt;
mod xy;
mod xy_style;

use super::{Output, escape};
use std::{
    f64::consts::{FRAC_PI_2, TAU},
    fmt::Write,
};

type Render = Result<Output, String>;
const BAD: &str = "차트 형식 또는 데이터가 올바르지 않습니다.";
const INK: &str = "#20334a";
const GRID: &str = "#dce6ef";

fn color(i: usize) -> &'static str {
    let palette = [
        "#117f75", "#3a72c3", "#c77622", "#8a57bf", "#c64e72", "#358ea8", "#719635",
    ];
    palette[i % palette.len()]
}

fn number(s: &str) -> Result<f64, String> {
    s.trim()
        .parse::<f64>()
        .ok()
        .filter(|x| x.is_finite() && x.abs() <= 1e20)
        .ok_or_else(|| BAD.into())
}
fn unquote(s: &str) -> &str {
    s.trim().trim_matches('"')
}
fn pair(s: &str) -> (&str, &str) {
    let (name, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    (name, rest.trim())
}
fn clean_color(s: &str) -> bool {
    s.strip_prefix('#')
        .is_some_and(|hex| matches!(hex.len(), 3 | 6) && hex.bytes().all(|x| x.is_ascii_hexdigit()))
}
fn width(label: &str) -> f64 {
    label
        .chars()
        .map(|x| if x.is_ascii() { 7.8 } else { 14. })
        .sum::<f64>()
        + 6.
}
#[derive(Default)]
struct Chart {
    svg: String,
    unsupported: Vec<String>,
    title: String,
    data_labels: bool,
    outside_bar: bool,
    palette: Vec<String>,
    theme: String,
    mono: bool,
    scales: std::collections::HashMap<(bool, usize), String>,
}
impl Chart {
    fn skip(&mut self, directive: &str) {
        let key = pair(directive).0.chars().take(48).collect::<String>();
        if !key.is_empty() {
            self.unsupported.push(key);
        }
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: &str) {
        write!(
            self.svg,
            r#"<rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="3" fill="{c}"/>"#
        )
        .unwrap();
    }
    fn line(&mut self, x: f64, y: f64, x2: f64, y2: f64, c: &str) {
        write!(self.svg,r#"<path d="M{x:.2} {y:.2}L{x2:.2} {y2:.2}" stroke="{c}" stroke-width="1.8" fill="none"/>"#).unwrap();
    }
    fn dot(&mut self, x: f64, y: f64, r: f64, c: &str) {
        write!(
            self.svg,
            r#"<circle cx="{x:.2}" cy="{y:.2}" r="{r:.2}" fill="{c}"/>"#
        )
        .unwrap();
    }
    fn text(&mut self, x: f64, y: f64, label: &str) {
        if label.is_empty() {
            return;
        }
        let w = width(label);
        let title = if y == 28. {
            r#" font-weight="700" font-size="18""#
        } else {
            ""
        };
        write!(
            self.svg,
            r#"<text x="{x:.2}" y="{y:.2}" data-flow-box="{:.2} {:.2} {w:.2} 18"{title}>{}</text>"#,
            x - w / 2.,
            y - 14.,
            escape(label)
        )
        .unwrap();
    }
    fn timeline_config(&mut self, line: &str) {
        let Some((key, v)) = line.split_once(':') else {
            self.skip(line);
            return;
        };
        let value = v.trim().trim_matches(['"', char::from(39)]);
        match key {
            "theme" if matches!(value, "base" | "default" | "neutral" | "forest" | "dark") => {
                self.theme = value.to_string()
            }
            "disableMulticolor" if matches!(value, "true" | "false") => self.mono = value == "true",
            // Runtime console verbosity does not affect a standalone SVG.
            "logLevel"
                if matches!(
                    value,
                    "debug" | "info" | "warn" | "error" | "fatal" | "0" | "1" | "2" | "3" | "4"
                ) => {}
            _ if key.starts_with("cScale") => {
                let label = key.starts_with("cScaleLabel");
                let suffix = key.trim_start_matches("cScale").trim_start_matches("Label");
                if let (Ok(i), Some(paint)) = (suffix.parse::<usize>(), ink(value)) {
                    self.scales.insert((label, i), paint.into());
                } else {
                    self.skip(line)
                }
            }
            _ => self.skip(line),
        }
    }
    fn timeline_shade(&self, index: usize) -> (String, String) {
        let index = if self.mono { 0 } else { index };
        let shades = match self.theme.as_str() {
            "dark" => ["#164f74", "#105b58", "#8f3a60", "#50447b"],
            "neutral" => ["#eeeeee", "#dddddd", "#cdcdcd", "#bbbbbb"],
            "forest" => ["#d6eac6", "#a8cda3", "#c8e4df", "#d5dfad"],
            "base" => ["#fff4dc", "#d1e9ea", "#ede3eb", "#f6d1c7"],
            _ => ["#e1e7ff", "#d5f2ed", "#ffebcc", "#f1dff8"],
        };
        (
            self.scales
                .get(&(false, index))
                .cloned()
                .unwrap_or_else(|| shades[index % shades.len()].into()),
            self.scales.get(&(true, index)).cloned().unwrap_or_else(|| {
                if self.theme == "dark" {
                    "#ffffff".into()
                } else {
                    INK.into()
                }
            }),
        )
    }
    fn finish(mut self, w: f64, h: f64) -> Render {
        if self.svg.is_empty() {
            return Err(BAD.into());
        }
        let w = w.max(width(&self.title) * 1.4 + 40.).ceil();
        let h = h.ceil();
        self.text(w / 2., 28., &self.title.clone());
        let (ink, bg) = if self.theme == "dark" {
            ("#f2f7ff", "#1f2637")
        } else {
            (INK, "#ffffff")
        };
        let svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="sans-serif" font-size="14" text-anchor="middle" fill="{ink}"><rect width="100%" height="100%" fill="{bg}"/>{}</svg>"##,
            self.svg
        );
        Ok(Output {
            svg,
            unsupported: self.unsupported,
        })
    }
}

pub(super) fn render(lang: &str, family: &str, source: &str) -> Option<Render> {
    let family = family.strip_suffix("-beta").unwrap_or(family);
    if !matches!(
        (lang, family),
        (
            "mermaid",
            "pie"
                | "timeline"
                | "journey"
                | "gantt"
                | "packet"
                | "quadrantChart"
                | "radar"
                | "xychart"
                | "treemap"
                | "sankey"
        ) | ("plantuml", "gantt" | "chart")
    ) {
        return None;
    }
    Some(draw(lang, family, source))
}

fn draw(lang: &str, family: &str, source: &str) -> Render {
    let mut c = Chart::default();
    let mut lines = vec![];
    let mut header = None;
    let mut style = false;
    let mut style_rows = vec![];
    let mut frontmatter = false;
    for row in source.trim_start_matches('\u{feff}').lines() {
        let s = row.trim();
        if s.is_empty() || s.starts_with('\'') || s.starts_with("@end") {
            continue;
        }
        if s.starts_with("%%") {
            if s.starts_with("%%{") {
                c.skip("init");
            }
            continue;
        }
        if s == "---" && header.is_none() {
            frontmatter = !frontmatter;
            continue;
        }
        if frontmatter {
            if let Some(t) = s.strip_prefix("title:") {
                c.title = unquote(t).into()
            } else if family == "timeline" && !s.ends_with(':') && !s.starts_with('#') {
                c.timeline_config(s)
            } else if family == "xychart" && s == "showDataLabel: true" {
                c.data_labels = true
            } else if family == "xychart" && s == "showDataLabelOutsideBar: true" {
                c.outside_bar = true
            } else if family == "xychart"
                && let Some(raw) = s.strip_prefix("plotColorPalette:")
            {
                for v in raw.trim().trim_matches(['\'', '"']).split(',') {
                    if let Some(color) = ink(v) {
                        c.palette.push(color.into())
                    } else {
                        c.skip(s)
                    }
                }
            } else if !s.starts_with('#') && !s.ends_with(':') {
                c.skip(s)
            }
            continue;
        }
        if family == "gantt" && lang == "plantuml" && (style || s == "<style>") {
            style = s != "</style>";
            lines.push(s);
            continue;
        }
        if s == "<style>" {
            style = true;
            if family != "chart" {
                c.skip("style");
            }
            continue;
        }
        if s == "</style>" {
            style = false;
            continue;
        }
        if style {
            if family == "chart" {
                style_rows.push(s);
            }
            continue;
        }
        if header.is_none() {
            let (kind, params) = pair(s);
            if lang == "plantuml" && !kind.starts_with("@start") {
                continue;
            }
            if kind.trim_start_matches("@start").trim_end_matches("-beta") != family {
                return Err(BAD.into());
            }
            header = Some(params);
            if family == "pie" {
                let title = params.trim_start_matches("showData").trim();
                if let Some(t) = title.strip_prefix("title ") {
                    c.title = unquote(t).into()
                } else if !title.is_empty() {
                    c.skip(title)
                }
            } else if lang == "mermaid"
                && !params.is_empty()
                && !(family == "xychart" && params == "horizontal")
                && !(family == "timeline" && matches!(params, "TD" | "TB"))
            {
                c.skip(params)
            }
            continue;
        }
        if pair(s).0 == "title" {
            c.title = unquote(pair(s).1).into()
        } else {
            lines.push(if family == "treemap" {
                row.trim_end()
            } else {
                s
            })
        }
    }
    let opts = header.ok_or(BAD)?;
    if style {
        return Err(BAD.into());
    }
    if matches!(family, "xychart" | "chart") {
        let styles = xy_style::parse(&mut c, &style_rows)?;
        if lines.is_empty() && !styles.is_empty() {
            return xy_style::legend(c, &styles);
        }
        return xy::draw(c, lines, opts == "horizontal", &styles);
    }
    if lines.is_empty() {
        return Err(BAD.into());
    }
    match family {
        "pie" => pie(c, lines, opts.contains("showData")),
        "timeline" | "journey" => timeline(c, lines, family == "journey"),
        "packet" => packet(c, lines),
        "sankey" => area::sankey(c, lines),
        "treemap" => area::treemap(c, lines),
        "quadrantChart" => quadrant(c, lines),
        "radar" => radar(c, lines),
        "gantt" => gantt::draw(c, lines, lang == "plantuml"),
        _ => Err(BAD.into()),
    }
}

fn pie(mut c: Chart, lines: Vec<&str>, show: bool) -> Render {
    let mut values = vec![];
    let mut total = 0.;
    for s in lines {
        let (key, n) = s.rsplit_once(':').ok_or(BAD)?;
        let n = number(n)?;
        if n < 0.
            || unquote(key).is_empty()
            || !key.starts_with('"')
            || !key.trim_end().ends_with('"')
        {
            return Err(BAD.into());
        }
        values.push((unquote(key), n));
        total += n;
    }
    if total <= 0. {
        return Err(BAD.into());
    }
    let h = (values.len() as f64 * 32. + 70.).max(400.);
    let mut angle = -FRAC_PI_2;
    let cy = h / 2. + 10.;
    let mut w: f64 = 620.;
    for (i, (name, n)) in values.into_iter().enumerate() {
        let portion = n / total;
        let end = angle + TAU * portion;
        let paint = color(i);
        if portion == 1. {
            c.dot(200., cy, 156., paint)
        } else if portion > 0. {
            write!(c.svg,r#"<path fill="{paint}" stroke="white" d="M200 {cy} L{:.3} {:.3} A156 156 0 {} 1 {:.3} {:.3}Z"><title>{} · {n}</title></path>"#,200.+156.*angle.cos(),cy+156.*angle.sin(),u8::from(portion>0.5),200.+156.*end.cos(),cy+156.*end.sin(),escape(name)).unwrap();
        }
        let y = 66. + i as f64 * 32.;
        c.rect(394., y - 11., 13., 13., paint);
        c.text(420. + width(name) / 2., y, name);
        let value = if show {
            format!("{n} · {:.1}%", 100. * portion)
        } else {
            format!("{:.1}%", 100. * portion)
        };
        c.text(440. + width(name) + width(&value) / 2., y, &value);
        w = w.max(470. + width(name) + width(&value));
        angle = end;
    }
    c.finish(w, h)
}

fn timeline(mut c: Chart, lines: Vec<&str>, journey: bool) -> Render {
    let mut y = 64.;
    let mut section = 0;
    let mut previous = None;
    let mut w: f64 = 760.;
    let mut last = 0.;
    let mut count = 0;
    for s in lines {
        if let Some(name) = s.strip_prefix("section ") {
            section += 1;
            let (fill, ink) = c.timeline_shade(section - 1);
            let name = name.replace("<br/>", "<br>");
            let rows = name.split("<br>").collect::<Vec<_>>();
            let row_count = rows.len() as f64;
            c.rect(24., y - 20., 710., 30. + (row_count - 1.) * 21., &fill);
            write!(c.svg, r#"<g fill="{ink}">"#).unwrap();
            for row in rows {
                c.text(379., y, row.trim());
                y += 21.
            }
            c.svg.push_str("</g>");
            y += 23.;
            last = 0.;
            continue;
        }
        let mut parts = s.split(':').map(str::trim);
        let name = parts.next().unwrap();
        if name.is_empty() && (last == 0. || journey) {
            return Err(BAD.into());
        }
        if !name.is_empty() {
            count += 1;
            let idx = if section > 0 { section - 1 } else { count - 1 };
            c.dot(42., y - 5., 6., color(if c.mono { 0 } else { idx }));
            let (fill, ink) = c.timeline_shade(idx);
            c.rect(63., y - 20., 210., 27., &fill);
            write!(c.svg, r#"<g fill="{ink}">"#).unwrap();
            c.text(168., y, name);
            c.svg.push_str("</g>");
            last = y;
        }
        if journey {
            let score = number(parts.next().ok_or(BAD)?)?;
            if !(1.0..=5.0).contains(&score) {
                return Err(BAD.into());
            }
            let x = 294. + 50. * score;
            if let Some((px, py)) = previous {
                c.line(px, py, x, y - 5., color(section))
            }
            c.dot(x, y - 5., 13., color(section));
            write!(c.svg, r#"<g fill="white">"#).unwrap();
            c.text(x, y, &score.to_string());
            c.svg.push_str("</g>");
            previous = Some((x, y - 5.));
            let people = parts.next().unwrap_or("");
            c.text(580. + width(people) / 2., y, people);
            w = w.max(610. + width(people));
            y += 48.;
        } else {
            let mut events = parts.peekable();
            if events.peek().is_none() {
                y += 36.
            }
            for part in events {
                for event in part.replace("<br/>", "<br>").split("<br>").map(str::trim) {
                    c.text(305. + width(event) / 2., y, event);
                    w = w.max(330. + width(event));
                    y += 21.;
                }
                y += 11.;
            }
            if y > last + 32. {
                c.line(42., last + 2., 42., y - 25., GRID)
            }
        }
    }
    if count == 0 {
        return Err(BAD.into());
    }
    c.finish(w, y + 10.)
}

fn packet(mut c: Chart, lines: Vec<&str>) -> Render {
    let mut next = 0usize;
    for s in lines {
        let (bits, name) = s.split_once(':').ok_or(BAD)?;
        let val = |s: &str| {
            s.trim()
                .parse::<usize>()
                .ok()
                .filter(|n| *n <= 65535)
                .ok_or(BAD)
        };
        let end = if let Some(n) = bits.strip_prefix('+') {
            next + val(n)?
        } else {
            let (start, last) = bits.split_once('-').unwrap_or((bits, bits));
            if next != val(start)? {
                return Err(BAD.into());
            }
            val(last)? + 1
        };
        if end <= next || end > 65536 || unquote(name).is_empty() {
            return Err(BAD.into());
        }
        let mut first = true;
        while next < end {
            let stop = end.min((next / 32 + 1) * 32);
            let x = 24. + (next % 32) as f64 * 36.;
            let y = 72. + (next / 32) as f64 * 70.;
            let w = (stop - next) as f64 * 36.;
            c.rect(x, y, w - 2., 42., "#dfeff5");
            c.text(x + 13., y - 6., &next.to_string());
            if stop - next > 1 {
                c.text(x + w - 16., y - 6., &(stop - 1).to_string())
            }
            c.text(x + w / 2., y + 26., if first { unquote(name) } else { "…" });
            first = false;
            next = stop;
        }
    }
    c.finish(1200., 64. + next.div_ceil(32) as f64 * 70.)
}

fn quadrant(mut c: Chart, lines: Vec<&str>) -> Render {
    for (i, (x, y)) in [(460., 90.), (140., 90.), (140., 310.), (460., 310.)]
        .into_iter()
        .enumerate()
    {
        c.rect(
            x,
            y,
            318.,
            218.,
            ["#d7f3ec", "#e3eeff", "#f9ebda", "#f0e7fb"][i],
        )
    }
    let mut count = 0;
    for s in lines {
        let (k, v) = pair(s);
        if let Some(n) = k.strip_prefix("quadrant-") {
            let n = n
                .parse::<usize>()
                .ok()
                .filter(|i| (1..=4).contains(i))
                .ok_or(BAD)?;
            c.text(
                if matches!(n, 1 | 4) { 620. } else { 300. },
                if n <= 2 { 115. } else { 515. },
                v,
            );
            count += 1;
        } else if matches!(k, "x-axis" | "y-axis") {
            let (a, b) = v.split_once("-->").unwrap_or((v, ""));
            if k == "x-axis" {
                c.text(220., 565., unquote(a));
                c.text(705., 565., unquote(b))
            } else {
                c.text(110., 550., unquote(a));
                c.text(110., 72., unquote(b))
            }
        } else if k == "classDef" {
            c.skip(k)
        } else {
            let (name, p) = s.split_once('[').ok_or(BAD)?;
            let (coords, style) = p.split_once(']').ok_or(BAD)?;
            let (x, y) = coords.split_once(',').ok_or(BAD)?;
            let (x, y) = (number(x)?, number(y)?);
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                return Err(BAD.into());
            }
            let name = name.trim().strip_suffix(':').ok_or(BAD)?;
            let label = if let Some((label, _)) = name.split_once(":::") {
                c.skip("class");
                label
            } else {
                name
            };
            if !style.trim().is_empty() {
                c.skip(style)
            }
            let (x, y) = (140. + x * 640., 530. - y * 440.);
            c.dot(x, y, 5., color(0));
            c.text(x, y - 10., unquote(label));
            count += 1;
        }
    }
    if count == 0 {
        return Err(BAD.into());
    }
    c.finish(920., 600.)
}

fn radar(mut c: Chart, lines: Vec<&str>) -> Render {
    fn name(s: &str) -> &str {
        unquote(
            s.trim()
                .split_once('[')
                .map_or(s, |(_, t)| t.trim_end_matches(']')),
        )
    }
    let mut axes = vec![];
    let mut curves = vec![];
    let mut low = 0.;
    let mut high = None;
    let mut polygon = false;
    for s in lines {
        let (k, v) = pair(s);
        match k {
            "axis" => axes.extend(v.split(',').map(name)),
            "curve" => {
                let (key, data) = v.split_once('{').ok_or(BAD)?;
                let values = data
                    .strip_suffix('}')
                    .ok_or(BAD)?
                    .split(',')
                    .map(number)
                    .collect::<Result<Vec<_>, _>>()?;
                curves.push((name(key), values));
            }
            "max" => high = Some(number(v)?),
            "min" => low = number(v)?,
            "graticule" if v == "polygon" => polygon = true,
            _ => c.skip(k),
        }
    }
    let high = high.unwrap_or_else(|| {
        curves
            .iter()
            .flat_map(|(_, v)| v.iter())
            .copied()
            .fold(0., f64::max)
    });
    if axes.len() < 3 || curves.is_empty() || low >= high {
        return Err(BAD.into());
    }
    let point = |i: usize, r: f64| {
        let a = TAU * i as f64 / axes.len() as f64 - FRAC_PI_2;
        (300. + a.cos() * r, 290. + a.sin() * r)
    };
    for j in 1..=5 {
        let r = 38. * j as f64;
        if polygon {
            for i in 0..axes.len() {
                let (x, y) = point(i, r);
                let (a, b) = point(i + 1, r);
                c.line(x, y, a, b, GRID)
            }
        } else {
            write!(
                c.svg,
                r#"<circle cx="300" cy="290" r="{r}" stroke="{GRID}" fill="none"/>"#
            )
            .unwrap()
        }
    }
    for (i, axis) in axes.iter().enumerate() {
        let (x, y) = point(i, 190.);
        c.line(300., 290., x, y, GRID);
        let (x, y) = point(i, 228.);
        c.text(x, y + 4., axis);
    }
    for (j, (name, vals)) in curves.iter().enumerate() {
        if vals.len() != axes.len() {
            return Err(BAD.into());
        }
        let paint = color(j);
        let mut points = String::new();
        for (i, &value) in vals.iter().enumerate() {
            if !(low..=high).contains(&value) {
                return Err(BAD.into());
            }
            let (x, y) = point(i, 190. * ((value - low) / (high - low)));
            write!(points, "{x:.2},{y:.2} ").unwrap();
            c.dot(x, y, 4., paint)
        }
        write!(c.svg,r#"<polygon points="{points}" fill="{paint}" fill-opacity=".12" stroke="{paint}" stroke-width="2"/>"#).unwrap();
        let y = 92. + j as f64 * 32.;
        c.dot(598., y - 4., 6., paint);
        c.text(614. + width(name) / 2., y, name);
    }
    c.finish(835., 550_f64.max(100. + curves.len() as f64 * 32.))
}

// SVG accepts CSS named colours. Keep the list closed to exclude paint servers,
// arbitrary CSS, XML attributes and incomplete colour specifications.
pub(super) fn ink(value: &str) -> Option<&str> {
    let value = value.trim();
    if clean_color(value) {
        return Some(value);
    }
    let name = value.strip_prefix('#').unwrap_or(value);
    if name.len() > 24 || !name.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    const NAMED: &str = "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey snow springgreen steelblue tan teal thistle tomato transparent turquoise violet wheat white whitesmoke yellow yellowgreen";
    NAMED
        .split_ascii_whitespace()
        .any(|n| n.eq_ignore_ascii_case(name))
        .then_some(name)
}
