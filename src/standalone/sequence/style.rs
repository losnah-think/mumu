//! A closed set of PlantUML presentation attributes. User CSS, URLs and tag
//! names never enter the output. Text metrics and painting share the same style.
use super::{Person, Sequence, Theme, emphasize, ink, width};
use std::fmt::Write;

#[derive(Default, Clone)]
pub(super) struct Style {
    pub fill: Option<String>,
    pub line: Option<String>,
    font: Option<String>,
    size: Option<i32>,
    text: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    align: Option<i32>,
    margin: Option<i32>,
    padding: Option<i32>,
    thickness: Option<i32>,
    radius: Option<i32>,
}

pub(super) struct Heading {
    pub kind: String,
    pub content: String,
    pub align: Option<i32>,
}

pub(super) fn alignment(v: &str) -> Option<i32> {
    match v {
        "left" => Some(-1),
        "right" => Some(1),
        "center" => Some(0),
        _ => None,
    }
}

fn dark(background: Option<&str>) -> Option<bool> {
    let rgb = crate::foreign::color(background.unwrap_or("white"))?;
    let channel = |i| i32::from_str_radix(&rgb[i..i + 2], 16).unwrap();
    Some(299 * channel(1) + 587 * channel(3) + 114 * channel(5) < 128000)
}

fn color(s: &str) -> Option<String> {
    if let Some(v) = ink(s) {
        return Some(v.into());
    }
    if matches!(s.len(), 3 | 6) && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("#{s}"));
    }
    None
}

