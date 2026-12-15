//! Syntax diagrams. Every rail has the same entry/exit baseline. Alternatives
//! run below the first path and repetition returns below its entire operand.
use super::*;

const INK: &str = "#486478";
pub(crate) enum Item {
    Atom(String, bool),
    Row(Vec<Rail>),
    Choice(Vec<Rail>),
    Repeat(Box<Rail>, String),
    Annotated(Box<Rail>, String),
}
pub(crate) struct Rail {
    pub source_row: Option<usize>,
    w: i32,
    h: i32,
    pub item: Item,
}
impl Rail {
    fn atom(text: &str, literal: bool) -> Self {
        let name = match text {
            "" => "ε",
            " " => "␠",
            _ => text,
        };
        Self {
            w: measure(name) + 28,
            h: 36,
            source_row: None,
            item: Item::Atom(name.into(), literal),
        }
    }
    fn row(mut items: Vec<Self>) -> Self {
        if items.len() == 1 {
            return items.remove(0);
        }
        if items.is_empty() {
            return Self::atom("", true);
        }
        let w = items.iter().map(|r| r.w + 24).sum::<i32>() - 24;
        let h = items.iter().map(|r| r.h).max().unwrap_or(36);
        Self {
            w,
            h,
            source_row: None,
            item: Item::Row(items),
        }
    }
    fn choice(mut items: Vec<Self>) -> Self {
        if items.len() == 1 {
            return items.remove(0);
        }
        let w = items.iter().map(|r| r.w).max().unwrap_or(0) + 62;
        let h = items.iter().map(|r| r.h + 19).sum::<i32>() - 19;
        Self {
            w,
            h,
            source_row: None,
            item: Item::Choice(items),
        }
    }
    fn repeat(self, mode: &str) -> Self {
        if mode == "0" {
            return Self::atom("", true);
        }
        if mode == "1" {
            return self;
        }
        let optional = matches!(mode, "?" | "*" | "0..1" | "0..*") || mode.starts_with("0..");
        let body = if matches!(mode, "?" | "0..1") {
            self
        } else {
            let tag = match mode {
                "*" => "0..∞".to_owned(),
                "+" => "1..∞".to_owned(),
                range if range.ends_with("..") => format!("{range}∞"),
                _ => mode.to_owned(),
            };
            Self {
                w: (self.w + 52).max(measure(&tag) + 64),
                h: self.h + 41,
                source_row: None,
                item: Item::Repeat(Box::new(self), tag),
            }
        };
        if optional {
            Self::choice(vec![body, Self::atom("", true)])
        } else {
            body
        }
    }
    fn annotated(self, name: &str) -> Self {
        Self {
            w: self.w.max(measure(name) + 30),
            h: self.h + 33,
            source_row: None,
            item: Item::Annotated(Box::new(self), name.into()),
        }
    }
    fn paint(&self, p: &mut Page, x: i32, y: i32) {
        let mid = y + 18;
        let right = x + self.w;
        match &self.item {
            Item::Atom(name, literal) => {
                let (bg, stroke, r) = if *literal {
                    ("#def6f0", "#168477", 17)
                } else {
                    ("#e7f1ff", "#426daf", 5)
                };
                write!(p.body,r#"<rect x="{x}" y="{y}" width="{}" height="36" rx="{r}" fill="{bg}" stroke="{stroke}" stroke-width="1.5"/>"#,self.w).unwrap();
                p.plain_label(x + 14, mid + 5, name, "#183d55");
            }
            Item::Annotated(inner, text) => {
                let left = x + (self.w - inner.w) / 2;
                if left > x {
                    p.line(x, mid, left, mid, INK);
                    p.line(left + inner.w, mid, right, mid, INK);
                }
                inner.paint(p, left, y);
                let cy = y + inner.h;
                let cx = x + self.w / 2;
                let w = measure(text) + 18;
                p.line(cx, cy, cx, cy + 6, "#d2b26b");
                p.rect(cx - w / 2, cy + 6, w, 23, "#fef6df", "#d2b26b");
                p.plain_label(cx - w / 2 + 9, cy + 22, text, "#794c18");
            }
            Item::Row(parts) => {
                let mut left = x;
                for child in parts {
                    if left > x {
                        arrow(p, left - 24, left, mid);
                    }
                    child.paint(p, left, y);
                    left += child.w + 24;
                }
            }
            Item::Choice(paths) => {
                let mut top = y;
                for rail in paths {
                    let left = x + (self.w - rail.w) / 2;
                    let end = left + rail.w;
                    let row = top + 18;
                    if top == y {
                        p.line(x, mid, left, mid, INK);
                        p.line(end, mid, right, mid, INK);
                    } else {
                        let distance = row - mid - 20;
                        write!(p.body,r#"<path d="M{x} {mid} q12 0 12 10 v{distance} q0 10 12 10 H{left} M{right} {mid} q-12 0 -12 10 v{distance} q0 10 -12 10 H{end}" stroke="{INK}" fill="none" stroke-width="2"/>"#).unwrap();
                    }
                    rail.paint(p, left, top);
                    top += rail.h + 19;
                }
            }
            Item::Repeat(child, tag) => {
                let left = x + (self.w - child.w) / 2;
                p.line(x, mid, left, mid, INK);
                p.line(left + child.w, mid, right, mid, INK);
                child.paint(p, left, y);
                let bottom = y + self.h - 19;
                let center = x + self.w / 2;
                let distance = bottom - mid - 20;
                let end = center + measure(tag) / 2 + 10;
                let start = center - measure(tag) / 2 - 10;
                write!(p.body,r#"<path d="M{x} {mid} q10 0 10 10 v{distance} q0 10 10 10 H{start} M{right} {mid} q-10 0 -10 10 v{distance} q0 10 -10 10 H{end}" stroke="{INK}" fill="none" stroke-width="2"/>"#).unwrap();
                p.label(start + 10, bottom + 5, tag, "#925311");
                write!(
                    p.body,
                    r#"<path d="M{start} {bottom} l7 -4 v8 z" fill="{INK}"/>"#
                )
                .unwrap();
            }
        }
    }
}
fn arrow(p: &mut Page, left: i32, right: i32, y: i32) {
    p.line(left, y, right, y, INK);
    write!(
        p.body,
        r#"<path d="M{} {y} l-7 -4 v8 z" fill="{INK}"/>"#,
        right - 4
    )
    .unwrap();
}

type Parsed<T> = Result<T, String>;
struct Reader<'a> {
    offsets: &'a [(usize, usize)],
    total: usize,
    s: &'a str,
    kind: &'a str,
    partial: bool,
    preview: bool,
    repairs: Vec<&'static str>,
    budget: usize,
    notes: Vec<&'a str>,
    language: Option<&'a str>,
}
impl<'a> Reader<'a> {
    fn row(&self, remaining: &str) -> usize {
        let offset = self.total - remaining.len();
        let pos = self.offsets.partition_point(|(start, _)| *start <= offset);
        self.offsets[pos.saturating_sub(1)].1
    }
    fn take(&mut self, prefix: &str) -> bool {
        if let Some(rest) = self.s.strip_prefix(prefix) {
            self.s = rest;
            true
        } else {
            false
        }
    }
    fn next(&mut self) -> Parsed<char> {
        let c = self
            .s
            .chars()
            .next()
            .ok_or("문법 요소가 완성되지 않았습니다.")?;
        self.s = &self.s[c.len_utf8()..];
        Ok(c)
    }
    fn quoted(&mut self, close: char) -> Parsed<&'a str> {
        let start = self.s;
        loop {
            let c = self.next()?;
            if c == close {
                return Ok(&start[..start.len() - self.s.len() - c.len_utf8()]);
            }
            if c == '\\' {
                self.next()?;
            }
        }
    }
    fn space(&mut self) -> Parsed<()> {
        if self.kind == "regex" {
            return Ok(());
        }
        loop {
            self.s = self.s.trim_start();
            if !self.take("(*") {
                return Ok(());
            }
            let (note, rest) = self.s.split_once("*)").ok_or("EBNF 주석을 닫아 주세요.")?;
            self.s = rest;
            if !note.trim().is_empty() {
                self.notes.push(note.trim());
            }
        }
    }
    fn description(&self, c: char) -> Option<&'static str> {
        let lang = self.language?;
        let index = match c {
            'd' => 0,
            'D' => 1,
            'w' => 2,
            'W' => 3,
            's' => 4,
            'S' => 5,
            '.' => 6,
            _ => return None,
        };
        Some(
            match lang {
                "de" => [
                    "Ziffer",
                    "Keine Ziffer",
                    "Wortzeichen",
                    "Kein Wortzeichen",
                    "Leerraum",
                    "Kein Leerraum",
                    "Beliebiges Zeichen",
                ],
                "ja" => [
                    "数字",
                    "数字以外",
                    "単語文字",
                    "単語文字以外",
                    "空白文字",
                    "空白文字以外",
                    "任意の文字",
                ],
                "ko" => [
                    "숫자",
                    "숫자 이외",
                    "단어 문자",
                    "단어 이외",
                    "공백",
                    "공백 이외",
                    "임의 문자",
                ],
                _ => [
                    "Digit",
                    "Non-digit",
                    "Word character",
                    "Non-word character",
                    "Whitespace",
                    "Non-whitespace",
                    "Any character",
                ],
            }[index],
        )
    }
    fn regex_atom(&mut self, c: char, depth: usize) -> Parsed<Rail> {
        let mut out = match c {
            '(' => {
                let tag = if !self.take("?") || self.take(":") {
                    None
                } else if self.take("=") {
                    Some("positive lookahead")
                } else if self.take("!") {
                    Some("negative lookahead")
                } else if self.take("<=") {
                    Some("positive lookbehind")
                } else if self.take("<!") {
                    Some("negative lookbehind")
                } else if self.take("<") {
                    Some(self.quoted('>')?)
                } else {
                    self.partial = true;
                    None
                };
                let group = self.expr(depth + 1, Some(')'), false)?;
                match tag {
                    Some(note) => group.annotated(note),
                    None => group,
                }
            }
            '.' => Rail::atom(self.description('.').unwrap_or("."), false),
            '[' => Rail::atom(&format!("[{}]", self.quoted(']')?), false),
            '\\' => {
                let start = self.s;
                let ch = self.next()?;
                if let Some(desc) = self.description(ch).filter(|_| ch != '.') {
                    Rail::atom(desc, false)
                } else if ch == 'Q' {
                    let (value, rest) = self
                        .s
                        .split_once("\\E")
                        .ok_or("정규식의 리터럴 끝이 없습니다.")?;
                    self.s = rest;
                    Rail::atom(value, true)
                } else {
                    if matches!(ch, 'p' | 'P' | 'u' | 'x') && self.take("{") {
                        self.quoted('}')?;
                    } else if matches!(ch, 'u' | 'x') {
                        for _ in 0..if ch == 'u' { 4 } else { 2 } {
                            if !self.next()?.is_ascii_hexdigit() {
                                return Err("잘못된 문자 이스케이프입니다.".into());
                            }
                        }
                    } else if ch.is_ascii_digit() {
                        for _ in 0..if ch == '0' { 3 } else { 2 } {
                            if self.s.starts_with(|c: char| c.is_ascii_digit()) {
                                self.next()?;
                            } else {
                                break;
                            }
                        }
                    }
                    Rail::atom(
                        &format!("\\{}", &start[..start.len() - self.s.len()]),
                        false,
                    )
                }
            }
            '*' | '+' | '?' | ')' => return Err("정규식의 수량자나 괄호를 확인하세요.".into()),
            _ => Rail::atom(&c.to_string(), !matches!(c, '.' | '^' | '$')),
        };
        let mode = if self.take("{") {
            let raw = self.quoted('}')?;
            let (min, max) = raw.split_once(',').unwrap_or((raw, raw));
            if min.parse::<u32>().is_err()
                || !max.is_empty()
                    && (max.parse::<u32>().is_err()
                        || max.parse::<u32>().ok() < min.parse::<u32>().ok())
            {
                return Err("반복 범위가 올바르지 않습니다.".into());
            }
            Some(raw.replace(',', ".."))
        } else if self.s.starts_with(['*', '+', '?']) {
            Some(self.next()?.to_string())
        } else {
            None
        };
        if let Some(mode) = mode {
            out = out.repeat(&mode);
            if self.take("?") {
                out = out.annotated("lazy");
            } else if self.take("+") {
                out = out.annotated("possessive");
            }
        }
        Ok(out)
    }
    fn grammar_atom(&mut self, c: char, depth: usize) -> Parsed<Rail> {
        let mut out = match c {
            '(' => self.expr(depth + 1, Some(')'), false)?,
            '[' => self.expr(depth + 1, Some(']'), false)?.repeat("?"),
            '{' => {
                let inner = self.expr(depth + 1, Some('}'), false)?;
                inner.repeat(if self.take("-") { "+" } else { "*" })
            }
            '"' | '\'' => Rail::atom(self.quoted(c)?, true),
            '?' => Rail::atom(self.quoted('?')?.trim(), false),
            '!' | '&' if self.kind == "railroad-peg" => {
                if depth > 48 {
                    return Err("술어 중첩이 너무 깊습니다.".into());
                }
                self.space()?;
                let next = self.next()?;
                self.grammar_atom(next, depth + 1)?.annotated(if c == '!' {
                    "NOT · lookahead"
                } else {
                    "AND · lookahead"
                })
            }
            '-' if self.kind == "ebnf" => Rail::atom("EXCEPT", false),
            _ => {
                let rest = self.s;
                self.s = self
                    .s
                    .trim_start_matches(|x: char| x.is_alphanumeric() || "_-.".contains(x));
                let name = format!("{c}{}", &rest[..rest.len() - self.s.len()]);
                if self.kind == "railroad" && self.take("(") {
                    let mut inner = self.expr(depth + 1, Some(')'), name == "choice")?;
                    match name.as_str() {
                        "optional" => inner = inner.repeat("?"),
                        "zeroOrMore" => inner = inner.repeat("*"),
                        "oneOrMore" => inner = inner.repeat("+"),
                        "nonterminal" => {
                            if let Item::Atom(_, lit) = &mut inner.item {
                                *lit = false;
                            }
                        }
                        "terminal" | "choice" | "sequence" => {}
                        _ => self.partial = true,
                    }
                    inner
                } else {
                    Rail::atom(&name, false)
                }
            }
        };
        self.space()?;
        if self.kind != "railroad-abnf" && self.s.starts_with(['*', '+', '?']) {
            out = out.repeat(&self.next()?.to_string());
        }
        Ok(out)
    }
    fn expr(&mut self, depth: usize, close: Option<char>, choice: bool) -> Parsed<Rail> {
        if depth > 48 {
            return Err("괄호 중첩이 너무 깊습니다.".into());
        }
        let regex = self.kind == "regex";
        let mut alternatives = vec![];
        let mut row: Vec<Rail> = vec![];
        loop {
            self.space()?;
            if !self.notes.is_empty() {
                let note = self.notes.join(" · ");
                self.notes.clear();
                if let Some(prev) = row.pop() {
                    row.push(prev.annotated(&note));
                } else {
                    row.push(Rail::atom("", true).annotated(&note));
                }
            }
            if self.s.is_empty() {
                if close.is_some() {
                    return Err("닫는 괄호가 필요합니다.".into());
                }
                break;
            }
            self.budget = self
                .budget
                .checked_sub(1)
                .ok_or("도식 요소가 너무 많습니다.")?;
            let remaining = self.s;
            let mut c = self.next()?;
            if Some(c) == close {
                break;
            }
            if !regex && c == ';' {
                if self.preview && close == Some(')') && !row.is_empty() {
                    // Leave the separator to the enclosing rule. Never consume
                    // the next production as part of this incomplete group.
                    self.s = remaining;
                    self.repairs.push("닫는 괄호 누락");
                    break;
                }
                if close.is_some() {
                    return Err("규칙 끝에 닫는 괄호가 필요합니다.".into());
                }
                break;
            }
            if self.preview
                && c == '}'
                && close == Some(')')
                && row.len() == 1
                && matches!(&row[0].item, Item::Atom(_, false))
                && self.s.trim_start().starts_with(',')
            {
                let first = row.remove(0);
                row.push(first.repeat("*"));
                self.repairs.push("반복 여는 중괄호 누락");
                continue;
            }
            if !regex && matches!(c, ')' | ']' | '}') {
                return Err("닫는 괄호가 일치하지 않습니다.".into());
            }
            if c == '|'
                || !regex
                    && (choice && c == ','
                        || c == '/' && matches!(self.kind, "railroad-abnf" | "railroad-peg"))
            {
                alternatives.push(Rail::row(std::mem::take(&mut row)));
                continue;
            }
            if !regex && c == ',' {
                continue;
            }
            if regex {
                let mut part = self.regex_atom(c, depth)?;
                part.source_row.get_or_insert_with(|| self.row(remaining));
                row.push(part);
                continue;
            }
            let mut repeat = None;
            if c.is_ascii_digit() || c == '*' && self.kind == "railroad-abnf" {
                let before = self.s;
                if c != '*' {
                    self.s = self.s.trim_start_matches(|x: char| x.is_ascii_digit());
                }
                let n = if c == '*' {
                    String::new()
                } else {
                    format!("{c}{}", &before[..before.len() - self.s.len()])
                };
                self.space()?;
                if c == '*' || self.take("*") {
                    repeat = Some(if self.kind == "railroad-abnf" {
                        let rest = self.s;
                        self.s = self.s.trim_start_matches(|x: char| x.is_ascii_digit());
                        format!(
                            "{}..{}",
                            if n.is_empty() { "0" } else { &n },
                            &rest[..rest.len() - self.s.len()]
                        )
                    } else {
                        n
                    });
                    self.space()?;
                    c = self.next()?;
                } else {
                    self.s = before;
                }
            }
            let mut part = self.grammar_atom(c, depth)?;
            if let Some(n) = repeat {
                part = part.repeat(&n);
            }
            part.source_row.get_or_insert_with(|| self.row(remaining));
            row.push(part);
        }
        alternatives.push(Rail::row(row));
        Ok(Rail::choice(alternatives))
    }
}

