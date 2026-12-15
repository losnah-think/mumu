//! Sequence-specific layout. Preserve temporal order, including self calls and
//! parallel alternatives, rather than projecting messages onto a directed graph.
use super::{Output, charts::ink, escape};
mod numbering;
mod style;
use numbering::{Number, Numbering};
use style::{Heading, Style, alignment};
#[derive(Default)]
struct Theme {
    background: Option<String>,
    arrow: Option<String>,
    participant: Option<String>,
    participant_stroke: Option<String>,
    actor: Option<String>,
    actor_stroke: Option<String>,
    note: Option<String>,
    radius: Option<i32>,
    thickness: Option<i32>,
    align: i32,
    wrap: usize,
    underline: bool,
    stereotype_bottom: bool,
    raw_quotes: bool,
    padding: i32,
    box_padding: i32,
    lifeline_dash: Option<String>,
    delay_dash: Option<String>,
    response_below: bool,
    frame: bool,
    hide_unlinked: bool,
    actor_style: String,
    gradients: String,
    styles: std::collections::BTreeMap<String, Style>,
    bounds: Option<(i32, i32)>,
    strict: bool,
    handwritten: bool,
    monochrome: Option<bool>,
}
impl Theme {
    fn set(&mut self, s: &str) -> bool {
        let Some((key, v)) = s.split_once(char::is_whitespace) else {
            return false;
        };
        let key = key.to_ascii_lowercase();
        let v = v.trim();
        let num = v.parse::<i32>().ok().filter(|n| (1..=2048).contains(n));
        let key = key.trim_start_matches("sequence");
        for prefix in [
            "title",
            "actor",
            "participant",
            "lifeline",
            "arrow",
            "header",
            "caption",
            "footer",
            "legend",
        ] {
            if let Some(name) = key.strip_prefix(prefix)
                && !name.is_empty()
                && name != "color"
                && self.property(prefix, name, v).is_some()
            {
                return true;
            }
        }
        match key {
            "messagealign" if v == "direction" => self.align = 2,
            "style" if v == "strictuml" => self.strict = true,
            "monochrome" if matches!(v, "true" | "reverse" | "false") => {
                self.monochrome = (v != "false").then_some(v == "reverse")
            }
            "handwritten" if matches!(v, "true" | "false") => self.handwritten = v == "true",
            "messagealign" if matches!(v, "left" | "right" | "center") => {
                self.align = match v {
                    "left" => -1,
                    "right" => 1,
                    _ => 0,
                }
            }
            "stereotypeposition" if matches!(v, "top" | "bottom") => {
                self.stereotype_bottom = v == "bottom"
            }
            "guillemet" if matches!(v, "false" | "true") => self.raw_quotes = v == "false",
            "maxmessagesize" if num.is_some() => self.wrap = (num.unwrap() / 8).max(1) as usize,
            "roundcorner" if num.is_some() => self.radius = num,
            "arrowthickness" if num.is_some() => self.thickness = num,
            "responsemessagebelowarrow" if matches!(v, "false" | "true") => {
                self.response_below = v == "true"
            }
            "boxpadding" if num.is_some() => self.box_padding = num.unwrap(),
            "participantpadding" if num.is_some() => self.padding = num.unwrap(),
            "participant" if v.eq_ignore_ascii_case("underline") => self.underline = true,
            "actorstyle" if matches!(v.to_ascii_lowercase().as_str(), "awesome" | "hollow") => {
                self.actor_style = v.to_ascii_lowercase()
            }
            name => {
                let Some(color) = ink(v) else { return false };
                let target = match name {
                    "backgroundcolor" => &mut self.background,
                    "arrowcolor" => &mut self.arrow,
                    "participantbackgroundcolor" => &mut self.participant,
                    "participantbordercolor" => &mut self.participant_stroke,
                    "actorbackgroundcolor" => &mut self.actor,
                    "actorbordercolor" => &mut self.actor_stroke,
                    "notebackgroundcolor" => &mut self.note,
                    _ => return false,
                };
                *target = Some(color.to_owned())
            }
        }
        true
    }
}
#[derive(Default)]
struct Art {
    paint: Option<String>,
    delay: i32,
    first: char,
    last: char,
    half: char,
    start_boundary: char,
    end_boundary: char,
}

use std::fmt::Write;

struct Person {
    id: String,
    name: String,
    icon: Option<&'static str>,
    order: i32,
    paint: Option<String>,
    birth: bool,
    spot: Option<(String, String)>,
    class: String,
}

enum Event {
    Message {
        a: usize,
        b: usize,
        body: String,
        dotted: bool,
        tip: &'static str,
        both: bool,
        number: Option<Number>,
        art: Art,
    },
    Note(usize, usize, i32, String, String, String),
    Gap(i32),
    Begin(String, String),
    Branch(String, String),
    End,
    Activate(usize, bool, Option<String>),
    Destroy(usize),
    Divider(String),
}

#[derive(Default)]
struct Sequence {
    people: Vec<Person>,
    events: Vec<Event>,
    title: String,
    above: Vec<Heading>,
    below: Vec<Heading>,
    unsupported: Vec<String>,
    foot: bool,
    theme: Theme,
    together: std::collections::HashSet<usize>,
    teoz: bool,
    span_messages: bool,
    durations: Vec<(usize, usize, String)>,
    shades: std::collections::HashMap<usize, (Option<String>, Option<String>)>,
    groups: Vec<(usize, usize, String, String)>,
}

fn shade(value: &str) -> Option<String> {
    if let Some(color) = ink(value) {
        return Some(color.into());
    }
    let fields = value
        .strip_prefix("rgb(")?
        .strip_suffix(')')?
        .split(',')
        .map(|n| n.trim().parse::<u8>())
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if let [r, g, b] = fields.as_slice() {
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    } else {
        None
    }
}

fn plain(raw: &str) -> String {
    let mut s = raw.trim().trim_matches('"').replace("\\n", "\n");
    for (from, to) in [
        ("<br/>", "\n"),
        ("<br>", "\n"),
        ("<br />", "\n"),
        ("#9829;", "♥"),
        ("#infin;", "∞"),
        ("#59;", ";"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&amp;", "&"),
    ] {
        if s.contains(from) {
            s = s.replace(from, to)
        }
    }
    s
}

fn alias(raw: &str, mm: bool) -> (&str, &str) {
    if let Some((a, b)) = raw.split_once(" as ") {
        if mm || b.trim().starts_with('"') {
            (a.trim(), b.trim())
        } else {
            (b.trim(), a.trim())
        }
    } else {
        (raw, raw)
    }
}

fn attr<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    json.split(',').find_map(|pair| {
        let (k, v) = pair.split_once(':')?;
        (k.trim().trim_matches('"') == key).then(|| v.trim().trim_matches('"'))
    })
}

fn message_parts(s: &str) -> Option<(&str, &str, &str)> {
    let mut quote = false;
    let i = s.char_indices().find_map(|(i, c)| {
        if c == '"' {
            quote = !quote
        }
        (!quote
            && c == '-'
            && (s[i..].starts_with("--")
                || s[i..].starts_with("->")
                || s[i..].starts_with("-)")
                || s[i..].starts_with("-x")
                || s[i..].starts_with("-/")
                || s[i..].starts_with("-\\")
                || s[..i].ends_with(['<', '\\', '/'])))
        .then_some(i)
    })?;
    let mut left = s[..i].trim_end_matches(['<', '/', '\\']);
    if let Some((id, "o" | "x")) = left.rsplit_once(' ') {
        left = id;
    }
    if matches!(left, "[x" | "[o" | "?x" | "?o") {
        left = &left[..1]
    }
    let mut right = s[i..]
        .trim_start_matches('-')
        .trim_start_matches(['>', '/', '\\', ')']);
    if let Some(rest) = right.strip_prefix(['x', 'o'])
        && (rest.starts_with([' ', ']', '?'])
            || s[i..].starts_with("-x")
            || s[i..].starts_with("--x"))
    {
        right = rest
    }
    let arrow = &s[left.len()..s.len() - right.len()];
    if !arrow.contains(['<', '>', '/', '\\', ')', 'x']) {
        return None;
    }
    Some((left.trim(), arrow, right.trim()))
}

impl Sequence {
    fn frame_label(&mut self, n: usize, key: &str, word: &str, rest: &str) -> String {
        let marker = &word[key.len()..];
        let (color, text) = if key == "rect" {
            (rest, "")
        } else if rest.starts_with('#') {
            rest.split_once(char::is_whitespace).unwrap_or((rest, ""))
        } else {
            ("", rest)
        };
        let (badge, fill) = (shade(marker), shade(color));
        if (!marker.is_empty() && badge.is_none()) || (!color.is_empty() && fill.is_none()) {
            self.warn(n, "블록 배경색")
        }
        self.shades.insert(self.events.len(), (badge, fill));
        plain(text)
    }

    fn warn(&mut self, line: usize, kind: &str) {
        self.unsupported.push(format!("{line}행 · 시퀀스 {kind}"));
    }

