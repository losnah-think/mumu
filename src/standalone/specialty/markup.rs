//! Safe Creole subset and small mathematical layout engine.
//! Formatting only comes from fixed tags. No HTML, remote images or macros.
use super::*;

const INK: &str = "#21374c";
const BAD: &str = "수식의 괄호 또는 명령 인수를 확인하세요.";

pub(super) fn draw(kind: &str, lines: &[&str]) -> ResultSvg {
    if matches!(kind, "math" | "latex") {
        return formulas(lines);
    }
    let mut p = Page::default();
    let mut y = 34;
    let mut code = false;
    let mut partial = false;
    let mut cursor = 0;
    let mut counts = vec![];
    let activity = lines
        .first()
        .is_some_and(|s| s.trim().starts_with(":<code>") || s.trim().starts_with(":* "));
    while cursor < lines.len() {
        let raw = lines[cursor];
        let mut s = raw.trim();
        if activity && cursor == 0 {
            s = &s[1..];
        }
        if activity && cursor + 1 == lines.len() {
            s = s.trim_end_matches(';');
        }
        if !code && row(raw.trim()).is_some() {
            let mut rows = vec![];
            let mut widths = vec![];
            while let Some(cells) = lines.get(cursor).and_then(|s| row(s.trim())) {
                for (i, cell) in cells.iter().enumerate() {
                    let w = measure(cell) + 34;
                    if i == widths.len() {
                        widths.push(w)
                    } else {
                        widths[i] = widths[i].max(w)
                    }
                }
                let raw = lines[cursor].trim();
                let mut colors = raw
                    .strip_prefix("<#")
                    .and_then(|s| s.split_once('>'))
                    .map_or("", |v| v.0)
                    .split(',');
                let background = colors.next().and_then(mark_color);
                let stroke = colors.next().and_then(mark_color);
                partial |= raw.starts_with("<#") && background.is_none();
                rows.push((cells, background, stroke));
                cursor += 1;
            }
            for (i, (cells, background, stroke)) in rows.into_iter().enumerate() {
                let mut x = 18;
                for (cell, w) in cells.into_iter().zip(&widths) {
                    let header = cell.trim_start().starts_with('=');
                    let fill = if header {
                        "#d6e9f2"
                    } else if i % 2 == 1 {
                        "#f3f7fb"
                    } else {
                        "#ffffff"
                    };
                    let mut text = cell.trim().trim_start_matches('=').trim();
                    let mut fill = background.unwrap_or(fill);
                    if let Some((color, body)) =
                        text.strip_prefix("<#").and_then(|s| s.split_once('>'))
                    {
                        if let Some(chosen) = mark_color(color) {
                            fill = chosen;
                        } else {
                            partial = true;
                        }
                        text = body.trim();
                    }
                    p.rect(x, y - 16, *w, 34, fill, stroke.unwrap_or("#cedce7"));
                    partial |= rich(&mut p, x + 12, y + 6, text, header)?;
                    x += w;
                }
                y += 34;
            }
            y += 18;
            continue;
        }
        cursor += 1;
        if matches!(s, "<code>" | "{{{" | "<pre>") {
            code = true;
            continue;
        }
        if matches!(s, "</code>" | "}}}" | "</pre>") {
            code = false;
            continue;
        }
        if code {
            p.rect(16, y - 20, measure(raw) + 40, 27, "#f1f5f9", "#f1f5f9");
            p.body.push_str("<g font-family=\"monospace\">");
            p.label(
                28 + 9 * (raw.len() - raw.trim_start().len()) as i32,
                y,
                raw,
                INK,
            );
            p.body.push_str("</g>");
            y += 27;
            continue;
        }
        if matches!(
            s,
            "title" | "end title" | "endtitle" | "endlegend" | "end legend" | "legend"
        ) {
            continue;
        }
        if s.starts_with("skinparam ") || s.starts_with("!") {
            partial = true;
            continue;
        }
        let mut x = 22;
        let heading = s.starts_with('=') || s.starts_with("title ");
        if heading {
            s = s.trim_start_matches("title ").trim_matches('=').trim();
            y += 8;
        }
        if let Some((prefix, body)) = s.split_once(' ')
            && (prefix.chars().all(|c| c == '#') || prefix.chars().all(|c| c == '*'))
            && !prefix.is_empty()
        {
            let n = prefix.len();
            x += 22 * (n - 1) as i32;
            if prefix.starts_with('#') {
                counts.resize(n, 0);
                counts[n - 1] += 1;
                p.label(x, y, &format!("{}.", counts[n - 1]), PALETTE[1]);
            } else {
                p.circle(x + 7, y - 5, 4, PALETTE[0]);
            }
            x += 24;
            s = body;
        } else {
            counts.clear()
        }
        if s == "----" {
            p.line(x, y, 420, y, "#bacbda");
            y += 14;
            continue;
        }
        for line in s
            .replace("<br/>", "\n")
            .replace("<br>", "\n")
            .replace("\\n", "\n")
            .split('\n')
        {
            partial |= rich(&mut p, x, y, line, heading)?;
            y += if heading { 36 } else { 27 };
        }
    }
    if code {
        return Err("코드 블록을 닫아 주세요.".into());
    }
    p.finish(if partial {
        "지원하지 않는 서식, 외부 이미지·링크, 매크로 요청은 적용하지 않았습니다."
    } else {
        ""
    })
}

