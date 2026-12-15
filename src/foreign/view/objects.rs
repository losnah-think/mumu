//! A display list for SVG emitted by our own renderers. Never accept SVG supplied
//! by a file or a client. A changed paint operation is applied to one primitive,
//! and never by matching labels, which need not be unique.
use crate::{render::xml, source};
use base64::{Engine, engine::general_purpose::STANDARD};
use quick_xml::{Reader, escape::unescape, events::Event};
use serde::Serialize;
use std::{collections::BTreeMap, fmt::Write, ops::Range};

type Box4 = [f64; 4];
#[derive(Debug, Serialize)]
pub struct Shape {
    pub id: String,
    pub key: String,
    pub kind: String,
    pub label: String,
    pub bounds: Box4,
    pub color: String,
    pub channel: &'static str,
    pub dx: i32,
    pub dy: i32,
    pub line: Option<usize>,
    #[serde(skip)]
    bytes: Range<usize>,
    #[serde(skip)]
    frame: Frame,
}
#[derive(Debug, Serialize)]
pub struct Scene {
    pub bounds: Box4,
    pub shapes: Vec<Shape>,
    #[serde(skip)]
    defs: String,
}
#[derive(Clone, Debug)]
struct Frame {
    x: f64,
    y: f64,
    sx: f64,
    sy: f64,
    attrs: BTreeMap<String, String>,
    id: String,
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let (_, tail) = tag.split_once(&format!(" {name}=\""))?;
    Some(tail.split_once('"')?.0)
}
fn num(tag: &str, key: &str, default: f64) -> f64 {
    attr(tag, key)
        .and_then(|v| v.trim_end_matches("px").parse::<f64>().ok())
        .filter(|n| n.is_finite())
        .unwrap_or(default)
}
fn nums(text: &str) -> impl Iterator<Item = f64> + '_ {
    text.split([' ', ',', '\t'])
        .filter_map(|s| s.parse::<f64>().ok().filter(|v| v.is_finite()))
}
fn bounds(s: &str) -> Option<Box4> {
    let mut n = nums(s);
    Some([n.next()?, n.next()?, n.next()?, n.next()?])
}
impl Frame {
    fn enter(&mut self, tag: &str) {
        for name in [
            "fill",
            "stroke",
            "stroke-width",
            "stroke-dasharray",
            "opacity",
            "fill-opacity",
            "stroke-opacity",
            "font-weight",
            "font-style",
            "font-size",
            "font-family",
            "text-anchor",
        ] {
            if let Some(value) = attr(tag, name) {
                self.attrs.insert(name.into(), value.into());
            }
        }
        if let Some(id) = attr(tag, "data-id") {
            self.id = id.to_owned();
        }
        if tag.starts_with("<svg") {
            self.x += num(tag, "x", 0.) * self.sx;
            self.y += num(tag, "y", 0.) * self.sy;
        }
        if let Some(t) = attr(tag, "transform") {
            for part in t.split(')') {
                if let Some((op, values)) = part.trim().split_once('(') {
                    let mut n = nums(values);
                    if op == "translate" {
                        self.x += n.next().unwrap_or(0.) * self.sx;
                        self.y += n.next().unwrap_or(0.) * self.sy;
                    } else if op == "scale" {
                        let scale = n.next().unwrap_or(1.);
                        self.sx *= scale;
                        self.sy *= n.next().unwrap_or(scale);
                    }
                }
            }
        }
    }
    fn get<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.attrs.get(key).map(String::as_str).unwrap_or(fallback)
    }
    fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (self.x + x * self.sx, self.y + y * self.sy)
    }
}