pub(in crate::standalone) fn ebnf_preview(text: &str) -> Option<ResultSvg> {
    let body = text.strip_prefix("@startebnf")?.strip_suffix("@endebnf")?;
    if body.lines().any(|s| s.trim_start().starts_with(['@', '!'])) {
        return None;
    }
    let lines = body
        .lines()
        .filter(|s| !s.trim_start().starts_with('\''))
        .collect::<Vec<_>>();
    Some(draw_rules("ebnf", &lines, true))
}

pub(super) fn draw(kind: &str, rows: &[&str]) -> ResultSvg {
    draw_rules(kind, rows, false)
}
pub(crate) struct Rule {
    pub source_row: usize,
    pub name: String,
    pub rail: Rail,
    pub notes: Vec<String>,
    pub diagnostics: Vec<String>,
    pub incomplete: bool,
}

pub(crate) struct Grammar {
    pub titles: Vec<String>,
    pub rules: Vec<Rule>,
    trailing_notes: Vec<String>,
    partial: bool,
}

pub(crate) fn parse_grammar(kind: &str, rows: &[&str], preview: bool) -> Result<Grammar, String> {
    let mut titles = vec![];
    let mut offsets = vec![];
    let mut text = String::new();
    let mut style = false;
    let mut partial = false;
    let mut descriptive = false;
    let mut language = "en";
    for (index, line) in rows.iter().map(|r| r.trim()).enumerate() {
        if style || line.starts_with("<style>") {
            style = !line.contains("</style>");
            partial = true;
            continue;
        }
        if let Some(title) = line.strip_prefix("title ") {
            titles.push(title.to_owned());
            continue;
        }
        if kind == "regex"
            && let Some(option) = line.strip_prefix("!option ")
        {
            match option.split_once(char::is_whitespace) {
                Some(("useDescriptiveNames", value @ ("true" | "false"))) => {
                    descriptive = value == "true"
                }
                Some(("language", lang @ ("en" | "de" | "ja" | "ko"))) => language = lang,
                _ => partial = true,
            }
            continue;
        }
        if line.starts_with("!pragma ") || line.starts_with("!option ") {
            partial = true;
            continue;
        }
        offsets.push((text.len(), index));
        text.push_str(line);
        if kind != "regex" {
            text.push(' ');
        }
    }
    let mut parser = Reader {
        s: &text,
        offsets: &offsets,
        total: text.len(),
        kind,
        partial: false,
        preview,
        repairs: vec![],
        budget: 10000,
        notes: vec![],
        language: descriptive.then_some(language),
    };
    let mut rules = vec![];
    loop {
        parser.space()?;
        if parser.s.is_empty() {
            break;
        }
        let notes = parser.notes.drain(..).map(str::to_owned).collect();
        let source_row = parser.row(parser.s);
        let mut context = "정규식";
        if kind != "regex" {
            let op = if kind == "railroad-peg" { "<-" } else { "=" };
            let (name, body) = parser
                .s
                .split_once(op)
                .ok_or("생성 규칙의 이름과 정의가 필요합니다.")?;
            let name = name.trim().trim_end_matches(':');
            if name.is_empty() || name.contains(';') {
                return Err("규칙 이름을 확인하세요.".into());
            }
            parser.s = body;
            context = name;
        }
        let rail = parser
            .expr(0, None, false)
            .map_err(|msg| format!("{} · {msg}", context.chars().take(100).collect::<String>()))?;
        let diagnostics = parser
            .repairs
            .drain(..)
            .map(|reason| {
                format!(
                    "{} · {reason} · 미리보기 보완",
                    context.chars().take(100).collect::<String>()
                )
            })
            .collect();
        partial |= parser.partial;
        rules.push(Rule {
            source_row,
            name: context.into(),
            rail,
            notes,
            diagnostics,
            incomplete: std::mem::take(&mut parser.partial),
        });
    }
    if rules.is_empty() || style {
        return Err("표시할 규칙이 없거나 스타일이 끝나지 않았습니다.".into());
    }
    let trailing_notes = parser.notes.into_iter().map(str::to_owned).collect();
    Ok(Grammar {
        titles,
        rules,
        trailing_notes,
        partial,
    })
}