    fn person(&mut self, id: &str, name: &str, actor: bool, line: usize) -> Result<usize, String> {
        let id = id.trim();
        if id.is_empty()
            || id.starts_with('"') != id.ends_with('"')
            || (!id.starts_with('"')
                && (id.contains(char::is_whitespace) || id.contains(['<', '>', '+', '!', '*'])))
        {
            return Err(format!("{line}행 · 올바른 참여자가 필요합니다."));
        }
        let id = id.trim_matches('"');
        if let Some(i) = self.people.iter().position(|p| p.id == id) {
            if !name.is_empty() {
                self.people[i].name = plain(name);
                self.people[i].icon = if actor { icon("actor") } else { None }
            }
            return Ok(i);
        }
        if self.people.len() >= 256 || id.is_empty() || id.len() > 2048 || name.len() > 4096 {
            return Err(format!("{line}행 · 참여자 수 또는 이름 길이를 확인하세요."));
        }
        self.people.push(Person {
            id: id.into(),
            name: plain(if name.is_empty() { id } else { name }),
            icon: if actor { icon("actor") } else { None },
            order: 0,
            paint: None,
            birth: false,
            spot: None,
            class: String::new(),
        });
        Ok(self.people.len() - 1)
    }

    fn parse(&mut self, mm: bool, src: &str) -> Result<(), String> {
        let mut lines = src.lines().enumerate().map(|(n, s)| (n + 1, s.trim()));
        let mut frames: Vec<(&str, usize)> = vec![];
        let mut groups = vec![];
        let mut calls: Vec<(usize, usize)> = vec![];
        let mut last = None;
        let mut numbering = Numbering::default();
        let mut anchors = std::collections::HashMap::new();
        let mut auto = false;
        let mut started = false;
        let mut done = false;
        let mut destroy = None;
        while let Some((n, raw)) = lines.next() {
            let mut s = raw.trim_start_matches('\u{feff}');
            if s.is_empty() || s.starts_with("%%") || s.starts_with('\'') {
                continue;
            }
            if s.starts_with("/'") {
                if !s.contains("'/") && !lines.any(|(_, t)| t.contains("'/")) {
                    return Err(format!("{n}행 · 주석을 닫아 주세요."));
                }
                continue;
            }
            if mm && s == "---" && !started {
                for (_, l) in lines.by_ref() {
                    if l == "---" {
                        break;
                    }
                    if let Some(title) = l.strip_prefix("title:") {
                        self.title = plain(title)
                    } else if !matches!(l, "config:" | "theme: default" | "look: classic" | "") {
                        self.warn(n, "문서 설정")
                    }
                }
                continue;
            }
            if (!mm && s.starts_with("@startuml")) || (mm && s == "sequenceDiagram") {
                if started {
                    return Err(format!("{n}행 · 한 번에 시퀀스 하나를 입력하세요."));
                }
                started = true;
                continue;
            }
            if done || !started {
                return Err(format!("{n}행 · 시퀀스 시작·종료를 확인하세요."));
            }
            if !mm && s == "@enduml" {
                done = true;
                continue;
            }
            if self.events.len() > 4096 {
                return Err(format!("{n}행 · 시퀀스가 너무 깁니다."));
            }
            if !mm && matches!(s, "!pragma teoz true" | "!pragma teoz false") {
                self.teoz = s.ends_with("true");
                continue;
            }
            if !mm
                && matches!(
                    s,
                    "!pragma sequenceMessageSpan true" | "!pragma sequenceMessageSpan false"
                )
            {
                self.span_messages = s.ends_with("true");
                continue;
            }
            if s.starts_with("/note ") {
                s = &s[1..];
                self.together.insert(self.events.len());
            }
            let mut align = None;
            if !mm
                && let Some((pos, tail)) = s.split_once(' ')
                && matches!(pos, "left" | "center" | "right")
                && (tail.starts_with("header") || tail.starts_with("footer"))
            {
                align = alignment(pos);
                s = tail
            }
            if let Some(rest) = s.strip_prefix("& ").or_else(|| s.strip_prefix("/ ")) {
                self.together.insert(self.events.len());
                s = rest.trim()
            }
            if let Some((name, rest)) = s.strip_prefix('{').and_then(|t| t.split_once('}')) {
                let rest = rest.trim();
                if name.is_empty() {
                    return Err(format!("{n}행 · 시간 앵커 이름이 필요합니다."));
                }
                if let Some(interval) = rest.strip_prefix("<->") {
                    let (to, body) = interval
                        .trim()
                        .strip_prefix('{')
                        .and_then(|t| t.split_once('}'))
                        .ok_or("시간 앵커 범위를 확인하세요.")?;
                    let from = *anchors.get(name).ok_or("시간 앵커 시작점이 없습니다.")?;
                    let target = *anchors.get(to).ok_or("시간 앵커 도착점이 없습니다.")?;
                    let label = plain(body.trim().trim_start_matches(':'));
                    if self.durations.len() >= 64 {
                        return Err("시간 앵커가 너무 많습니다.".into());
                    }
                    self.durations.push((from, target, label));
                    continue;
                }
                if rest.starts_with('<') {
                    self.warn(n, "시간 앵커");
                    continue;
                }
                if anchors.insert(name, self.events.len()).is_some() {
                    return Err(format!("{n}행 · 중복된 시간 앵커입니다."));
                }
                s = rest
            }
            let (word, rest) = s
                .split_once(char::is_whitespace)
                .map_or((s, ""), |(a, b)| (a, b.trim()));
            let key = word.split('#').next().unwrap_or_default();
            if !mm
                && matches!(
                    key,
                    "header"
                        | "footer"
                        | "legend"
                        | "caption"
                        | "mainframe"
                        | "header:"
                        | "footer:"
                )
            {
                let key = key.trim_end_matches(':');
                let content = if key == "legend" || rest.is_empty() {
                    multiline(&mut lines, key, n)?
                } else {
                    plain(rest)
                };
                if key == "mainframe" {
                    self.theme.frame = true
                }
                if key == "legend" {
                    align = rest.split_whitespace().find_map(alignment)
                }
                let content = Heading {
                    kind: key.into(),
                    content,
                    align,
                };
                if matches!(key, "header" | "mainframe") || key == "legend" && rest.contains("top")
                {
                    self.above.push(content)
                } else {
                    self.below.push(content)
                }
                continue;
            }
            if !mm && key == "url" {
                self.warn(n, "외부 링크");
                continue;
            }
            if !mm && key == "sprite" {
                let end = if rest.contains("<svg") {
                    "</svg>"
                } else if rest.ends_with('{') {
                    "}"
                } else {
                    return Err(format!("{n}행 · sprite 정의를 확인하세요."));
                };
                if !rest.ends_with(end) && !lines.any(|(_, l)| l.ends_with(end)) {
                    return Err(format!("{n}행 · sprite 종료가 필요합니다."));
                }
                self.warn(n, "사용자 sprite 그림");
                continue;
            }
            if !mm && matches!(key, "!procedure" | "!function") {
                let end = if key == "!function" {
                    "!endfunction"
                } else {
                    "!endprocedure"
                };
                if !lines.any(|(_, l)| l == end) {
                    return Err(format!("{n}행 · {end}가 필요합니다."));
                }
                self.warn(n, "전처리 함수 정의");
                continue;
            }
            if !mm && s.starts_with(['$', '%']) && s.contains('(') && s.ends_with(')') {
                self.warn(n, "전처리 함수 호출");
                continue;
            }
            if !mm
                && key == "scale"
                && let Some((w, h)) = rest.split_once('*')
                && let (Ok(w), Ok(h)) = (w.parse::<i32>(), h.parse::<i32>())
                && (1..=32768).contains(&w)
                && (1..=32768).contains(&h)
            {
                self.theme.bounds = Some((w, h));
                continue;
            }
            if !mm && matches!(s, "!option handwritten true" | "!option handwritten false") {
                self.theme.handwritten = s.ends_with("true");
                continue;
            }
            if let Some(setting) = s.strip_prefix("skinparam ") {
                if setting.eq_ignore_ascii_case("sequence {") {
                    let mut closed = false;
                    for (ln, line) in lines.by_ref() {
                        if line == "}" {
                            closed = true;
                            break;
                        }
                        if !self.theme.set(line) {
                            self.warn(ln, "사용자 스타일")
                        }
                    }
                    if !closed {
                        return Err(format!("{n}행 · 스타일을 닫아 주세요."));
                    }
                    continue;
                }
                if self.theme.set(setting) {
                    continue;
                }
            }
            if !mm && s == "!theme spacelab" {
                // The native palette is local. Keep the warning for the
                // upstream gradient and macro pack which are not imported.
                self.theme.background = Some("#ffffff".into());
                self.theme.property("root", "linecolor", "#446e9b");
                self.theme.property("root", "fontcolor", "#2d3e50");
                self.theme.property("element", "backgroundcolor", "#e9ecef");
                self.warn(n, "spacelab 색상 적용 · 그라데이션·매크로 제외");
                continue;
            }
            if mm && matches!(key, "link" | "links") {
                // Preserve the static menu labels but never place the target URL in SVG.
                if let Some((id, links)) = rest.split_once(':')
                    && let Some(p) = self.people.iter_mut().find(|p| p.id == id.trim())
                {
                    let titles = if key == "link" {
                        links
                            .split_once(" @ ")
                            .map(|(name, _)| vec![name.trim().to_owned()])
                            .unwrap_or_default()
                    } else {
                        serde_json::from_str::<std::collections::BTreeMap<String, String>>(links)
                            .map(|map| map.into_keys().collect())
                            .unwrap_or_default()
                    };
                    for title in titles {
                        if !title.is_empty()
                            && !title.contains("://")
                            && !title.chars().any(char::is_control)
                            && p.name.len() + title.len() <= 4090
                        {
                            p.name.push_str("\n↗ ");
                            p.name.push_str(&title);
                        }
                    }
                }
                self.warn(n, "외부 링크 이동 제외");
                continue;
            }
            if s == "hide unlinked" {
                self.theme.hide_unlinked = true;
                continue;
            }
            if s == "<style>" {
                self.style_block(&mut lines, n)?;
                continue;
            }
            if s.starts_with("skinparam") {
                self.warn(n, "사용자 스타일");
                if s.ends_with('{') && !lines.any(|(_, l)| l == "}") {
                    return Err(format!("{n}행 · 스타일을 닫아 주세요."));
                }
                continue;
            }
            if s.starts_with('!')
                || matches!(
                    key,
                    "link"
                        | "links"
                        | "header"
                        | "footer"
                        | "ignore"
                        | "hide"
                        | "show"
                        | "mainframe"
                        | "scale"
                )
            {
                if s == "hide footbox" {
                    self.foot = false
                } else {
                    self.warn(n, key)
                }
                continue;
            }
            if key == "title" {
                self.title = if rest.is_empty() {
                    multiline(&mut lines, "title", n)?
                } else {
                    plain(rest)
                };
                continue;
            }
            if key == "autonumber" {
                if !numbering.configure(rest)? {
                    self.warn(n, "사용자 번호 형식")
                }
                continue;
            }
            if key == "autoactivate" {
                auto = rest == "on";
                continue;
            }
            if matches!(
                key,
                "alt"
                    | "opt"
                    | "loop"
                    | "par"
                    | "critical"
                    | "break"
                    | "group"
                    | "partition"
                    | "rect"
                    | "box"
            ) {
                if frames.len() >= 32 {
                    return Err(format!("{n}행 · 중첩 블록이 너무 많습니다."));
                }
                if key == "box" {
                    let (label, paint) = if let Some((label, color)) = rest.rsplit_once(" #") {
                        (label, ink(&rest[label.len() + 1..]).or_else(|| ink(color)))
                    } else if let Some((color, label)) = rest.split_once(' ')
                        && let Some(paint) = ink(color)
                    {
                        (label, Some(paint))
                    } else {
                        (rest, None)
                    };
                    if rest.contains('#') && paint.is_none() {
                        self.warn(n, "참여자 그룹 색상")
                    }
                    groups.push((
                        self.people.len(),
                        plain(label),
                        paint.unwrap_or("#e7eef7").to_owned(),
                    ));
                } else {
                    let text = self.frame_label(n, key, word, rest);
                    self.events.push(Event::Begin(key.into(), text));
                }
                frames.push((key, n));
                continue;
            }
            if matches!(key, "else" | "and" | "option") {
                if !matches!(
                    (frames.last().map(|f| f.0), key),
                    (Some("alt" | "par"), "else")
                        | (Some("par"), "and")
                        | (Some("critical"), "option")
                ) {
                    return Err(format!("{n}행 · {key}의 상위 블록을 확인하세요."));
                }
                let text = self.frame_label(n, key, word, rest);
                self.events.push(Event::Branch(key.into(), text));
                continue;
            }
            if key == "end" {
                let Some((parent, _)) = frames.pop() else {
                    return Err(format!("{n}행 · 대응하는 블록이 없습니다."));
                };
                if !rest.is_empty() && rest != parent {
                    return Err(format!("{n}행 · {parent} 블록의 종료를 확인하세요."));
                }
                if parent != "box" {
                    self.events.push(Event::End)
                } else if let Some((start, label, fill)) = groups.pop() {
                    if start >= self.people.len() {
                        self.warn(n, "빈 그룹")
                    } else {
                        self.groups.push((start, self.people.len(), label, fill))
                    }
                }
                continue;
            }
            if key == "newpage"
                || s.starts_with("==")
                || s.starts_with("...")
                || s.starts_with("||")
            {
                if s.starts_with("||") && s.ends_with("||") {
                    let digits = s.trim_matches('|');
                    let space = if digits.is_empty() {
                        24
                    } else {
                        digits
                            .parse::<i32>()
                            .ok()
                            .filter(|v| (0..=10000).contains(v))
                            .ok_or("여백 크기를 확인하세요.")?
                    };
                    self.events.push(Event::Gap(space));
                    continue;
                }
                if matches!(key, "newpage") || s.starts_with("||") {
                    self.warn(n, "페이지·여백 설정")
                }
                self.events.push(Event::Divider(plain(s.trim_matches('='))));
                continue;
            }
            if matches!(key, "activate" | "deactivate" | "destroy") {
                let (id, color) = rest.split_once(" #").unwrap_or((rest, ""));
                let paint = if color.is_empty() {
                    None
                } else {
                    ink(&rest[id.len() + 1..]).map(str::to_owned)
                };
                if !color.is_empty() && paint.is_none() {
                    self.warn(n, "활성화 색상")
                }
                let p = self.person(id, "", false, n)?;
                if key == "destroy" {
                    if mm {
                        destroy = Some(p)
                    } else {
                        self.events.push(Event::Destroy(p))
                    }
                    calls.retain(|&(_, b)| b != p);
                } else if key == "activate" {
                    let caller = last.map_or(p, |(from, _)| from);
                    calls.push((caller, p));
                    self.events.push(Event::Activate(p, true, paint));
                } else {
                    let idx = calls
                        .iter()
                        .rposition(|&(_, b)| b == p)
                        .ok_or_else(|| format!("{n}행 · 비활성화할 호출이 없습니다."))?;
                    calls.remove(idx);
                    self.events.push(Event::Activate(p, false, None));
                }
                continue;
            }
            if matches!(key, "note" | "Note" | "hnote" | "rnote" | "ref") {
                let (where_, body) = match rest.split_once(':') {
                    Some((location, msg)) => (location, plain(msg)),
                    None => (rest, multiline(&mut lines, key, n)?),
                };
                let note_color = where_.find(" #").and_then(|i| ink(&where_[i + 1..]));
                if where_.contains(" #") && note_color.is_none() {
                    self.warn(n, "메모 색상")
                }
                let where_ = where_.split(" #").next().unwrap().trim();
                let (side, who) = where_.split_once(' ').unwrap_or((where_, ""));
                let who = who.trim_start_matches("of ");
                let (a, b) = if who.is_empty() {
                    if side == "across" {
                        (0, self.people.len().saturating_sub(1))
                    } else {
                        last.ok_or_else(|| format!("{n}행 · 메모 대상이 없습니다."))?
                    }
                } else {
                    let (a, b) = who.split_once(',').unwrap_or((who, who));
                    (self.person(a, "", false, n)?, self.person(b, "", false, n)?)
                };
                self.events.push(Event::Note(
                    a,
                    b,
                    match side {
                        "left" => -1,
                        "right" => 1,
                        _ => 0,
                    },
                    numbering.interpolate(&body)?,
                    key.to_string(),
                    note_color
                        .or(self.theme.note.as_deref())
                        .unwrap_or(if key == "ref" { "#eef5ff" } else { "#fff7d6" })
                        .to_owned(),
                ));
                continue;
            }
            if matches!(
                key,
                "participant"
                    | "actor"
                    | "boundary"
                    | "control"
                    | "entity"
                    | "database"
                    | "collections"
                    | "queue"
                    | "create"
            ) {
                let (kind, mut spec) = if key == "create" {
                    rest.split_once(' ').unwrap_or(("participant", rest))
                } else {
                    (key, rest)
                };
                let mut typ = kind;
                let mut attr_name = None;
                if let Some((id, attrs)) = spec.split_once("@{") {
                    let Some((attrs, tail)) = attrs.split_once('}') else {
                        return Err(format!("{n}행 · 참여자 속성을 닫아 주세요."));
                    };
                    typ = attr(attrs, "type").unwrap_or(typ);
                    attr_name = tail
                        .trim()
                        .strip_prefix("as ")
                        .or_else(|| attr(attrs, "alias"));
                    spec = id.trim()
                }
                if typ != "participant" && icon(typ).is_none() {
                    self.warn(n, "참여자 모양")
                }
                let mut order = 0;
                if let Some((left, r)) = spec.split_once(" order ") {
                    order = r
                        .parse()
                        .map_err(|_| format!("{n}행 · 표시 순서를 확인하세요."))?;
                    spec = left
                }
                let mut paint = None;
                let mut stereotype = String::new();
                let mut class = String::new();
                let mut spot = None;
                if let Some(i) = spec.rfind(" #")
                    && !spec[i + 1..].contains('"')
                {
                    paint = self.theme.background_paint(&spec[i + 1..]);
                    if paint.is_none() {
                        self.warn(n, "참여자 색상")
                    }
                    spec = spec[..i].trim()
                }
                if let Some((head, tag)) = spec.split_once("<<") {
                    let (mut value, tail) =
                        tag.split_once(">>").ok_or("스테레오타입을 닫아 주세요.")?;
                    if !tail.trim().is_empty() {
                        self.warn(n, "참여자 스타일")
                    }
                    if let Some((attr, label)) = value
                        .trim()
                        .strip_prefix('(')
                        .and_then(|s| s.split_once(')'))
                    {
                        if let Some((symbol, color)) = attr.split_once(',')
                            && let Some(color) = ink(color)
                        {
                            spot = Some((symbol.trim().to_string(), color.to_string()))
                        } else {
                            self.warn(n, "참여자 기호")
                        }
                        value = label;
                    }
                    if !value.trim().is_empty() {
                        class = format!(".{}", value.trim().to_ascii_lowercase());
                        stereotype = if self.theme.raw_quotes {
                            format!("<<{}>>", value.trim())
                        } else {
                            format!("«{}»", value.trim())
                        }
                    }
                    spec = head.trim()
                }
                let extra = if let Some(id) = spec.strip_suffix(" [") {
                    spec = id;
                    // Multiline participant labels use the same Creole line
                    // renderer as title blocks, without loading external media.
                    Some(multiline(&mut lines, "]", n)?)
                } else {
                    None
                };
                let (id, label) = alias(spec, mm);
                let i = self.person(
                    id,
                    extra.as_deref().or(attr_name).unwrap_or(label),
                    typ == "actor",
                    n,
                )?;
                let person = &mut self.people[i];
                person.order = order;
                person.icon = icon(typ);
                person.birth = key == "create";
                person.paint = paint;
                person.spot = spot;
                person.class = class;
                if !stereotype.is_empty() {
                    person.name = if self.theme.stereotype_bottom {
                        format!("{}\n{stereotype}", person.name)
                    } else {
                        format!("{stereotype}\n{}", person.name)
                    }
                }
                continue;
            }
            let mut start = false;
            let stop;
            let mut remove = false;
            let mut art = Art::default();
            let mut activation_color = None;
            let mut create = false;
            let (a, b, body, dotted, tip, both) = if key == "return" {
                let (a, b) = calls
                    .last()
                    .copied()
                    .or(last)
                    .ok_or_else(|| format!("{n}행 · 반환할 호출이 없습니다."))?;
                stop = true;
                (b, a, plain(rest), true, "open", false)
            } else {
                let (raw, body) = s.split_once(':').unwrap_or((s, ""));
                let mut head = raw.trim().to_string();
                if let Some(i) = head.find("[#")
                    && let Some(j) = head[i..].find(']')
                {
                    art.paint = ink(&head[i + 1..i + j]).map(str::to_owned);
                    if art.paint.is_none() {
                        self.warn(n, "화살표 색상")
                    }
                    head.replace_range(i..=i + j, "")
                }
                if let Some(i) = head.find('(')
                    && let Some(j) = head[i..].find(')')
                    && head[i + 1..i + j].parse::<u32>().is_ok()
                {
                    art.delay = head[i + 1..i + j]
                        .parse::<i32>()
                        .ok()
                        .filter(|n| *n <= 10000)
                        .ok_or("지연 길이가 너무 큽니다.")?;
                    head.replace_range(i..=i + j, "")
                }
                let Some((a, arrow, b)) = message_parts(&head) else {
                    return Err(format!("{n}행 · 메시지 화살표와 참여자를 확인하세요."));
                };
                let mut a = a.trim_end_matches("()");
                let mut b = b.trim_start_matches("()");
                if let Some(i) = b.find(" #") {
                    activation_color = ink(&b[i + 1..]).map(str::to_owned);
                    if activation_color.is_none() {
                        self.warn(n, "메시지 색상")
                    }
                    b = b[..i].trim()
                }
                if mm {
                    start = b.starts_with('+');
                    stop = b.starts_with('-');
                    b = b.strip_prefix(['+', '-']).unwrap_or(b).trim()
                } else {
                    start = b.ends_with("++");
                    stop = b.ends_with("--") || b.ends_with("--++");
                    remove = b.ends_with("!!");
                    create = b.ends_with("**");
                    for suffix in ["--++", "++", "--", "!!", "**"] {
                        if let Some(t) = b.strip_suffix(suffix) {
                            b = t.trim();
                            break;
                        }
                    }
                }
                let both = arrow.contains('<') && arrow.contains('>');
                if (!both && arrow.contains('<')) || arrow.starts_with(['\\', '/']) {
                    std::mem::swap(&mut a, &mut b)
                }
                let endpoint = |s: &str| {
                    if matches!(s, "[" | "]" | "?") {
                        s.chars().next().unwrap()
                    } else {
                        ' '
                    }
                };
                art.start_boundary = endpoint(a);
                art.end_boundary = endpoint(b);
                let left = arrow.trim_start().chars().next().unwrap_or(' ');
                let right = arrow.trim_end().chars().next_back().unwrap_or(' ');
                art.first = if head.contains("()-") { 'o' } else { left };
                art.last = if head.contains(">()") { 'o' } else { right };
                art.half = if arrow.contains('/') {
                    '/'
                } else if arrow.contains('\\') {
                    '\\'
                } else {
                    ' '
                };
                if activation_color.is_some() && !start && !auto {
                    art.paint = activation_color.take()
                }
                let mut participant = |x: &str| {
                    let (id, label) = alias(x, mm);
                    self.person(id, if id == label { "" } else { label }, false, n)
                };
                (
                    participant(a)?,
                    participant(b)?,
                    plain(body),
                    arrow.contains("--"),
                    if mm && matches!(arrow, "->" | "-->") {
                        "none"
                    } else if mm && arrow.ends_with('x') {
                        "cross"
                    } else if mm && arrow.ends_with(')') || !mm && arrow.contains(">>") {
                        "open"
                    } else {
                        "arrow"
                    },
                    both,
                )
            };
            if create {
                self.people[b].birth = true
            }
            let body = if self.theme.wrap > 0 {
                let mut wrapped = String::new();
                for (i, row) in body.lines().enumerate() {
                    if i > 0 {
                        wrapped.push('\n')
                    }
                    for (j, ch) in row.chars().enumerate() {
                        if j > 0 && j % self.theme.wrap == 0 {
                            wrapped.push('\n')
                        }
                        wrapped.push(ch)
                    }
                }
                wrapped
            } else {
                body
            };
            let number = numbering.advance()?;
            let body = numbering.interpolate(&body)?;
            self.events.push(Event::Message {
                a,
                b,
                body,
                dotted,
                tip,
                both,
                number,
                art,
            });
            last = Some((a, b));
            if stop {
                if let Some(i) = calls.iter().rposition(|&(_, who)| who == a) {
                    calls.remove(i);
                    self.events.push(Event::Activate(a, false, None))
                } else if mm {
                    return Err(format!("{n}행 · 활성화되지 않은 참여자입니다."));
                }
            }
            if start || (auto && !stop && !dotted && !remove && !s.contains("**")) {
                calls.push((a, b));
                self.events.push(Event::Activate(b, true, activation_color))
            }
            if let Some(id) = destroy.take().or(remove.then_some(b)) {
                self.events.push(Event::Destroy(id))
            }
        }
        if let Some((_, line)) = frames.last() {
            return Err(format!("{line}행 · end로 블록을 닫아 주세요."));
        }
        if !mm && !done {
            return Err("@enduml로 시퀀스를 닫아 주세요.".into());
        }
        if self.people.is_empty() || destroy.is_some() {
            return Err("참여자와 메시지를 확인하세요.".into());
        }
        Ok(())
    }
}