impl Theme {
    pub(super) fn background_paint(&mut self, value: &str) -> Option<String> {
        if let Some(c) = color(value) {
            return Some(c);
        }
        let (first, last) = value.split_once(['-', '|', '/', '\\'])?;
        let (a, b) = (color(first)?, color(last)?);
        let (x1, y1, x2, y2) = match value.as_bytes()[first.len()] {
            b'-' => (0, 0, 0, 1),
            b'|' => (0, 0, 1, 0),
            b'/' => (0, 1, 1, 0),
            _ => (0, 0, 1, 1),
        };
        let id = self.gradients.len();
        write!(self.gradients,r#"<linearGradient id="seq-grad-{id}" x1="{x1}" y1="{y1}" x2="{x2}" y2="{y2}"><stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>"#).unwrap();
        Some(format!("url(#seq-grad-{id})"))
    }

    pub(super) fn styled(&self, kind: &str) -> Style {
        let mut style = self.styles.get(kind).cloned().unwrap_or_default();
        if let Some(root) = self.styles.get("root") {
            style.text = style.text.or_else(|| root.text.clone());
            style.line = style.line.or_else(|| root.line.clone());
        }
        if matches!(kind, "participant" | "actor") {
            style.fill = style
                .fill
                .or_else(|| self.styles.get("element").and_then(|s| s.fill.clone()))
        }
        style
    }

    pub(super) fn person_style(&self, p: &Person) -> Style {
        let kind = if p.icon.is_some() {
            "actor"
        } else {
            "participant"
        };
        let mut style = self.styled(kind);
        if let Some(cls) = self.styles.get(&p.class) {
            style.text = cls.text.clone().or(style.text);
            style.fill = cls.fill.clone().or(style.fill);
            style.line = cls.line.clone().or(style.line);
            style.font = cls.font.clone().or(style.font);
            style.size = cls.size.or(style.size);
            style.bold = cls.bold.or(style.bold);
            style.italic = cls.italic.or(style.italic);
            style.align = cls.align.or(style.align);
        }
        style
    }

    pub(super) fn property(&mut self, scope: &str, name: &str, v: &str) -> Option<()> {
        let key = name.to_ascii_lowercase();
        let scope = scope.to_ascii_lowercase();
        let group = scope.as_str();
        if matches!(group, "lifeline" | "delay") && key == "linestyle" {
            let dash = if v == "0" {
                "none".into()
            } else {
                let (a, b) = v.split_once('-')?;
                let (a, b) = (a.parse::<u16>().ok()?, b.parse::<u16>().ok()?);
                if a == 0 || b == 0 {
                    return None;
                }
                format!("{a} {b}")
            };
            if group == "lifeline" {
                self.lifeline_dash = Some(dash)
            } else {
                self.delay_dash = Some(dash)
            }
            return Some(());
        }
        if group == "document" && key == "backgroundcolor" {
            self.background = Some(self.background_paint(v)?);
            return Some(());
        }
        let heading = matches!(group, "title" | "header" | "footer" | "legend" | "caption");
        let participant = matches!(group, "participant" | "actor") || group.starts_with('.');
        let fill = if key == "backgroundcolor" {
            if !heading && !participant && !matches!(group, "element" | "lifeline") {
                return None;
            }
            Some(self.background_paint(v)?)
        } else {
            None
        };
        let num = |min, max| v.parse::<i32>().ok().filter(|n| (min..=max).contains(n));
        let style = self.styles.entry(group.to_owned()).or_default();
        match key.as_str() {
            "backgroundcolor" => style.fill = fill,
            "linecolor" | "bordercolor"
                if heading || participant || matches!(group, "lifeline" | "arrow" | "root") =>
            {
                style.line = Some(color(v)?)
            }
            "fontcolor" if heading || participant || matches!(group, "root" | "arrow") => {
                let value = if let Some(v) = v.strip_prefix("#?") {
                    let (light, night) = v.split_once(':')?;
                    if dark(self.background.as_deref())? {
                        night
                    } else {
                        light
                    }
                } else {
                    v
                };
                style.text = Some(color(value)?)
            }
            "fontsize" if heading || participant || group == "arrow" => {
                style.size = Some(num(6, 128)?)
            }
            "fontname"
                if (heading || participant || group == "arrow")
                    && v.len() <= 72
                    && v.chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')) =>
            {
                style.font = Some(v.into())
            }
            "fontstyle" if heading || participant || group == "arrow" => {
                let style_value = v.to_ascii_lowercase();
                if !matches!(
                    style_value.as_str(),
                    "bold" | "italic" | "normal" | "plain" | "bold italic"
                ) {
                    return None;
                }
                style.bold = Some(style_value.contains("bold"));
                style.italic = Some(style_value.contains("italic"))
            }
            "horizontalalignment" if heading || participant => style.align = Some(alignment(v)?),
            "margin" if heading => style.margin = Some(num(0, 512)?),
            "padding" if heading => style.padding = Some(num(0, 512)?),
            "borderthickness" | "linethickness" if heading => style.thickness = Some(num(0, 32)?),
            "borderroundcorner" | "roundcorner" if heading => style.radius = Some(num(0, 128)?),
            _ => return None,
        }
        Some(())
    }
}

impl Style {
    fn size(&self) -> i32 {
        self.size.unwrap_or(14)
    }
    fn leading(&self) -> i32 {
        self.size() + 6
    }
    pub(super) fn width(&self, s: &str) -> i32 {
        (i64::from(width(s)) * i64::from(self.size()) / 14) as i32
    }
    pub(super) fn height(&self, s: &str) -> i32 {
        s.lines().count().max(1) as i32 * self.leading()
    }
    fn padding(&self) -> i32 {
        self.padding
            .unwrap_or(if self.fill.is_some() || self.line.is_some() {
                6
            } else {
                0
            })
    }
    pub(super) fn full_width(&self, s: &str) -> i32 {
        self.width(s) + 2 * (self.margin.unwrap_or_default() + self.padding())
    }
    pub(super) fn heading(
        &mut self,
        svg: &mut String,
        w: i32,
        y: i32,
        s: &str,
        bold: bool,
        align: Option<i32>,
    ) -> i32 {
        if let Some(pos) = align {
            self.align = Some(pos)
        }
        let gap = self.margin.unwrap_or_default();
        let pad = self.padding();
        let bw = self.width(s) + 2 * pad;
        let bh = self.height(s) + 2 * pad;
        let x = match self.align.unwrap_or_default() {
            -1 => gap + 10,
            1 => w - bw - gap - 10,
            _ => (w - bw) / 2,
        };
        if self.fill.is_some() || self.line.is_some() {
            write!(svg,r#"<rect class="heading" x="{x}" y="{}" width="{bw}" height="{bh}" rx="{}" fill="{}" stroke="{}" stroke-width="{}"/>"#,y+gap,self.radius.unwrap_or(0),self.fill.as_deref().unwrap_or("none"),self.line.as_deref().unwrap_or("none"),self.thickness.unwrap_or(1)).unwrap();
        }
        self.draw(svg, x + bw / 2, y + gap + pad, s, bold);
        bh + 2 * gap
    }
    pub(super) fn draw(&self, svg: &mut String, x: i32, y: i32, s: &str, bold: bool) {
        let weight = if self.bold.unwrap_or(bold) {
            if self.bold.is_some() { 700 } else { 600 }
        } else {
            400
        };
        let size = self.size();
        let lead = self.leading();
        let max_width = self.width(s);
        let mut attrs = String::new();
        if let Some(v) = &self.text {
            write!(attrs, r#" fill="{v}""#).unwrap()
        }
        if let Some(v) = &self.font {
            write!(attrs, r#" font-family="{v}, sans-serif""#).unwrap()
        }
        if self.size.is_some() {
            write!(attrs, r#" font-size="{size}""#).unwrap()
        }
        if self.italic == Some(true) {
            attrs.push_str(r#" font-style="italic""#)
        }
        let multiline = s.contains('\n');
        let mut counters = Vec::new();
        for (i, line) in s.lines().enumerate() {
            let top = y + i as i32 * lead;
            let mut text = line;
            let mut title_row = false;
            if multiline
                && line.len() >= 4
                && matches!(line.get(..2), Some("==" | "--" | "__" | ".."))
                && line.ends_with(&line[..2])
            {
                let dash = if line.starts_with("..") {
                    r#" stroke-dasharray="3 4""#
                } else {
                    ""
                };
                let thickness = if line.starts_with("__") { 3 } else { 1 };
                let by = top + lead / 2;
                write!(svg,r#"<path d="M{} {by}h{max_width}" stroke="currentColor" stroke-width="{thickness}"{dash}/>"#,x-max_width/2).unwrap();
                if line.starts_with("==") {
                    write!(
                        svg,
                        r#"<path d="M{} {}h{max_width}" stroke="currentColor"/>"#,
                        x - max_width / 2,
                        by + 3
                    )
                    .unwrap()
                }
                text = &line[2..line.len() - 2];
                if text.is_empty() {
                    continue;
                }
                let tw = self.width(text) + 8;
                write!(
                    svg,
                    r#"<rect x="{}" y="{top}" width="{tw}" height="{lead}" fill="{}"/>"#,
                    x - tw / 2,
                    self.fill.as_deref().unwrap_or("white")
                )
                .unwrap();
            } else if multiline && let Some(title) = line.strip_prefix('=') {
                text = title.trim_start_matches('=').trim_start();
                title_row = true
            }
            let mut indent = 0;
            let mut value = String::new();
            if multiline
                && let Some((bullet, rest)) = text.split_once(' ')
                && !bullet.is_empty()
                && bullet.len() <= 16
                && (bullet.bytes().all(|c| c == b'*') || bullet.bytes().all(|c| c == b'#'))
            {
                indent = (bullet.len() - 1) as i32 * 12;
                if bullet.starts_with('#') {
                    counters.resize(bullet.len(), 0);
                    *counters.last_mut().unwrap() += 1;
                    value = format!("{}. {rest}", counters.last().unwrap())
                } else {
                    value = format!("• {rest}")
                }
            }
            if !value.is_empty() {
                text = &value
            }
            let tw = self.width(text) + 4;
            let cx = match self.align.unwrap_or_default() {
                -1 => x - max_width / 2 + tw / 2 + indent,
                1 => x + max_width / 2 - tw / 2,
                _ => x,
            };
            let weight = if title_row { 700 } else { weight };
            write!(svg,r#"<text x="{cx}" y="{}" font-weight="{weight}"{attrs} data-flow-box="{} {top} {tw} {lead}">{}</text>"#,top+size+1,cx-tw/2,emphasize(text)).unwrap()
        }
    }
}

impl Sequence {
    pub(super) fn style_block<'a>(
        &mut self,
        lines: &mut impl Iterator<Item = (usize, &'a str)>,
        n: usize,
    ) -> Result<(), String> {
        let mut scope = Vec::<&str>::new();
        let mut comment = false;
        for (ln, rule) in lines {
            if rule == "</style>" {
                if scope.is_empty() && !comment {
                    return Ok(());
                }
                break;
            }
            let mut rest = rule;
            while !rest.is_empty() {
                if comment {
                    let Some((_, tail)) = rest.split_once("*/") else {
                        break;
                    };
                    rest = tail.trim_start();
                    comment = false;
                    continue;
                }
                if let Some(tail) = rest.strip_prefix("/*") {
                    comment = true;
                    rest = tail;
                    continue;
                }
                let i = rest.find(['{', '}', ';']).unwrap_or(rest.len());
                let text = rest[..i].trim();
                let mark = rest.as_bytes().get(i).copied();
                rest = rest.get(i + 1..).unwrap_or("").trim_start();
                if mark == Some(b'{') {
                    if scope.len() >= 32 || text.is_empty() {
                        return Err(format!("{ln}행 · 스타일 범위 오류"));
                    }
                    scope.push(text);
                    continue;
                }
                if !text.is_empty() {
                    let valid = scope.iter().rev().skip(1).all(|k| {
                        k.eq_ignore_ascii_case("sequenceDiagram") || k.eq_ignore_ascii_case("root")
                    });
                    let applied = scope.last().filter(|_| valid).and_then(|scope| {
                        let (name, value) = text.split_once([' ', '\t', ':'])?;
                        self.theme.property(
                            scope,
                            name,
                            value.trim_start().trim_start_matches(':').trim(),
                        )
                    });
                    if applied.is_none() {
                        self.warn(ln, "사용자 스타일")
                    }
                }
                if mark == Some(b'}') && scope.pop().is_none() {
                    return Err(format!("{ln}행 · 스타일 범위 오류"));
                }
            }
        }
        Err(format!("{n}행 · 스타일을 닫아 주세요."))
    }
}
