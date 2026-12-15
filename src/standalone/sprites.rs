//! Untrusted sprite declarations may set pixel levels, a finite scale and
//! palette colors. Geometry comes only from pixels or bundled static assets.
use super::{
    Output, escape, sequence,
    specialty::icons::{ICONS, LICENSE},
};
use std::{collections::BTreeMap, fmt::Write};
type Result<T> = std::result::Result<T, String>;
const LIMIT: usize = 8 * 1024 * 1024;
#[derive(Default)]
pub(super) struct Registry {
    user: BTreeMap<String, (usize, usize, String)>,
    warn: Vec<String>,
    bytes: usize,
    height: i32,
    icons: bool,
}
pub(super) struct Caption {
    pub w: i32,
    pub h: i32,
    svg: String,
}
impl Caption {
    pub fn draw(&self, out: &mut String, x: i32, y: i32) {
        let left = x - self.w / 2;
        write!(out,r#"<g class="sprite-caption" transform="translate({left} {y})" data-flow-box="{left} {y} {} {}">{}</g>"#,self.w,self.h,self.svg).unwrap()
    }
}
fn pixels(rows: &[&str]) -> Result<(usize, usize, String)> {
    let w = rows.first().map_or(0, |s| s.len());
    if w == 0
        || rows
            .iter()
            .any(|s| s.len() != w || !s.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err("sprite 행은 같은 너비의 16진수여야 합니다.".into());
    }
    let mut levels: [String; 16] = Default::default();
    for (y, row) in rows.iter().enumerate() {
        let mut x = 0;
        let b = row.as_bytes();
        while x < w {
            let i = (b[x] as char).to_digit(16).unwrap() as usize;
            let start = x;
            x += 1;
            while x < w && b[x] == b[start] {
                x += 1;
            }
            if i > 0 {
                let len = x - start;
                write!(levels[i], "M{start} {y}h{len}v1h-{len}z").unwrap();
            }
        }
    }
    let mut svg = String::new();
    for (i, path) in levels.iter().enumerate() {
        if !path.is_empty() {
            write!(
                svg,
                r#"<path fill-opacity="{:.4}" d="{path}"/>"#,
                i as f64 / 15.
            )
            .unwrap();
        }
    }
    Ok((w, rows.len(), svg))
}

fn color(v: &str) -> bool {
    matches!(
        v,
        "orange"
            | "blue"
            | "green"
            | "red"
            | "black"
            | "gray"
            | "grey"
            | "purple"
            | "yellow"
            | "cyan"
            | "navy"
            | "pink"
            | "teal"
            | "white"
            | "brown"
            | "gold"
            | "lime"
            | "magenta"
    ) || v
        .strip_prefix('#')
        .is_some_and(|x| matches!(x.len(), 3 | 6) && x.bytes().all(|c| c.is_ascii_hexdigit()))
}
impl Registry {
    fn glyph(&mut self, spec: &str, preview: bool) -> Option<(i32, i32, String)> {
        let (name, tail) = spec.split_at(spec.find([',', '{', '*']).unwrap_or(spec.len()));
        let (w, h, base, path) = if let Some(icon) = name.strip_prefix("oi-") {
            let i = ICONS.binary_search_by_key(&icon, |&(k, _)| k).ok()?;
            self.icons = true;
            (8, 8, 2., ICONS[i].1)
        } else {
            let (w, h, s) = self.user.get(name)?;
            (*w, *h, 1., s.as_str())
        };
        let mut ink = "#193650";
        let mut scale = 1_f64;
        if let Some(v) = tail.strip_prefix('*') {
            scale = v.parse().ok()?;
        } else if !tail.is_empty() {
            let opts = tail
                .strip_prefix(',')
                .or_else(|| tail.strip_prefix('{')?.strip_suffix('}'))?;
            for option in opts.split(',') {
                let (k, v) = option.trim().split_once('=')?;
                match k.trim() {
                    "scale" => scale = v.trim().parse().ok()?,
                    "color" if color(v.trim()) => ink = v.trim(),
                    _ => return None,
                }
            }
        }
        scale = if preview {
            24. / w.max(h) as f64
        } else {
            scale * base
        };
        if !scale.is_finite() || scale <= 0. || scale * w.max(h) as f64 > 100_000. {
            return None;
        }
        let svg = format!(
            r#"<g data-sprite="{name}" transform="scale({scale})" fill="{ink}"><title>{name}</title>{path}</g>"#
        );
        Some((
            (w as f64 * scale).ceil() as i32,
            (h as f64 * scale).ceil() as i32,
            svg,
        ))
    }
    pub fn caption(&mut self, s: &str) -> Result<Option<Caption>> {
        if !s.contains("<$") {
            return Ok(None);
        }
        let mut svg = String::new();
        let (mut max_w, mut y) = (0, 0);
        for line in s.lines() {
            let mut rest = line;
            let mut chunks = Vec::new();
            let (mut x, mut h) = (0, 20);
            while !rest.is_empty() {
                let (text, glyph) = if let Some((prefix, tail)) = rest
                    .split_once("<$")
                    .and_then(|(p, t)| t.split_once('>').map(|r| (p, r)))
                {
                    let (spec, after) = tail;
                    let glyph = self.glyph(spec, false);
                    let text = if glyph.is_some() {
                        prefix
                    } else {
                        self.warn.push(
                            "미등록 sprite 또는 지원하지 않는 속성을 문구로 표시합니다.".into(),
                        );
                        &rest[..rest.len() - after.len()]
                    };
                    rest = after;
                    (text, glyph)
                } else {
                    let text = rest;
                    rest = "";
                    (text, None)
                };
                if !text.is_empty() {
                    chunks.push((x,20,format!(r#"<text x="0" y="15" text-anchor="start" xml:space="preserve">{}</text>"#,escape(text))));
                    x += sequence::width(text);
                }
                if let Some((w, hh, code)) = glyph {
                    self.bytes += code.len();
                    if self.bytes > LIMIT {
                        return Err("sprite 출력이 너무 큽니다.".into());
                    }
                    chunks.push((x + 3, hh, code));
                    x += w + 6;
                    h = h.max(hh + 4);
                }
                if x > 100_000 {
                    return Err("sprite 메시지 너비가 너무 큽니다.".into());
                }
            }
            for (left, hh, body) in chunks {
                write!(
                    svg,
                    r#"<g transform="translate({left} {})">{body}</g>"#,
                    y + (h - hh) / 2
                )
                .unwrap();
            }
            y += h;
            max_w = max_w.max(x);
            if y > 120_000 {
                return Err("sprite 메시지 높이가 너무 큽니다.".into());
            }
        }
        self.height += y;
        if self.height > 120_000 {
            return Err("sprite 메시지 높이가 너무 큽니다.".into());
        }
        Ok(Some(Caption {
            svg,
            w: max_w,
            h: y,
        }))
    }
    fn gallery(mut self) -> Result<Output> {
        let mut svg = String::new();
        let mut y = 0;
        let user = self.user.keys().cloned().collect::<Vec<_>>();
        let builtins = ICONS
            .iter()
            .map(|(n, _)| format!("oi-{n}"))
            .collect::<Vec<_>>();
        for (heading, names) in [
            ("문서 sprite", user),
            ("내장 sprite · Open Iconic", builtins),
        ] {
            if names.is_empty() {
                continue;
            }
            write!(
                svg,
                r#"<text x="20" y="{}" font-weight="700">{heading} · {}</text>"#,
                y + 26,
                names.len()
            )
            .unwrap();
            y += 41;
            for (i, name) in names.iter().enumerate() {
                let x = 18 + (i % 4) as i32 * 294;
                let top = y + (i / 4) as i32 * 40;
                let (w, h, icon) = self
                    .glyph(name, true)
                    .ok_or("sprite 목록을 만들 수 없습니다.")?;
                write!(svg,r##"<rect x="{x}" y="{top}" width="286" height="34" rx="6" fill="#eef5fa"/><g transform="translate({} {})">{icon}</g><text x="{}" y="{}" data-flow-box="{} {top} 244 32">${name}</text>"##,x+16-w/2,top+16-h/2,x+36,top+22,x+36).unwrap();
                if svg.len() > LIMIT {
                    return Err("sprite 목록이 너무 큽니다.".into());
                }
            }
            y += names.len().div_ceil(4) as i32 * 40 + 8;
        }
        Ok(Output {
            svg: format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="1212" height="{y}" viewBox="0 0 1212 {y}" fill="#193650" font-family="system-ui,sans-serif" font-size="14">{LICENSE}{svg}</svg>"##
            ),
            unsupported: self.warn,
        })
    }
}

fn parse(text: &str) -> Result<(Registry, String, bool)> {
    let mut reg = Registry::default();
    let mut src = String::new();
    let mut list = false;
    let mut lines = text.lines().map(str::trim);
    'outer: while let Some(line) = lines.next() {
        if matches!(line, "listsprite" | "listsprites") {
            list = true;
            continue;
        }
        let Some(decl) = line.strip_prefix("sprite ") else {
            writeln!(src, "{line}").unwrap();
            continue;
        };
        if decl.contains("<svg") {
            if !decl.contains("</svg>") && !lines.any(|v| v.contains("</svg>")) {
                return Err("sprite SVG 종료가 필요합니다.".into());
            }
            reg.warn
                .push("사용자 SVG sprite는 삽입하지 않습니다.".into());
            continue;
        }
        let Some(head) = decl.strip_suffix('{') else {
            reg.warn.push("압축 및 외부 sprite를 생략했습니다.".into());
            continue;
        };
        let mut fields = head.split_whitespace();
        let name = fields.next().unwrap_or("").trim_start_matches('$');
        if name.is_empty()
            || name.starts_with("oi-")
            || !name
                .bytes()
                .all(|x| x.is_ascii_alphanumeric() || b"_-.".contains(&x))
        {
            return Err("sprite 이름과 예약 접두어 oi-를 확인하세요.".into());
        }
        let mut rows = Vec::new();
        for row in lines.by_ref() {
            if row == "}" {
                if fields.next().is_some() {
                    reg.warn
                        .push("추가 sprite 형식 지정은 지원하지 않습니다.".into());
                    continue 'outer;
                }
                if reg.user.insert(name.into(), pixels(&rows)?).is_some() {
                    return Err("sprite 이름이 중복되었습니다.".into());
                }
                continue 'outer;
            }
            rows.push(row);
        }
        return Err("sprite 정의를 닫아 주세요.".into());
    }
    Ok((reg, src, list))
}

pub(super) fn render(text: &str) -> Option<Result<Output>> {
    if !text.starts_with("@startuml")
        || !(text.contains("<$") || text.contains("listsprite") || text.contains("sprite "))
    {
        return None;
    }
    let (mut reg, src, list) = match parse(text) {
        Ok(parsed) => parsed,
        Err(e) => return Some(Err(e)),
    };
    if list {
        if src.lines().any(|s| !s.starts_with('@') && !s.is_empty()) {
            reg.warn
                .push("sprite 목록 외의 선언을 생략했습니다.".into());
        }
        return Some(reg.gallery());
    }
    // A structural UML relation can also contain -> and sprite
    // stereotypes. Let the normal graph renderer handle those pages.
    if crate::foreign::inspect("plantuml", &src).ok()?["diagramType"] != "sequence"
        || !src
            .lines()
            .any(|s| s.contains("->") || s.contains("<-") || s.starts_with("participant "))
    {
        return None;
    }
    Some(
        sequence::render_sprites("plantuml", &src, Some(&mut reg)).map(|mut out| {
            if reg.icons {
                out.svg = out.svg.replacen("</svg>", &format!("{LICENSE}</svg>"), 1);
            }
            out.unsupported.extend(reg.warn);
            out
        }),
    )
}

// Resolve the catalog's symbolic include names to local vectors only. This is
// deliberately not an include engine. Unrecognized scripts go back through
// the standard file, environment and network access checks.
pub(super) fn catalog(text: &str) -> Option<Result<Output>> {
    const OSA: &str = "https://raw.githubusercontent.com/Crashedmind/PlantUML-opensecurityarchitecture2-icons/master";
    const ICONS: &[(&str, &str, &str)] = include!("assets/osa.rs");
    if !text.contains(OSA) {
        return None;
    }
    let mut rows = text
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('\''));
    if rows.next()? != "@startuml" {
        return None;
    }
    let (alias, base) = rows
        .next()?
        .strip_prefix("!define ")?
        .split_once(char::is_whitespace)?;
    if alias.is_empty()
        || !alias
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        || base.trim() != OSA
    {
        return None;
    }
    let mut groups = std::collections::BTreeSet::new();
    loop {
        let row = rows.next()?;
        if matches!(row, "listsprites" | "listsprite") {
            break;
        }
        let path = row
            .strip_prefix("!include ")?
            .trim()
            .strip_prefix(alias)?
            .strip_prefix('/')?;
        if path == "Common.puml" {
            continue;
        }
        let group = path.strip_suffix("/all.puml")?;
        if !matches!(group, "User" | "Site" | "Hardware" | "Misc" | "Server") {
            return None;
        }
        groups.insert(group);
    }
    if rows.next()? != "@enduml" || rows.next().is_some() || groups.is_empty() {
        return None;
    }
    let mut reg = Registry::default();
    for &(group, name, icon) in ICONS {
        if groups.contains(group) {
            reg.user.insert(name.into(),(64,64,format!(r##"<g fill="none" stroke="#193650" color="#193650" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round">{icon}</g>"##)));
        }
    }
    Some(reg.gallery().map(|mut out| {
        out.svg=out.svg.replace("문서 sprite", "Open Security Architecture v2.6 (편집) · https://www.opensecurityarchitecture.org · CC BY-SA 4.0 https://creativecommons.org/licenses/by-sa/4.0/");
        if groups.contains("Hardware"){
            out.unsupported.push("OSA v2.6 벡터 적용 · 광학 드라이브의 자체 도형 대체".into());
        }
        out
    }))
}