fn multiline<'a>(
    lines: &mut impl Iterator<Item = (usize, &'a str)>,
    tag: &str,
    n: usize,
) -> Result<String, String> {
    let mut all = vec![];
    let end = format!("end {tag}");
    let short = format!("end{tag}");
    for (_, s) in lines {
        if s == end || s == short || (tag == "]" && s == "]") {
            return Ok(plain(&all.join("\n")));
        }
        all.push(s)
    }
    Err(format!("{n}행 · {tag} 종료가 필요합니다."))
}

pub(super) fn width(s: &str) -> i32 {
    s.lines()
        .map(|line| {
            line.chars()
                .map(|c| if c.is_ascii() { 8 } else { 15 })
                .sum()
        })
        .max()
        .unwrap_or(0)
}

fn height(s: &str) -> i32 {
    s.lines().count().max(1) as i32 * 20
}

fn emphasize(mut line: &str) -> String {
    let mut result = String::new();
    while let Some((i, mark, attr)) = [
        ("**", r#"font-weight="700""#),
        ("__", r#"text-decoration="underline""#),
        ("//", r#"font-style="italic""#),
        ("--", r#"text-decoration="line-through""#),
        (
            "~~",
            r#"text-decoration="underline" style="text-decoration-style:wavy""#,
        ),
        (r#""""#, r#"font-family="monospace""#),
    ]
    .iter()
    .filter_map(|&(mark, attr)| line.find(mark).map(|i| (i, mark, attr)))
    .min_by_key(|v| v.0)
    {
        let tail = &line[i + 2..];
        let Some((body, rest)) = tail.split_once(mark) else {
            break;
        };
        result.push_str(&escape(&line[..i]));
        write!(result, r#"<tspan {attr}>{}</tspan>"#, escape(body)).unwrap();
        line = rest
    }
    result.push_str(&escape(line));
    result
}

fn label(svg: &mut String, x: i32, y: i32, s: &str, bold: bool) {
    let weight = if bold { 600 } else { 400 };
    for (i, line) in s.lines().enumerate() {
        let y = y + i as i32 * 20;
        let w = width(line) + 4;
        let _ = write!(
            svg,
            r#"<text x="{x}" y="{}" font-weight="{weight}" data-flow-box="{} {y} {w} 20">{}</text>"#,
            y + 15,
            x - w / 2,
            emphasize(line)
        );
    }
}

fn icon(kind: &str) -> Option<&'static str> {
    match kind {
        "actor" => {
            Some(r#"<circle cy="3" r="7"/><path d="M0 10V26M-13 16H13M-10 36L0 26L10 36"/>"#)
        }
        "database" => {
            Some(r#"<ellipse cy="2" rx="19" ry="6"/><path d="M-19 2V27A19 6 0 0 0 19 27V2"/>"#)
        }
        "control" => Some(r#"<circle cy="17" r="15"/><path d="M4 -3L-4 2L4 8"/>"#),
        "boundary" => Some(r#"<circle cx="6" cy="16" r="15"/><path d="M-21 2V30M-21 16H-9"/>"#),
        "entity" => Some(r#"<circle cy="15" r="15"/><path d="M-17 32H17"/>"#),
        "collections" => {
            Some(r#"<rect x="-20" y="5" width="36" height="28"/><path d="M-15 5V0H21V28H16"/>"#)
        }
        "queue" => Some(
            r#"<ellipse cx="17" cy="16" rx="6" ry="15"/><path d="M17 1H-17A6 15 0 0 0 -17 31H17"/>"#,
        ),
        _ => None,
    }
}

fn person(svg: &mut String, p: &Person, x: i32, y: i32, h: i32, theme: &Theme) {
    let style = theme.person_style(p);
    let w = (style.width(&p.name) + 40).max(130);
    let mid = y + h / 2 - style.height(&p.name) / 2;
    let _ = write!(svg, r#"<g class="participant">"#);
    if let Some(symbol) = p.icon {
        let cy = mid - 14;
        let symbol = if p.icon == icon("actor") {
            match theme.actor_style.as_str() {
                "awesome" => {
                    r#"<circle cy="3" r="8" fill="currentColor"/><path d="M-17 31Q-17 13 0 13Q17 13 17 31Z" fill="currentColor"/>"#
                }
                "hollow" => {
                    r#"<circle cy="3" r="7"/><path d="M-5 12L-15 20 -12 23 -5 18 -7 35 -2 35 0 23 2 35 7 35 5 18 12 23 15 20 5 12Z"/>"#
                }
                _ => symbol,
            }
        } else {
            symbol
        };
        let stroke = style
            .line
            .as_deref()
            .or(theme.actor_stroke.as_deref())
            .unwrap_or("#274565");
        let fill = p
            .paint
            .as_deref()
            .or(style.fill.as_deref())
            .or(theme.actor.as_deref())
            .unwrap_or("none");
        let _ = write!(
            svg,
            r##"<g transform="translate({x} {cy})" stroke="{stroke}" stroke-width="2" fill="{fill}" color="{stroke}">{symbol}</g>"##
        );
        style.draw(svg, x, mid + 26, &p.name, true);
    } else {
        let fill = p
            .paint
            .as_deref()
            .or(style.fill.as_deref())
            .or(theme.participant.as_deref())
            .unwrap_or("#e9f1ff");
        let border = style
            .line
            .as_deref()
            .or(theme.participant_stroke.as_deref())
            .unwrap_or("#4774b2");
        let radius = theme.radius.unwrap_or(9);
        let _ = write!(
            svg,
            r##"<rect x="{}" y="{y}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="{border}"/>"##,
            x - w / 2
        );
        if let Some((glyph, paint)) = &p.spot {
            let spot = x - w / 2 + 7;
            write!(
                svg,
                r#"<circle cx="{spot}" cy="{}" r="11" fill="{paint}"/>"#,
                mid + 10
            )
            .unwrap();
            label(svg, spot, mid, glyph, true);
        }
        if theme.underline {
            svg.push_str("<g text-decoration=\"underline\">")
        }
        style.draw(svg, x, mid, &p.name, true);
        if theme.underline {
            svg.push_str("</g>")
        }
    }
    svg.push_str("</g>");
}

fn bar(svg: &mut String, x: i32, depth: usize, start: i32, end: i32, fill: &str) {
    let _ = write!(
        svg,
        r##"<rect class="activation" x="{}" y="{start}" width="12" height="{}" fill="{fill}" stroke="#4673a7"/>"##,
        x - 6 + depth as i32 * 6,
        (end - start).max(12)
    );
}

impl Sequence {
    fn draw(self, mut registry: Option<&mut super::sprites::Registry>) -> Result<Output, String> {
        let mut captions = Vec::with_capacity(self.events.len());
        let count = self.people.len();
        let arrow = self.theme.styled("arrow");
        let life_style = self.theme.styled("lifeline");
        let mut heading = self.theme.styled("title");
        let header = self
            .people
            .iter()
            .map(|p| {
                self.theme.person_style(p).height(&p.name) + if p.icon.is_some() { 56 } else { 22 }
            })
            .max()
            .unwrap_or(48)
            .max(48);
        let mut spacing = self
            .people
            .iter()
            .map(|p| self.theme.person_style(p).width(&p.name) + 70)
            .max()
            .unwrap_or(0)
            .max(200);
        spacing += self.theme.padding + self.theme.box_padding * 2;
        let mut margin = spacing / 2;
        let mut depth = 0;
        let mut max_depth = 0;
        for ev in &self.events {
            let caption = if let Event::Message { body, .. } = ev
                && let Some(reg) = registry.as_deref_mut()
            {
                reg.caption(body)?
            } else {
                None
            };
            let message_width =
                |body: &str| caption.as_ref().map_or_else(|| arrow.width(body), |c| c.w);
            match ev {
                Event::Message {
                    a, b, body, number, ..
                } => {
                    let num_width = number.as_ref().map_or(0, |n| width(&n.text) + 22);
                    if self.span_messages {
                        margin = margin.max(message_width(body) / 2 + num_width + 20);
                    } else {
                        spacing = spacing.max(message_width(body) + 96 + 2 * num_width);
                    }
                    if a == b {
                        margin = margin.max(message_width(body) + 92)
                    }
                }
                Event::Note(_, _, side, s, ..) => {
                    spacing = spacing.max(width(s) + 74);
                    margin = margin.max(if *side == 0 {
                        width(s) / 2 + 30
                    } else {
                        width(s) + 65
                    });
                }
                Event::Begin(_, s) => {
                    depth += 1;
                    max_depth = max_depth.max(depth);
                    margin = margin.max(width(s) / 2 + 76);
                }
                Event::Branch(_, s) | Event::Divider(s) => margin = margin.max(width(s) / 2 + 76),
                Event::End => depth -= 1,
                _ => {}
            }
            captions.push(caption);
        }
        for s in self.above.iter().chain(&self.below) {
            margin = margin.max(self.theme.styled(&s.kind).full_width(&s.content) / 2 + 30)
        }
        margin = margin.max(heading.full_width(&self.title) / 2 + 20) + max_depth * 10 + 24;
        let interval_space = self
            .durations
            .iter()
            .map(|(_, _, s)| width(s) + 54)
            .sum::<i32>();
        let w = (count as i32 - 1)
            .checked_mul(spacing)
            .and_then(|n| n.checked_add(margin * 2 + interval_space))
            .filter(|v| *v <= i32::MAX / 2)
            .ok_or("시퀀스 너비가 너무 큽니다.")?;
        let mut order: Vec<_> = (0..count).collect();
        order.sort_by_key(|&i| self.people[i].order);
        let mut positions = vec![0; count];
        for (j, i) in order.into_iter().enumerate() {
            positions[i] = margin + j as i32 * spacing
        }
        let at = |i: usize| positions[i];
        let mut fg = String::new();
        let mut bg = String::new();
        let mut boxes = vec![];
        let mut sections: Vec<(i32, usize)> = vec![];
        let mut fills = vec![];
        let mut delays = vec![];
        let mut finish_section = |start: i32, index: usize, left: i32, end: i32| {
            if let Some((_, Some(fill))) = self.shades.get(&index) {
                fills.push((index,format!(r#"<rect class="fragment-fill" x="{left}" y="{start}" width="{}" height="{}" fill="{fill}" fill-opacity=".65"/>"#,w-2*left,end-start)))
            }
        };
        let mut active = vec![Vec::<(i32, &str)>::new(); count];
        let mut born = vec![None; count];
        let mut linked = vec![false; count];
        let mut title_y = 12;
        for s in self.above {
            title_y += self
                .theme
                .styled(&s.kind)
                .heading(&mut fg, w, title_y, &s.content, false, s.align)
                + 6
        }
        let top = title_y - 12
            + self.groups.len() as i32 * 28
            + if self.title.is_empty() {
                22
            } else {
                heading.heading(&mut fg, w, title_y, &self.title, true, None) + 46
            };
        let mut y = top + header + 20;
        let mut last = y;
        let mut destroyed = vec![None; count];
        let mut previous = y;
        let mut resume = y;
        let mut event_y = vec![0; self.events.len()];
        // Parallel Teoz calls start at the same instant even when their captions differ in height.
        let mut line_pad = vec![0; self.events.len()];
        if self.teoz {
            let mut start = 0;
            while start < self.events.len() {
                let mut end = start + 1;
                while self.together.contains(&end) && end < self.events.len() {
                    end += 1
                }
                let caption_h = |i: usize| match &self.events[i] {
                    Event::Message { body, .. } => captions[i]
                        .as_ref()
                        .map_or_else(|| arrow.height(body), |c| c.h),
                    _ => 0,
                };
                let tallest = (start..end).map(caption_h).max().unwrap_or(0);
                for (i, pad) in line_pad.iter_mut().enumerate().take(end).skip(start) {
                    let h = caption_h(i);
                    if h > 0 {
                        *pad = tallest - h
                    }
                }
                start = end
            }
        }
        for (idx, (ev, caption)) in self.events.iter().zip(captions).enumerate() {
            if self.together.contains(&idx) {
                y = previous
            } else {
                previous = y
            }
            y += line_pad[idx];
            event_y[idx] = y;
            match ev {
                Event::Gap(space) => y += space,
                Event::Message {
                    a,
                    b,
                    body,
                    dotted,
                    tip,
                    both,
                    number,
                    art,
                } => {
                    linked[*a] = true;
                    linked[*b] = true;
                    let mut x = at(*a);
                    let mut z = at(*b);
                    x = match art.start_boundary {
                        '[' => 18,
                        ']' => w - 18,
                        '?' => z - spacing / 2,
                        _ => x,
                    };
                    z = match art.end_boundary {
                        '[' => 18,
                        ']' => w - 18,
                        '?' => x + spacing / 2,
                        _ => z,
                    };
                    let spawning = self.people[*b].birth && born[*b].is_none();
                    if spawning {
                        born[*b] = Some(y);
                        z -= (z - x).signum()
                            * ((self
                                .theme
                                .person_style(&self.people[*b])
                                .width(&self.people[*b].name)
                                + 40)
                                .max(130)
                                / 2);
                    }
                    let paint = art
                        .paint
                        .as_deref()
                        .or(arrow.line.as_deref())
                        .or(self.theme.arrow.as_deref())
                        .unwrap_or("#304a6b");
                    let weight = self.theme.thickness.map_or(1.6, f64::from);
                    let tip = if self.theme.strict && *tip == "arrow" && *dotted {
                        &"open"
                    } else {
                        tip
                    };
                    let special = self.theme.strict
                        || art.half == '/'
                        || art.half == '\\'
                        || matches!(art.last, 'x' | 'o')
                        || paint != "#304a6b";
                    let end = if *tip == "none" || special {
                        String::new()
                    } else {
                        format!(r#" marker-end="url(#flow-{tip})""#)
                    };
                    let start = if *both {
                        r#" marker-start="url(#flow-arrow)""#
                    } else {
                        ""
                    };
                    let dash = if *dotted {
                        r#" stroke-dasharray="7 4""#
                    } else {
                        ""
                    };
                    let body_width = caption.as_ref().map_or_else(|| arrow.width(body), |c| c.w);
                    let center = if x == z {
                        x + body_width / 2 + 56
                    } else {
                        match self.theme.align {
                            -1 => x.min(z) + body_width / 2 + 12,
                            1 => x.max(z) - body_width / 2 - 12,
                            2 => x + (z - x).signum() * (body_width / 2 + 12),
                            _ => (x + z) / 2,
                        }
                    };
                    fg.push_str(r#"<g class="message">"#);
                    let below = self.theme.response_below && (x > z || *dotted);
                    let label_height =
                        caption.as_ref().map_or_else(|| arrow.height(body), |c| c.h) + 7;
                    let label_y = if below {
                        y + 7 + art.delay + if x == z { 26 } else { 0 }
                    } else {
                        y
                    };
                    if let Some(c) = &caption {
                        c.draw(&mut fg, center, label_y);
                    } else {
                        arrow.draw(&mut fg, center, label_y, body, false);
                    }
                    if let Some(n) = number {
                        let number = n.text.as_str();
                        let nx = center - body_width / 2 - 20 - width(number) / 2;
                        let _ = write!(
                            fg,
                            r##"<rect x="{}" y="{}" width="{}" height="22" rx="10" fill="#cfddff"/>"##,
                            nx - width(number) / 2 - 8,
                            label_y - 1,
                            width(number) + 16
                        );
                        write!(fg,r#"<g class="autonumber" fill="{}" font-style="{}" text-decoration="{}">"#,n.color.as_deref().unwrap_or("#193650"),if n.italic{"italic"}else{"normal"},if n.underline{"underline"}else{"none"}).unwrap();
                        label(&mut fg, nx, label_y, number, n.bold || n.color.is_none());
                        fg.push_str("</g>");
                    }
                    if !below {
                        y += label_height
                    }
                    let base = y;
                    event_y[idx] = base;
                    let path = if x == z {
                        y += 26 + art.delay;
                        format!("M{x} {base}h52v{}h-52", 26 + art.delay)
                    } else {
                        y += art.delay;
                        format!("M{x} {base}L{z} {y}")
                    };
                    write!(fg,r#"<path d="{path}" fill="none" stroke="{paint}" stroke-width="{weight}"{dash}{start}{end}/>"#).unwrap();
                    let dir = if x < z { 1 } else { -1 };
                    if special && *tip != "none" && art.last != 'x' {
                        let dx = -11 * dir;
                        let wing = if art.half == '/' { 6 } else { -6 };
                        let suffix = if matches!(art.half, '/' | '\\') {
                            String::new()
                        } else {
                            format!(" L{} {}", z + dx, y - wing)
                        };
                        let fill = if *tip == "open" { "none" } else { paint };
                        write!(fg,r#"<path d="M{} {} L{z} {y}{suffix}" fill="{fill}" stroke="{paint}" stroke-width="{weight}"/>"#,z+dx,y+wing).unwrap()
                    }
                    for (mark, px, py) in [(art.first, x, base), (art.last, z, y)] {
                        match mark{
                            'x'=>write!(fg,r#"<path d="M{px} {py}m-6 -6l12 12m-12 0l12 -12" stroke="{paint}" stroke-width="2" fill="none"/>"#).unwrap(),
                            'o'=>write!(fg,r#"<circle cx="{px}" cy="{py}" r="5" stroke="{paint}" fill="white" stroke-width="2"/>"#).unwrap(),
                            _=>()
                        }
                    }
                    fg.push_str("</g>");
                    last = y;
                    y += 21;
                    if below {
                        y += label_height
                    }
                    if spawning {
                        y = y.max(born[*b].unwrap() + header + 12)
                    }
                }
                Event::Activate(i, on, tint) => {
                    if *on {
                        active[*i].push((
                            last,
                            tint.as_deref()
                                .or(life_style.fill.as_deref())
                                .unwrap_or("#bfd9ff"),
                        ))
                    } else if let Some((start, fill)) = active[*i].pop() {
                        bar(&mut bg, at(*i), active[*i].len(), start, last, fill)
                    }
                }
                Event::Destroy(i) => {
                    let x = at(*i);
                    destroyed[*i] = Some(last);
                    let _ = write!(
                        fg,
                        r##"<path class="destroy" d="M{} {}l20 20m0 -20l-20 20" stroke="#ba383d" stroke-width="3"/>"##,
                        x - 10,
                        last - 10
                    );
                }
                Event::Note(a, b, side, s, kind, paint) => {
                    let nw = (width(s) + 30).max(64);
                    let nh = height(s) + 20;
                    let x = match side {
                        -1 => at(*a).min(at(*b)) - nw / 2 - 20,
                        1 => at(*a).max(at(*b)) + nw / 2 + 20,
                        _ => (at(*a) + at(*b)) / 2,
                    };
                    let left = x - nw / 2;
                    let edge = left + nw;
                    let bottom = y + nh;
                    if kind == "hnote" {
                        write!(fg,r##"<path class="note" d="M{left} {} L{} {y} H{} L{edge} {} L{} {bottom} H{} Z" fill="{paint}" stroke="#c4a648"/>"##,y+nh/2,left+12,edge-12,y+nh/2,edge-12,left+12).unwrap()
                    } else {
                        let radius = if kind == "rnote" || kind == "ref" {
                            0
                        } else {
                            4
                        };
                        write!(fg,r##"<rect class="note" x="{left}" y="{y}" width="{nw}" height="{nh}" fill="{paint}" stroke="#c4a648" rx="{radius}"/>"##).unwrap();
                        if kind == "ref" {
                            label(&mut fg, left + 12, y - 14, "ref", true)
                        }
                    }
                    label(&mut fg, x, y + 10, s, false);
                    y += nh + 18;
                }
                Event::Begin(key, s) | Event::Branch(key, s) => {
                    let branch = matches!(ev, Event::Branch(..));
                    if !branch {
                        boxes.push(y)
                    }
                    let left = 6 + boxes.len() as i32 * 10;
                    if branch && let Some((start, index)) = sections.pop() {
                        finish_section(start, index, left, y)
                    }
                    sections.push((y, idx));
                    if key == "rect" {
                        y += 10;
                        continue;
                    }
                    if branch {
                        let _ = write!(
                            fg,
                            r##"<path d="M{left} {y}H{}" stroke="#61748c" stroke-dasharray="5 4"/>"##,
                            w - left
                        );
                    }
                    let kw = width(key) + 30;
                    let badge = self
                        .shades
                        .get(&idx)
                        .and_then(|(head, _)| head.as_deref())
                        .unwrap_or("#e0eafa");
                    let _ = write!(
                        fg,
                        r##"<rect x="{left}" y="{y}" width="{kw}" height="28" fill="{badge}" rx="4"/>"##
                    );
                    label(&mut fg, left + kw / 2, y + 4, key, true);
                    label(&mut fg, left + kw + width(s) / 2 + 12, y + 4, s, false);
                    y += height(s) + 24;
                }
                Event::End => {
                    let left = 6 + boxes.len() as i32 * 10;
                    if let Some((start, index)) = sections.pop() {
                        finish_section(start, index, left, y)
                    }
                    let top = boxes.pop().ok_or("블록 시작 위치가 없습니다.")?;
                    let _ = write!(
                        bg,
                        r##"<rect class="fragment" x="{left}" y="{top}" width="{}" height="{}" rx="5" fill="none" stroke="#61748c"/>"##,
                        w - 2 * left,
                        y - top
                    );
                    y += 16;
                }
                Event::Divider(s) if s.starts_with("...") => {
                    let caption = s.trim_matches('.').trim();
                    let start = y;
                    label(&mut fg, w / 2, y + 8, caption, false);
                    y += height(caption) + 24;
                    delays.push((start, y))
                }
                Event::Divider(s) => {
                    let _ = write!(
                        fg,
                        r##"<rect x="16" y="{y}" width="{}" height="{}" fill="#edf1f8"/>"##,
                        w - 32,
                        height(s) + 10
                    );
                    label(&mut fg, w / 2, y + 5, s, true);
                    y += height(s) + 24;
                }
            }
            y = y.max(resume);
            resume = y;
        }
        let mut span_x = w - interval_space + 12;
        for (from, to, text) in &self.durations {
            let a = *event_y
                .get(*from)
                .ok_or("시간 앵커가 가리키는 메시지가 없습니다.")?;
            let b = *event_y
                .get(*to)
                .ok_or("시간 앵커가 가리키는 메시지가 없습니다.")?;
            if a == b {
                return Err("시간 앵커의 시작과 끝이 같습니다.".into());
            }
            write!(fg,r##"<path class="duration" d="M{span_x} {a}V{b}" stroke="#304a6b" stroke-width="1.5" marker-start="url(#flow-arrow)" marker-end="url(#flow-arrow)"/><path d="M{} {a}H{span_x}M{} {b}H{span_x}" stroke="#8699b2" stroke-dasharray="3 3"/>"##,w-interval_space-32,w-interval_space-32).unwrap();
            label(
                &mut fg,
                span_x + 16 + width(text) / 2,
                (a + b - height(text)) / 2,
                text,
                false,
            );
            span_x += width(text) + 54
        }
        let mut h = y + if self.foot { header + 22 } else { 12 };
        for s in self.below {
            h += self
                .theme
                .styled(&s.kind)
                .heading(&mut fg, w, h, &s.content, false, s.align)
                + 12
        }
        let (pw, ph) = self.theme.bounds.map_or((w, h), |(max_w, max_h)| {
            let factor = (f64::from(max_w) / f64::from(w)).min(f64::from(max_h) / f64::from(h));
            (
                ((f64::from(w) * factor).round() as i32).max(1),
                ((f64::from(h) * factor).round() as i32).max(1),
            )
        });
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{pw}" height="{ph}" viewBox="0 0 {w} {h}" font-family="Arial, sans-serif" font-size="14" text-anchor="middle" fill="#193650"><defs><marker id="flow-arrow" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto-start-reverse"><path d="M0 0L8 4L0 8Z" fill="#304a6b"/></marker><marker id="flow-open" markerWidth="8" markerHeight="8" refX="7" refY="4" orient="auto"><path d="M0 0L7 4L0 8" fill="none" stroke="#304a6b"/></marker><marker id="flow-cross" markerWidth="9" markerHeight="9" refX="4" refY="4" orient="auto"><path d="M0 0L8 8M8 0L0 8" fill="none" stroke="#304a6b" stroke-width="1.5"/></marker></defs><rect width="100%" height="100%" fill="white"/>"##
        );
        if !self.theme.gradients.is_empty() {
            write!(svg, "<defs>{}</defs>", self.theme.gradients).unwrap();
        }
        let filter = self.theme.monochrome.is_some() || self.theme.handwritten;
        if filter {
            svg.push_str(r#"<defs><filter id="seq-filter" x="-2%" y="-2%" width="104%" height="104%" color-interpolation-filters="sRGB">"#);
            if self.theme.handwritten {
                svg.push_str(r#"<feTurbulence type="fractalNoise" baseFrequency="0.08" numOctaves="2" seed="9" result="noise"/><feDisplacementMap in="SourceGraphic" in2="noise" xChannelSelector="R" yChannelSelector="G" scale="4"/>"#);
            }
            if let Some(reverse) = self.theme.monochrome {
                svg.push_str(r#"<feColorMatrix type="saturate" values="0"/>"#);
                if reverse {
                    svg.push_str(r#"<feColorMatrix type="matrix" values="-1 0 0 0 1 0 -1 0 0 1 0 0 -1 0 1 0 0 0 1 0"/>"#)
                }
            }
            svg.push_str(r#"</filter></defs><g filter="url(#seq-filter)"><rect width="100%" height="100%" fill="white"/>"#);
        }
        if let Some(color) = self.theme.background.as_deref() {
            write!(svg, r#"<rect width="100%" height="100%" fill="{color}"/>"#).unwrap()
        }
        if self.theme.frame {
            write!(
                svg,
                r##"<rect x="5" y="5" width="{}" height="{}" fill="none" stroke="#546988"/>"##,
                w - 10,
                h - 10
            )
            .unwrap()
        }
        fills.sort_by_key(|(idx, _)| *idx);
        for (_, fill) in fills {
            svg.push_str(&fill)
        }
        for (j, (a, b, text, fill)) in self.groups.iter().rev().enumerate() {
            let width = spacing - 12 - self.theme.box_padding * 2;
            let left = positions[*a..*b].iter().min().unwrap() - width / 2;
            let right = positions[*a..*b].iter().max().unwrap() + width / 2;
            let gy = top - (self.groups.len() - j) as i32 * 28;
            write!(svg,r##"<rect class="participant-group" x="{left}" y="{gy}" width="{}" height="{}" rx="6" fill="{fill}" fill-opacity=".27" stroke="#95aabd"/>"##,right-left,y-gy+6).unwrap();
            label(&mut fg, (left + right) / 2, gy + 3, text, true);
        }
        for (i, p) in self.people.iter().enumerate() {
            if matches!(p.id.as_str(), "[" | "]" | "?") || self.theme.hide_unlinked && !linked[i] {
                continue;
            }
            let x = at(i);
            let end = destroyed[i].unwrap_or(y);
            let mut from = born[i].unwrap_or(top) + header;
            let normal = self.theme.lifeline_dash.as_deref().unwrap_or("6 5");
            let wait = self.theme.delay_dash.as_deref().unwrap_or("1 5");
            let stroke = life_style.line.as_deref().unwrap_or("#8699b2");
            let mut life = |a: i32, b: i32, dash: &str| {
                if b > a {
                    write!(svg,r##"<path class="lifeline" d="M{x} {a}V{b}" stroke="{stroke}" stroke-dasharray="{dash}"/>"##).unwrap()
                }
            };
            for &(start, stop) in &delays {
                if start >= end || stop <= from {
                    continue;
                }
                life(from, start, normal);
                life(start.max(from), stop.min(end), wait);
                from = stop
            }
            life(from, end, normal);
            for (depth, &(start, paint)) in active[i].iter().enumerate() {
                bar(&mut bg, x, depth, start, end, paint)
            }
            person(&mut fg, p, x, born[i].unwrap_or(top), header, &self.theme);
            if self.foot && destroyed[i].is_none() {
                person(&mut fg, p, x, y, header, &self.theme)
            }
        }
        svg.push_str(&bg);
        svg.push_str(&fg);
        if filter {
            svg.push_str("</g>")
        }
        svg.push_str("</svg>");
        Ok(Output {
            svg,
            unsupported: self.unsupported,
        })
    }
}

pub(super) fn render(lang: &str, source: &str) -> Result<Output, String> {
    render_sprites(lang, source, None)
}
pub(super) fn render_sprites(
    lang: &str,
    source: &str,
    registry: Option<&mut super::sprites::Registry>,
) -> Result<Output, String> {
    let mut seq = Sequence {
        foot: true,
        ..Default::default()
    };
    if source.len() > 1_048_576
        || source.matches('\n').count()
            + source.matches("\\n").count()
            + source.matches("<br").count()
            > 32_768
    {
        return Err("시퀀스 입력이 너무 큽니다.".into());
    }
    let cleaned;
    let source = if lang == "plantuml" && source.contains("[[") {
        seq.unsupported
            .push("외부 링크는 표시 문구만 사용합니다.".into());
        cleaned = without_links(source)?;
        &cleaned
    } else {
        source
    };
    if lang == "plantuml"
        && ["<code>", "<font", "<:", "<#", "<b>", "<i>", "<color"]
            .iter()
            .any(|s| {
                source
                    .lines()
                    .any(|line| !line.trim().starts_with("autonumber ") && line.contains(s))
            })
    {
        seq.unsupported
            .push("Creole·아이콘 서식은 텍스트로 표시합니다.".into());
    }
    if lang == "mermaid" && source.lines().any(|line| line.trim() == "zenuml") {
        seq.zen(source)?;
    } else {
        seq.parse(lang == "mermaid", source)?;
    }
    if seq.events.iter().any(
        |ev| matches!(ev,Event::Note(_,_,_,s,..)|Event::Message{body:s,..} if s.contains("<U+")),
    ) {
        seq.unsupported
            .push("유니코드 문자 코드를 확인하세요.".into())
    }
    seq.draw(registry)
}

// ZenUML keeps the sender implicit inside a call. Retain the call stack
// independently of control blocks so that a return in an if targets its caller.
impl Sequence {
    fn zen(&mut self, src: &str) -> Result<(), String> {
        enum Block {
            Call(usize, usize),
            Frame,
        }
        let mut stack = Vec::new();
        let mut reply = false;
        let mut comments = Vec::new();
        let mut started = false;
        for (index, line) in src.lines().enumerate() {
            let n = index + 1;
            let line = line.trim();
            if line == "zenuml" && !started {
                started = true;
                continue;
            }
            if line.is_empty() || line.starts_with("%%") {
                continue;
            }
            if !started {
                self.warn(n, "ZenUML 문서 설정");
                continue;
            }
            if let Some(text) = line.strip_prefix("//") {
                comments.push(text.trim());
                continue;
            }
            if self.events.len() >= 4096 || stack.len() > 64 {
                return Err(format!("{n}행 · ZenUML 중첩 또는 길이를 확인하세요."));
            }
            if let Some(s) = line.strip_prefix("title ") {
                self.title = plain(s);
                continue;
            }
            if line == "}" {
                match stack
                    .pop()
                    .ok_or_else(|| format!("{n}행 · 여는 중괄호가 필요합니다."))?
                {
                    Block::Frame => self.events.push(Event::End),
                    Block::Call(_, to) => self.events.push(Event::Activate(to, false, None)),
                }
                continue;
            }
            let begin = line.ends_with('{');
            let s = line.strip_suffix('{').unwrap_or(line).trim();
            if let Some(rest) = s.strip_prefix('}') {
                if !begin || !matches!(stack.last(), Some(Block::Frame)) {
                    return Err(format!("{n}행 · ZenUML 분기 오류"));
                }
                let (name, cond) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
                if !matches!(name, "else" | "catch" | "finally") {
                    return Err(format!("{n}행 · 분기를 확인하세요."));
                }
                self.events.push(Event::Branch(name.into(), plain(cond)));
                continue;
            }
            let name = s.split([' ', '(']).next().unwrap_or_default();
            if matches!(
                name,
                "if" | "while" | "for" | "loop" | "opt" | "par" | "try"
            ) {
                if !begin {
                    return Err(format!("{n}행 · 여는 중괄호가 필요합니다."));
                }
                self.events
                    .push(Event::Begin(name.into(), plain(&s[name.len()..])));
                stack.push(Block::Frame);
                continue;
            }
            if matches!(s, "@reply" | "@return") {
                reply = true;
                continue;
            }
            if let Some((kind, spec)) = s.strip_prefix('@').and_then(|s| s.split_once(' ')) {
                if icon(&kind.to_lowercase()).is_none() {
                    self.warn(n, "ZenUML 참여자 모양")
                }
                let (id, label) = alias(spec, true);
                let i = self.person(id, label, kind == "Actor", n)?;
                self.people[i].icon = icon(&kind.to_lowercase());
                continue;
            }
            let current = stack.iter().rev().find_map(|b| {
                if let Block::Call(a, b) = b {
                    Some((*a, *b))
                } else {
                    None
                }
            });
            let (a, b, body, dotted) = if let Some(msg) = s.strip_prefix("return ") {
                let (a, b) = current.ok_or_else(|| format!("{n}행 · 반환할 호출이 없습니다."))?;
                (b, a, plain(msg), true)
            } else if let Some((route, body)) = s.split_once(':')
                && let Some((from, to)) = route.split_once("->")
            {
                (
                    self.person(from, "", false, n)?,
                    self.person(to, "", false, n)?,
                    plain(body),
                    reply,
                )
            } else {
                let (assignment, call) = s.split_once(" = ").unwrap_or(("", s));
                let (from, target) = call.split_once("->").unwrap_or(("", call));
                let create = target.starts_with("new ");
                let (target, method) = if let Some(created) = target.strip_prefix("new ") {
                    (created.split('(').next().unwrap_or(""), target)
                } else if let Some(pair) = target.split_once('.') {
                    pair
                } else if !begin && from.is_empty() {
                    let (id, label) = alias(target, true);
                    self.person(id, label, false, n)?;
                    comments.clear();
                    continue;
                } else {
                    return Err(format!("{n}행 · 호출을 확인하세요."));
                };
                if method.is_empty() || method.contains('(') != method.ends_with(')') {
                    return Err(format!("{n}행 · 메서드 괄호를 확인하세요."));
                }
                let a = if !from.is_empty() {
                    self.person(from, "", false, n)?
                } else if let Some((_, b)) = current {
                    b
                } else {
                    self.person("«caller»", "호출자", true, n)?
                };
                let b = self.person(target, "", false, n)?;
                if create {
                    self.people[b].birth = true
                }
                let body = if assignment.is_empty() {
                    plain(method)
                } else {
                    format!("{assignment} = {method}")
                };
                (a, b, body, reply)
            };
            reply = false;
            if !comments.is_empty() {
                self.events.push(Event::Note(
                    a,
                    b,
                    0,
                    comments.join("\n"),
                    "note".into(),
                    "#fff5cf".into(),
                ));
                comments.clear();
            }
            self.events.push(Event::Message {
                a,
                b,
                body,
                dotted,
                tip: if dotted { "open" } else { "arrow" },
                both: false,
                number: None,
                art: Art::default(),
            });
            if begin {
                self.events.push(Event::Activate(b, true, None));
                stack.push(Block::Call(a, b));
            }
        }
        if !stack.is_empty() || reply || self.people.is_empty() {
            return Err("ZenUML 호출과 중괄호를 확인하세요.".into());
        }
        Ok(())
    }
}

// Hyperlink targets and tooltips are never embedded in the SVG.
fn without_links(mut input: &str) -> Result<String, String> {
    let mut out = String::new();
    while let Some((head, rest)) = input.split_once("[[") {
        out.push_str(head);
        let (raw, tail) = rest.split_once("]]").ok_or("링크를 닫아 주세요.")?;
        if raw.contains('\n') {
            return Err("여러 줄 링크는 지원하지 않습니다.".into());
        }
        let body = raw
            .split_once('}')
            .map_or_else(|| raw.split_once(' ').map_or("", |(_, s)| s), |(_, s)| s);
        out.push_str(body.trim());
        input = tail;
    }
    out.push_str(input);
    Ok(out)
}