fn row(line: &str) -> Option<Vec<&str>> {
    let line = if line.starts_with("<#") {
        line.split_once('>')?.1.trim()
    } else {
        line
    };
    let content = line.strip_prefix('|')?.strip_suffix('|')?;
    if content.trim().is_empty() {
        return None;
    }
    Some(content.split('|').map(str::trim).collect())
}

fn mark_color(raw: &str) -> Option<&str> {
    paint(raw).or_else(|| paint(raw.trim_start_matches('#')))
}
pub(super) fn rich(
    p: &mut Page,
    mut x: i32,
    y: i32,
    text: &str,
    heading: bool,
) -> Result<bool, String> {
    let mut partial =
        text.contains('%') && text.contains('(') || text.contains("{{") || text.contains("<$");
    let mut active = Vec::new();
    let mut input = text;
    let mut buffer = String::new();
    let flush = |p: &mut Page, x: &mut i32, buffer: &mut String, active: &[&str]| {
        if buffer.is_empty() {
            return;
        }
        let has = |key: &str| active.iter().any(|tag| tag.split(':').next() == Some(key));
        let attr = |key: &str| {
            active
                .iter()
                .rev()
                .find_map(|tag| tag.split_once(':').filter(|(k, _)| *k == key).map(|v| v.1))
        };
        let pad = 9 * (buffer.len() - buffer.trim_start().len()) as i32;

        let weight = if heading || has("b") {
            "bold"
        } else {
            "normal"
        };
        let style = if has("i") { "italic" } else { "normal" };
        let face = if has("mono") || has("font") || has("code") {
            "monospace"
        } else {
            "sans-serif"
        };
        let line = if has("s") {
            "line-through"
        } else if has("u") {
            "underline"
        } else {
            "none"
        };
        let shift = if has("sup") {
            -6
        } else if has("sub") {
            5
        } else {
            0
        };
        let size = if let Some(n) = attr("size")
            .and_then(|v| v.parse::<i32>().ok())
            .filter(|n| (8..=26).contains(n))
        {
            n
        } else if shift != 0 {
            11
        } else if heading {
            17
        } else {
            14
        };
        let width = measure(buffer) * size / 14;
        if has("back") {
            let bg = attr("back").and_then(mark_color).unwrap_or("#ffebcb");
            p.rect(*x, y - size - 3, width, size + 8, bg, bg);
        }
        if has("w") && width > 0 {
            let ink = attr("w").and_then(mark_color).unwrap_or(INK);
            write!(p.body, r#"<path d="M{x} {}"#, y + 3).unwrap();
            for _ in 0..(width / 8).min(16000) {
                p.body.push_str("q2 -3 4 0t4 0");
            }
            write!(p.body, r#"" stroke="{ink}" fill="none"/>"#).unwrap();
        }
        let deco = attr("s")
            .or_else(|| attr("u"))
            .and_then(mark_color)
            .unwrap_or(INK);
        write!(p.body,r#"<g text-decoration-color="{deco}" font-weight="{weight}" font-style="{style}" font-family="{face}" font-size="{size}" text-decoration="{line}">"#).unwrap();
        p.label(
            *x + pad,
            y + shift,
            buffer,
            attr("color")
                .and_then(mark_color)
                .unwrap_or(if heading { PALETTE[1] } else { INK }),
        );
        p.body.push_str("</g>");
        p.bound(*x + width, y + 9);
        buffer.clear();
        *x += width;
    };
    while !input.is_empty() {
        if let Some(rest) = input.strip_prefix("[[")
            && let Some((link, tail)) = rest.split_once("]]")
        {
            partial = true;
            buffer.push_str(
                link.split_once(char::is_whitespace)
                    .map_or(link, |v| v.1.trim()),
            );
            input = tail;
            continue;
        }
        if let Some(rest) = input.strip_prefix('<')
            && let Some((tag, tail)) = rest.split_once('>')
        {
            if tag.starts_with('&') {
                buffer.push_str(&format!("<{tag}>"));
                input = tail;
                continue;
            }
            if let Some(code) = tag.strip_prefix("U+") {
                let ch = u32::from_str_radix(code, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .filter(|ch| !ch.is_control() && !matches!(*ch, '\u{fffe}' | '\u{ffff}'))
                    .ok_or("유니코드 코드 포인트 오류")?;
                buffer.push(ch);
                input = tail;
                continue;
            }
            flush(p, &mut x, &mut buffer, &active);
            if matches!(tag, "math" | "latex") {
                let (formula, after) = tail
                    .split_once(if tag == "math" { "</math>" } else { "</latex>" })
                    .ok_or(BAD)?;
                let expr = parse(formula, 0)?;
                partial |= expr.partial;
                expr.draw(p, x, y);
                x += expr.w;
                input = after;
                continue;
            }
            let (key, arg) = tag
                .trim_start_matches('/')
                .split_once(':')
                .unwrap_or((tag.trim_start_matches('/'), ""));
            let supported = match key {
                "b" | "i" | "sub" | "sup" | "code" => arg.is_empty(),
                "s" | "u" | "w" | "back" | "color" => arg.is_empty() || mark_color(arg).is_some(),
                "font" => arg.is_empty() || matches!(arg, "monospace" | "monospaced"),
                "size" => arg.is_empty() || arg.parse::<u16>().is_ok_and(|n| (8..=26).contains(&n)),
                _ => false,
            };
            if !supported {
                partial = true;
                if !tag.starts_with("img:") {
                    buffer.push_str(&format!("<{tag}>"));
                }
            } else if tag.starts_with('/') {
                if let Some(i) = active
                    .iter()
                    .rposition(|s: &&str| s.split(':').next() == Some(key))
                {
                    active.remove(i);
                } else {
                    partial = true;
                }
            } else if active.len() < 64 {
                active.push(tag);
            } else {
                return Err("서식 중첩이 너무 깊습니다.".into());
            }
            input = tail;
            continue;
        }
        let toggle = [
            ("**", "b"),
            ("//", "i"),
            ("__", "u"),
            ("--", "s"),
            ("~~", "w"),
            ("\"\"", "mono"),
        ]
        .into_iter()
        .find(|(token, _)| input.starts_with(token));
        if let Some((token, key)) = toggle {
            flush(p, &mut x, &mut buffer, &active);
            if active.contains(&key) {
                active.retain(|s| *s != key)
            } else {
                active.push(key)
            }
            input = &input[token.len()..];
        } else {
            let ch = input.chars().next().unwrap();
            buffer.push(ch);
            input = &input[ch.len_utf8()..]
        }
    }
    flush(p, &mut x, &mut buffer, &active);
    Ok(partial)
}

#[derive(Default)]
struct Expr {
    partial: bool,
    glyphs: Vec<(i32, i32, String)>,
    rules: Vec<(i32, i32, i32)>,
    w: i32,
}
impl Expr {
    fn word(&mut self, text: &str) {
        let w = measure(text);
        if !text.trim().is_empty() {
            self.glyphs.push((self.w, 0, text.into()))
        }
        self.w += w;
    }
    fn place(&mut self, other: Expr, x: i32, y: i32) {
        self.partial |= other.partial;
        self.w = self.w.max(other.w + x);
        self.glyphs
            .extend(other.glyphs.into_iter().map(|(a, b, t)| (a + x, b + y, t)));
        self.rules
            .extend(other.rules.into_iter().map(|(a, b, w)| (a + x, b + y, w)));
    }
    fn draw(&self, p: &mut Page, x: i32, y: i32) {
        p.body
            .push_str("<g font-family=\"serif\" font-style=\"italic\">");
        for (a, b, t) in &self.glyphs {
            p.label(x + a, y + b, t, INK);
        }
        for (a, b, w) in &self.rules {
            p.line(x + a, y + b, x + a + w, y + b, INK);
        }
        p.body.push_str("</g>");
    }
}

fn group(input: &str) -> Result<(&str, &str), String> {
    let s = input.trim_start();
    let ch = s.chars().next().ok_or(BAD)?;
    if ch == '(' || ch == '{' {
        let close = if ch == '(' { ')' } else { '}' };
        let mut depth = 0;
        for (i, c) in s.char_indices() {
            if c == ch {
                depth += 1
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return Ok((&s[1..i], &s[i + 1..]));
                }
            }
        }
        return Err(BAD.into());
    }
    let n = if ch == '\\' {
        1 + s[1..].bytes().take_while(u8::is_ascii_alphabetic).count()
    } else if ch.is_ascii_digit() {
        s.bytes().take_while(u8::is_ascii_digit).count()
    } else if s.starts_with("oo") {
        2
    } else {
        ch.len_utf8()
    };
    Ok(s.split_at(n))
}

fn parse(mut input: &str, depth: usize) -> Result<Expr, String> {
    if depth > 32 || input.trim().is_empty() {
        return Err(BAD.into());
    }
    let mut expr = Expr::default();
    let mut script = None;
    while !input.is_empty() {
        let first = input.chars().next().unwrap();
        if matches!(first, '_' | '^') {
            let (value, rest) = group(&input[1..])?;
            let at = *script.get_or_insert(expr.w);
            expr.place(
                parse(value, depth + 1)?,
                at,
                if first == '^' { -12 } else { 10 },
            );
            input = rest;
            continue;
        }
        script = None;
        let fraction = input
            .strip_prefix("\\frac")
            .or_else(|| input.strip_prefix("\\dfrac"));
        if fraction.is_some() || first == '(' || first == '{' {
            let (num, rest) = group(fraction.unwrap_or(input))?;
            let denominator = if fraction.is_some() {
                Some(rest)
            } else {
                rest.strip_prefix('/')
            };
            if let Some(den) = denominator {
                let (bottom, tail) = group(den)?;
                let top = parse(num, depth + 1)?;
                let lower = parse(bottom, depth + 1)?;
                let w = top.w.max(lower.w) + 12;
                let x = expr.w;
                expr.rules.push((x, -4, w));
                let upper_y = -17 - top.glyphs.iter().map(|g| g.1).max().unwrap_or(0).max(0);
                let lower_y = 17 - lower.glyphs.iter().map(|g| g.1).min().unwrap_or(0).min(0);
                let upper_x = x + (w - top.w) / 2;
                let lower_x = x + (w - lower.w) / 2;
                expr.place(top, upper_x, upper_y);
                expr.place(lower, lower_x, lower_y);
                expr.w = x + w + 3;
                input = tail;
            } else {
                if first == '(' {
                    expr.word("(")
                }
                expr.place(parse(num, depth + 1)?, expr.w, 0);
                if first == '(' {
                    expr.word(")")
                }
                input = rest;
            }
            continue;
        }
        if matches!(first, ')' | '}') {
            return Err(BAD.into());
        }
        let escaped = input.strip_prefix('\\');
        let raw = escaped.unwrap_or(input);
        if let Some(tail) = raw.strip_prefix("sqrt") {
            let (value, rest) = group(tail)?;
            let radicand = parse(value, depth + 1)?;
            let top = radicand
                .glyphs
                .iter()
                .map(|g| g.1)
                .min()
                .unwrap_or(0)
                .min(0)
                - 16;
            expr.word("√");
            expr.rules.push((expr.w - 4, top, radicand.w + 6));
            expr.place(radicand, expr.w, 0);
            input = rest;
        } else if let Some((keyword, symbol)) = [
            ("infty", "∞"),
            ("oo", "∞"),
            ("sum", "∑"),
            ("int", "∫"),
            ("pi", "π"),
            ("neq", "≠"),
            ("sigma", "σ"),
            ("Sigma", "Σ"),
            ("tau", "τ"),
            ("mu", "μ"),
            ("phi", "φ"),
            ("rho", "ρ"),
            ("omega", "ω"),
            ("div", "÷"),
            ("tan", "tan"),
            ("log", "log"),
            ("exp", "exp"),
            ("partial", "∂"),
            ("rightarrow", "→"),
            ("le", "≤"),
            ("ge", "≥"),
            ("epsilon", "ε"),
            ("alpha", "α"),
            ("beta", "β"),
            ("gamma", "γ"),
            ("theta", "θ"),
            ("lambda", "λ"),
            ("delta", "δ"),
            ("prod", "∏"),
            ("times", "×"),
            ("to", "→"),
            ("->", "→"),
            ("pm", "±"),
            ("+-", "±"),
            ("cdot", "·"),
            ("leq", "≤"),
            ("geq", "≥"),
            ("sin", "sin"),
            ("cos", "cos"),
            ("lim", "lim"),
        ]
        .into_iter()
        .find(|(k, _)| {
            raw.starts_with(k)
                && (escaped.is_none()
                    || !raw[k.len()..].starts_with(|c: char| c.is_ascii_alphabetic()))
        }) {
            expr.word(symbol);
            input = &raw[keyword.len()..];
        } else if escaped.is_some() && raw.starts_with(' ') {
            expr.word(" ");
            input = &raw[1..]
        } else if escaped.is_some() {
            return Err("지원하지 않는 수식 명령입니다.".into());
        } else {
            expr.partial |= matches!(first, '&' | '%' | '#' | '@' | '/' | '[' | ']');
            let n = first.len_utf8();
            expr.word(&input[..n]);
            input = &input[n..]
        }
    }
    Ok(expr)
}

fn formulas(lines: &[&str]) -> ResultSvg {
    let mut p = Page::default();
    let mut rows = vec![];
    let mut col = 0;
    for line in lines {
        let s = line.trim().trim_end_matches("\\\\").replace("&=", "=");
        let (lhs, rhs) = s
            .split_once('=')
            .filter(|(left, _)| !left.contains(['(', '{']))
            .map_or((None, s.as_str()), |(l, r)| (Some(l), r));
        let left = lhs.map(|t| parse(t, 0)).transpose()?;
        if let Some(e) = &left {
            col = col.max(e.w + 24)
        }
        rows.push((left, parse(rhs, 0)?))
    }
    let mut partial = false;
    let mut y = 28;
    for (left, right) in rows {
        partial |= right.partial || left.as_ref().is_some_and(|l| l.partial);
        let positions = right
            .glyphs
            .iter()
            .chain(left.iter().flat_map(|l| l.glyphs.iter()))
            .map(|v| v.1);
        y += 16 - positions.clone().min().unwrap_or(0).min(0);
        let below = positions.max().unwrap_or(0).max(0);
        if let Some(left) = left {
            left.draw(&mut p, col - left.w, y);
            p.label(col + 9, y, "=", INK);
            right.draw(&mut p, col + 31, y);
        } else {
            right.draw(&mut p, 24, y)
        }
        y += below + 37;
    }
    p.finish(if partial {
        "처리하지 않은 수식 기호를 문자로 표시했습니다."
    } else {
        ""
    })
}