fn path_box(path: &str) -> Option<Box4> {
    // Control points give conservative bounds for SVG curves. Include the
    // conservative envelope of elliptical arcs.
    let (mut left, mut top, mut right, mut bottom) = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let mut add = |x: f64, y: f64| {
        left = left.min(x);
        right = right.max(x);
        top = top.min(y);
        bottom = bottom.max(y);
    };
    let (mut x, mut y, mut x0, mut y0) = (0., 0., 0., 0.);
    let mut tail = path;
    let mut cmd = 'M';
    while !tail.is_empty() {
        tail = tail.trim_start_matches([',', ' ', '\n', '\t']);
        let Some(c) = tail.chars().next() else {
            break;
        };
        if c.is_ascii_alphabetic() {
            cmd = c;
            tail = &tail[1..];
            if matches!(c, 'Z' | 'z') {
                x = x0;
                y = y0;
                continue;
            }
        }
        let op = cmd.to_ascii_uppercase();
        let m = match op {
            'M' | 'L' | 'T' => 2,
            'Q' | 'S' => 4,
            'C' => 6,
            'A' => 7,
            'V' | 'H' => 1,
            _ => return None,
        };
        let mut args = [0.; 7];
        for arg in &mut args[..m] {
            tail = tail.trim_start_matches([',', ' ', '\n', '\t']);
            let len = tail
                .bytes()
                .enumerate()
                .take_while(|(i, c)| {
                    c.is_ascii_digit() || *c == b'.' || *i == 0 && matches!(c, b'-' | b'+')
                })
                .count();
            *arg = tail[..len].parse::<f64>().ok()?;
            if !arg.is_finite() {
                return None;
            }
            tail = &tail[len..];
        }
        let (a, b) = if cmd.is_ascii_lowercase() {
            (x, y)
        } else {
            (0., 0.)
        };
        match op {
            'H' => x = args[0] + a,
            'V' => y = args[0] + b,
            'A' => {
                let (rx, ry) = (args[0].abs(), args[1].abs());
                let (end_x, end_y) = (args[5] + a, args[6] + b);
                // Deliberately loose for rotated elliptical arcs.
                let r = rx.max(ry) * 2.;
                add(x - r, y - r);
                add(x + r, y + r);
                x = end_x;
                y = end_y;
            }
            _ => {
                for pt in args[..m].as_chunks::<2>().0 {
                    x = pt[0] + a;
                    y = pt[1] + b;
                    add(x, y);
                }
                if op == 'M' {
                    x0 = x;
                    y0 = y;
                    cmd = if cmd == 'm' { 'l' } else { 'L' };
                }
            }
        }
        add(x, y);
    }
    left.is_finite()
        .then_some([left, top, right - left, bottom - top])
}

fn geometry(kind: &str, tag: &str, parent: &Frame, text: &str, canvas: Box4) -> Option<Box4> {
    let x = num(tag, "x", 0.);
    let y = num(tag, "y", 0.);
    let mut local = parent.clone();
    local.enter(tag);
    let [l, t, w, h] = match kind {
        "rect" => [
            x,
            y,
            num(tag, "width", canvas[2]),
            num(tag, "height", canvas[3]),
        ],
        "circle" | "ellipse" => {
            let r = num(tag, "r", 0.);
            let (a, b) = (num(tag, "rx", r), num(tag, "ry", r));
            [
                num(tag, "cx", 0.) - a,
                num(tag, "cy", 0.) - b,
                a * 2.,
                b * 2.,
            ]
        }
        "text" => {
            let size = local.get("font-size", "14").parse::<f64>().unwrap_or(14.);
            let w = text
                .chars()
                .map(|c| if c.is_ascii() { 0.57 } else { 1. })
                .sum::<f64>()
                * size;
            attr(tag, "data-flow-box")
                .or_else(|| attr(tag, "data-page-box"))
                .and_then(bounds)
                .unwrap_or([
                    x - match local.get("text-anchor", "start") {
                        "middle" => w / 2.,
                        "end" => w,
                        _ => 0.,
                    },
                    y - size,
                    w,
                    size * 1.3,
                ])
        }
        "path" => path_box(attr(tag, "d")?)?,
        "polygon" | "polyline" => path_box(attr(tag, "points")?)?,
        "line" => {
            let (a, b) = (num(tag, "x1", 0.), num(tag, "y1", 0.));
            [a, b, num(tag, "x2", 0.) - a, num(tag, "y2", 0.) - b]
        }
        _ => return None,
    };
    let (a, b) = local.point(l, t);
    let (c, d) = local.point(l + w, t + h);
    let mut box4 = [
        a.min(c),
        b.min(d),
        (a - c).abs().max(1.),
        (b - d).abs().max(1.),
    ];
    if kind == "path" {
        for i in 0..2 {
            let hi = (box4[i] + box4[i + 2]).min(canvas[i] + canvas[i + 2]);
            box4[i] = box4[i].max(canvas[i]);
            box4[i + 2] = (hi - box4[i]).max(1.);
        }
    }
    box4.iter().all(|x| x.is_finite()).then_some(box4)
}