fn draw_rules(kind: &str, rows: &[&str], preview: bool) -> ResultSvg {
    let grammar = parse_grammar(kind, rows, preview)?;
    let mut page = Page::default();
    let mut y = 18;
    let mut diagnostics = vec![];
    for title in grammar.titles {
        page.label(22, y + 16, &title, "#193855");
        y += 36;
    }
    let notes = |page: &mut Page, y: &mut i32, lines: Vec<String>| {
        for note in lines {
            page.rect(20, *y, measure(&note) + 23, 26, "#fef6df", "#d2b26b");
            page.plain_label(31, *y + 18, &note, "#794c18");
            *y += 36;
        }
    };
    for rule in grammar.rules {
        notes(&mut page, &mut y, rule.notes);
        if kind != "regex" {
            page.label(22, y + 15, &rule.name, "#115f65");
            y += 30;
        }
        for label in rule.diagnostics {
            page.plain_label(22, y + 16, &label, "#a23e16");
            diagnostics.push(label);
            y += 28;
        }
        let rail = rule.rail;
        if rail.w > 98000 || y + rail.h > 118000 || page.body.len() > 8 * 1024 * 1024 {
            return Err("문법 도식이 너무 큽니다.".into());
        }
        page.circle(28, y + 18, 6, INK);
        arrow(&mut page, 34, 65, y + 18);
        rail.paint(&mut page, 65, y);
        arrow(&mut page, 65 + rail.w, 96 + rail.w, y + 18);
        page.circle(103 + rail.w, y + 18, 7, INK);
        y += rail.h + 31;
        page.bound(111 + rail.w, y - 20);
    }
    notes(&mut page, &mut y, grammar.trailing_notes);
    let mut output = page.finish(if grammar.partial {
        "지원하지 않는 문법 또는 표시 옵션을 일부 생략했습니다."
    } else {
        ""
    })?;
    output.unsupported.extend(diagnostics);
    Ok(output)
}