fn content(markup: &str) -> String {
    let mut text = String::new();
    let mut inside = false;
    for c in markup.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => text.push(c),
            _ => {}
        }
    }
    unescape(&text).map(|s| s.into_owned()).unwrap_or(text)
}

impl Scene {
    pub fn read(svg: &str, rev: &str) -> Result<Self, String> {
        let bad = "도형 좌표·SVG 구조 오류";
        let canvas =
            bounds(attr(svg.split_once('>').ok_or(bad)?.0, "viewBox").ok_or(bad)?).ok_or(bad)?;
        let mut scene = Self {
            bounds: canvas,
            shapes: vec![],
            defs: String::new(),
        };
        let mut reader = Reader::from_str(svg);
        let mut frames = vec![Frame {
            x: 0.,
            y: 0.,
            sx: 1.,
            sy: 1.,
            attrs: BTreeMap::new(),
            id: String::new(),
        }];
        loop {
            let begin = reader.buffer_position() as usize;
            let event = reader.read_event().map_err(|_| bad)?;
            let empty = matches!(event, Event::Empty(_));
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => {
                    let end = reader.buffer_position() as usize;
                    let tag = &svg[begin..end];
                    let kind = std::str::from_utf8(e.name().as_ref())
                        .map_err(|_| bad)?
                        .to_owned();
                    let frame = frames.last().ok_or(bad)?;
                    if matches!(kind.as_str(), "g" | "svg") {
                        if !empty {
                            let mut local = frame.clone();
                            local.enter(tag);
                            frames.push(local);
                        }
                        continue;
                    }
                    if !empty {
                        reader.read_to_end(e.name()).map_err(|_| bad)?;
                    }
                    let finish = reader.buffer_position() as usize;
                    let markup = &svg[begin..finish];
                    if kind == "defs" {
                        scene.defs.push_str(markup);
                        continue;
                    }
                    let label = if empty {
                        String::new()
                    } else {
                        content(markup)
                    };
                    let Some(box4) = geometry(&kind, tag, frame, &label, canvas) else {
                        continue;
                    };
                    if scene.shapes.len() >= 32768 {
                        return Err("도형 처리 용량 초과".into());
                    }
                    let fill = attr(tag, "fill").unwrap_or_else(|| frame.get("fill", "black"));
                    let stroke = attr(tag, "stroke").unwrap_or_else(|| frame.get("stroke", "none"));
                    let is_line = matches!(kind.as_str(), "line" | "polyline")
                        || kind == "path" && !tag.contains("fill=") && stroke != "none";
                    let (channel, color) = if fill == "none" || is_line {
                        ("stroke", stroke)
                    } else {
                        ("fill", fill)
                    };
                    let color = match color {
                        "white" => "#ffffff",
                        "black" => "#000000",
                        c => c,
                    }
                    .to_owned();
                    let key = format!("{}-{}", kind, scene.shapes.len() + 1);
                    scene.shapes.push(Shape {
                        id: format!("view:{rev}:object:{key}"),
                        key,
                        kind,
                        label,
                        bounds: box4,
                        color,
                        channel,
                        dx: 0,
                        dy: 0,
                        line: None,
                        bytes: begin..finish,
                        frame: frame.clone(),
                    });
                }
                Event::End(_) => {
                    frames.pop().ok_or(bad)?;
                }
                Event::Eof => break,
                _ => {}
            }
        }
        Ok(scene)
    }
}

#[derive(Clone, Debug)]
pub struct Adjustment {
    pub line: usize,
    color: Option<String>,
    dx: i32,
    dy: i32,
}
pub(super) fn adjustment(line: usize, args: &[&str]) -> Result<Adjustment, String> {
    let bad = "도형 조정 형식 오류 · 색상 가로 세로";
    let [color, x, y] = args else {
        return Err(bad.into());
    };
    let color = if *color == "auto" {
        None
    } else if crate::is_color(color) {
        Some(color.to_string())
    } else {
        return Err("색상 형식 오류 · #RRGGBB".into());
    };
    let (dx, dy) = (
        x.parse::<i32>().map_err(|_| bad)?,
        y.parse::<i32>().map_err(|_| bad)?,
    );
    if !(-80..=80).contains(&dx) || !(-50..=50).contains(&dy) {
        return Err("도형 이동 범위 초과 · 가로 ±80, 세로 ±50".into());
    }
    Ok(Adjustment {
        line,
        color,
        dx,
        dy,
    })
}
impl Shape {
    fn styled(&self, svg: &str) -> String {
        let raw = &svg[self.bytes.clone()];
        if self.line.is_none() {
            return raw.into();
        }
        let mut result = raw.to_owned();
        let tag = raw.split_once('>').unwrap().0;
        if crate::is_color(&self.color) {
            let prefix = format!(" {}=\"", self.channel);
            if let Some(value) = attr(tag, self.channel) {
                let at = value.as_ptr() as usize - tag.as_ptr() as usize;
                result.replace_range(at..at + value.len(), &self.color);
            } else {
                result.insert_str(self.kind.len() + 1, &format!("{prefix}{}\"", self.color));
            }
        }
        if self.dx != 0 || self.dy != 0 {
            let (x, y) = (
                f64::from(self.dx) / self.frame.sx,
                f64::from(self.dy) / self.frame.sy,
            );
            result = format!(r#"<g transform="translate({x} {y})">{result}</g>"#)
        }
        result
    }
}
impl Scene {
    pub fn apply(
        &mut self,
        svg: &str,
        mut changes: BTreeMap<String, Adjustment>,
    ) -> Result<String, String> {
        if changes.is_empty() {
            return Ok(svg.to_owned());
        }
        let mut out = String::new();
        let mut at = 0;
        for s in &mut self.shapes {
            out.push_str(&svg[at..s.bytes.start]);
            at = s.bytes.end;
            let begin = out.len();
            let Some(change) = changes.remove(&s.key) else {
                out.push_str(&svg[s.bytes.clone()]);
                s.bytes = begin..out.len();
                continue;
            };
            s.line = Some(change.line);
            if let Some(color) = change.color {
                s.color = color;
            }
            s.dx = change.dx;
            s.dy = change.dy;
            for (i, shift) in [s.dx, s.dy].into_iter().enumerate() {
                let before = s.bounds[i];
                let lo = before.min(self.bounds[i]);
                let hi = before.max(self.bounds[i] + self.bounds[i + 2] - s.bounds[i + 2]);
                let dest = before + f64::from(shift);
                if dest < lo || dest > hi {
                    return Err(format!("{}행 · 도형의 캔버스 이탈", change.line));
                }
                s.bounds[i] = dest;
            }
            out.push_str(&s.styled(svg));
            let open = out[begin..].find(&format!("<{}", s.kind)).unwrap_or(0);
            let end = if s.dx != 0 || s.dy != 0 {
                out.len() - 4
            } else {
                out.len()
            };
            s.bytes = begin + open..end;
        }
        if !changes.is_empty() {
            return Err("도형 참조 불일치 · adjust 대상 재선택 필요".into());
        }
        out.push_str(&svg[at..]);
        Ok(out)
    }
    pub fn edit(&self, flow: &str, id: &str, value: &str) -> Result<String, String> {
        let object = self
            .shapes
            .iter()
            .find(|o| o.id == id)
            .ok_or("편집 기준 변경 · 도형 재선택 필요")?;
        let mut next = flow.to_owned();
        if let Some(line) = object.line {
            let offset = flow
                .split_inclusive('\n')
                .take(line - 1)
                .map(str::len)
                .sum::<usize>();
            let len = flow[offset..]
                .split_inclusive('\n')
                .next()
                .ok_or("도형 조정 행 누락")?
                .len();
            next.replace_range(offset..offset + len, "");
        }
        if value != "reset" {
            let a = adjustment(0, &value.split_whitespace().collect::<Vec<_>>())?;
            if !next.ends_with('\n') {
                next.push('\n');
            }
            writeln!(
                next,
                "    adjust {} \"{}\" {} {}",
                object.key,
                a.color.as_deref().unwrap_or("auto"),
                a.dx,
                a.dy
            )
            .unwrap();
        }
        source::validate_size(&next)?;
        crate::parse(&next).map_err(|e| e.to_string())?;
        Ok(next)
    }
    pub fn drawio(&self, svg: &str, title: &str) -> String {
        let mut out = format!(
            r#"<mxfile host="MUMU"><diagram id="flow" name="{}"><mxGraphModel grid="1" page="0"><root><mxCell id="0"/><mxCell id="1" parent="0"/>"#,
            xml(title)
        );
        let [ox, oy, _, _] = self.bounds;
        for s in &self.shapes {
            let markup = &svg[s.bytes.clone()];
            let tag = markup.split_once('>').unwrap().0;
            let mut f = s.frame.clone();
            f.enter(tag);
            let [mut x, mut y, mut w, mut h] = s.bounds;
            let mut value = String::new();
            let color = |name: &str, default: &str| -> String {
                let v = f.get(name, default);
                if v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#') {
                    v.to_owned()
                } else {
                    default.to_owned()
                }
            };
            let fill = color("fill", "#000000");
            let stroke = color("stroke", "none");
            let opacity =
                |key: &str| f.get(key, "1").parse::<f64>().unwrap_or(1.).clamp(0., 1.) * 100.;
            let sw = f.get("stroke-width", "1").parse::<f64>().unwrap_or(1.) * f.sx;
            let mut style = match s.kind.as_str() {
                "rect" | "ellipse" | "circle" if !tag.contains("rotate(") => {
                    let kind = if s.kind == "rect" {
                        "rectangle"
                    } else {
                        "ellipse"
                    };
                    let radius = num(tag, "rx", 0.) * 2. * f.sx;
                    let rounded = usize::from(radius > 0. && s.kind == "rect");
                    format!(
                        "shape={kind};rounded={rounded};absoluteArcSize=1;arcSize={radius};fillColor={fill};strokeColor={stroke};strokeWidth={sw};fillOpacity={};strokeOpacity={};",
                        opacity("fill-opacity"),
                        opacity("stroke-opacity")
                    )
                }
                "text" if !tag.contains("rotate(") && !markup.contains("<tspan") => {
                    value = xml(&s.label);
                    let size = f.get("font-size", "14").parse::<f64>().unwrap_or(14.) * f.sy;
                    let align = match f.get("text-anchor", "start") {
                        "middle" => "center",
                        "end" => "right",
                        _ => "left",
                    };
                    let bold = usize::from(matches!(
                        f.get("font-weight", ""),
                        "bold" | "600" | "700" | "800" | "900"
                    ));
                    let italic = usize::from(f.get("font-style", "") == "italic") * 2;
                    let family = f
                        .get("font-family", "Arial")
                        .split(',')
                        .next()
                        .unwrap_or("Arial");
                    let family = if family
                        .chars()
                        .all(|c| c.is_alphanumeric() || " -".contains(c))
                    {
                        family
                    } else {
                        "Arial"
                    };
                    format!(
                        "text;html=0;whiteSpace=nowrap;overflow=visible;spacing=0;align={align};verticalAlign=middle;fillColor=none;strokeColor=none;fontFamily={family};fontColor={fill};fontSize={size};fontStyle={};",
                        bold + italic
                    )
                }
                _ => {
                    // Preserve the exact SVG curve/marker of this item only. Plain
                    // boxes, labels and ellipses remain native editable mxCells.
                    let pad = if tag.contains("marker-") {
                        18.
                    } else {
                        sw + 1.
                    };
                    x -= pad;
                    y -= pad;
                    w += 2. * pad;
                    h += 2. * pad;
                    let mut image = format!(
                        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{x} {y} {w} {h}">"#
                    );
                    if tag.contains("url(#") {
                        image.push_str(&self.defs);
                    }
                    let frame = &s.frame;
                    write!(
                        image,
                        r#"<g transform="translate({} {}) scale({} {})""#,
                        frame.x + f64::from(s.dx),
                        frame.y + f64::from(s.dy),
                        frame.sx,
                        frame.sy
                    )
                    .unwrap();
                    for (k, v) in &frame.attrs {
                        write!(image, r#" {k}="{v}""#).unwrap();
                    }
                    write!(image, ">{markup}</g></svg>").unwrap();
                    format!(
                        "shape=image;aspect=fixed;image=data:image/svg+xml,{};",
                        STANDARD.encode(image)
                    )
                }
            };
            if f.attrs.contains_key("stroke-dasharray") {
                style.push_str("dashed=1;");
            }
            write!(style, "opacity={};", opacity("opacity")).unwrap();
            write!(out,r#"<mxCell id="{}" vertex="1" parent="1" value="{value}" style="{style}"><mxGeometry x="{}" y="{}" width="{w}" height="{h}" as="geometry"/></mxCell>"#,s.key,x-ox+20.,y-oy+20.).unwrap();
            if out.len() > crate::drawio_import::MAX_BYTES {
                break;
            }
        }
        out.push_str("</root></mxGraphModel></diagram></mxfile>");
        out
    }
}
