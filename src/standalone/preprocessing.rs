//! Deliberately small, in-memory PlantUML preprocessor. Substitution produces
//! text, never a second pass of arbitrary directives. Every nested call shares
//! the same work budget, including discarded output and conditional branches.
use std::collections::HashMap;
type Vars = HashMap<String, String>;
type Result<T> = std::result::Result<T, String>;
const LIMIT: &str = "전처리 중첩·반복 또는 확장 크기 제한을 초과했습니다.";

#[derive(Clone, Copy)]
struct Definition<'a> {
    args: &'a str,
    body: &'a [&'a str],
    inline: Option<&'a str>,
}
struct Local<'a> {
    defs: HashMap<&'a str, Definition<'a>>,
    active: Vec<String>,
    warnings: Vec<String>,
    remaining: usize,
}

fn check(source: &str) -> Result<()> {
    let lower = source.to_ascii_lowercase();
    if lower.lines().any(|s| {
        s.trim().starts_with("!include")
            || s.trim().starts_with("!import")
            || s.trim().starts_with("!pragma graphviz_dot")
    }) || [
        "%getenv",
        "%load_",
        "%file_exists",
        "%dirpath",
        "%filename",
        "%get_all_stdlib",
        "%get_all_theme",
    ]
    .iter()
    .any(|p| lower.contains(p))
    {
        return Err("외부 파일·환경·표준 라이브러리 참조를 지원하지 않습니다.".into());
    }
    Ok(())
}

// Locate a delimiter outside quotes and nested calls.
fn find(s: &str, token: &str) -> Option<usize> {
    let (mut quote, mut escape, mut depth) = (false, false, 0usize);
    for (i, c) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if c == '\\' {
            escape = true;
            continue;
        }
        if c == '"' {
            quote = !quote;
            continue;
        }
        if quote {
            continue;
        }
        if depth == 0 && s[i..].starts_with(token) {
            return Some(i);
        }
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}
fn args(mut s: &str) -> Result<Vec<&str>> {
    let mut parts = Vec::new();
    while !s.trim().is_empty() {
        if parts.len() >= 64 {
            return Err(LIMIT.into());
        }
        let n = find(s, ",").unwrap_or(s.len());
        parts.push(s[..n].trim());
        s = s.get(n + 1..).unwrap_or_default()
    }
    Ok(parts)
}
fn truth(s: &str) -> bool {
    !matches!(s, "" | "false" | "0")
}
impl<'a> Local<'a> {
    fn charge(&mut self, n: usize, depth: usize) -> Result<()> {
        if depth >= 24 {
            return Err(LIMIT.into());
        }
        self.remaining = self.remaining.checked_sub(n + 32).ok_or(LIMIT)?;
        Ok(())
    }

    fn eval(&mut self, s: &str, vars: &Vars, d: usize) -> Result<String> {
        let s = s.trim();
        self.charge(s.len(), d)?;
        if let Some(rest) = s.strip_prefix('(') {
            let end = find(rest, ")").ok_or("전처리 식의 닫는 괄호가 필요합니다.")?;
            if end + 1 == rest.len() {
                return self.eval(&rest[..end], vars, d + 1);
            }
        }
        for op in ["||", "&&", "==", "!=", ">=", "<=", ">", "<", "+", "-"] {
            if let Some(i) = find(s, op)
                && i > 0
            {
                let a = self.eval(&s[..i], vars, d + 1)?;
                let b = self.eval(&s[i + op.len()..], vars, d + 1)?;
                if op == "+"
                    && (s[..i].contains('"')
                        || s[i + 1..].contains('"')
                        || a.parse::<i64>().is_err()
                        || b.parse::<i64>().is_err())
                {
                    self.charge(a.len() + b.len(), d)?;
                    return Ok(a + &b);
                }
                let test = match op {
                    "||" => truth(&a) || truth(&b),
                    "&&" => truth(&a) && truth(&b),
                    "==" => a == b,
                    "!=" => a != b,
                    _ => {
                        let a = a.parse::<i64>().map_err(|_| "정수 식을 확인하세요.")?;
                        let b = b.parse::<i64>().map_err(|_| "정수 식을 확인하세요.")?;
                        match op {
                            ">" => a > b,
                            "<" => a < b,
                            ">=" => a >= b,
                            "<=" => a <= b,
                            _ => {
                                return Ok(if op == "+" {
                                    a.checked_add(b)
                                } else {
                                    a.checked_sub(b)
                                }
                                .ok_or(LIMIT)?
                                .to_string());
                            }
                        }
                    }
                };
                return Ok(test.to_string());
            }
        }
        if let Some(s) = s.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            return Ok(s.replace("\\\"", "\"").replace("%newline()", r"\n"));
        }
        if let Some(body) = s
            .strip_prefix("%splitstr(")
            .or_else(|| s.strip_prefix("%splitstr_regex("))
            .and_then(|t| t.strip_suffix(')'))
        {
            let params = args(body)?;
            let [input, delim] = params.as_slice() else {
                return Err("splitstr 인수가 필요합니다.".into());
            };
            let input = self.eval(input, vars, d + 1)?;
            let delim = self.eval(delim, vars, d + 1)?;
            if delim.is_empty() || input.contains(['"', ',']) {
                return Err("문자열 목록을 확인하세요.".into());
            }
            self.charge(input.len() * 4, d)?;
            let values = if s.starts_with("%splitstr_regex(") {
                if delim != "(?=[A-Z])" {
                    return Err("정규식 분할은 영문 대문자 경계만 지원합니다.".into());
                }
                let mut i = 0;
                let mut parts = Vec::new();
                for (j, c) in input.char_indices() {
                    if j > 0 && c.is_ascii_uppercase() {
                        parts.push(&input[i..j]);
                        i = j
                    }
                    if parts.len() >= 64 {
                        return Err(LIMIT.into());
                    }
                }
                parts.push(&input[i..]);
                parts
            } else {
                if input.matches(&delim).count() >= 64 {
                    return Err(LIMIT.into());
                }
                input.split(&delim).collect()
            };
            return Ok(format!(
                "[{}]",
                values
                    .into_iter()
                    .map(|item| format!(r#""{item}""#))
                    .collect::<Vec<_>>()
                    .join(",")
            ));
        }
        self.substitute(s, vars, d + 1)
    }

    fn call(&mut self, name: &str, raw: &str, vars: &Vars, d: usize) -> Result<String> {
        self.charge(raw.len(), d)?;
        let mut inputs = args(raw)?;
        let indirect;
        let name = if matches!(name, "%invoke_procedure" | "%call_user_func") {
            if inputs.is_empty() {
                return Err("함수 이름이 필요합니다.".into());
            }
            indirect = self.eval(inputs.remove(0), vars, d + 1)?;
            &indirect
        } else {
            name
        };
        if name == "%strpos" {
            let [text, search] = inputs.as_slice() else {
                return Err("strpos는 문자열과 검색어가 필요합니다.".into());
            };
            let text = self.eval(text, vars, d + 1)?;
            let search = self.eval(search, vars, d + 1)?;
            return Ok(text.find(&search).map_or_else(
                || "-1".into(),
                |i| text[..i].encode_utf16().count().to_string(),
            ));
        }
        if matches!(name, "%intval" | "%string") {
            let v = self.eval(
                inputs.first().ok_or("함수 인수가 필요합니다.")?,
                vars,
                d + 1,
            )?;
            if name == "%intval" && v.parse::<i64>().is_err() {
                return Err("정수 변환 오류".into());
            }
            return Ok(v);
        }
        let def = *self
            .defs
            .get(name)
            .ok_or("정의되지 않은 전처리 함수입니다.")?;
        if self.active.iter().any(|v| v == name) {
            return Err("전처리 순환 호출을 차단했습니다.".into());
        }
        self.charge(def.args.len(), d)?;
        let params = args(def.args)?;
        if inputs.len() > params.len() {
            return Err("함수 인수가 너무 많습니다.".into());
        }
        self.charge(vars.iter().map(|(k, v)| k.len() + v.len() + 32).sum(), d)?;
        let mut local = vars.clone();
        let mut named = HashMap::new();
        inputs.retain(|item| {
            if let Some((k, v)) = item.split_once('=')
                && k.trim_start().starts_with('$')
                && !v.starts_with('=')
            {
                named.insert(k.trim(), v.trim());
                return false;
            }
            true
        });
        for (i, param) in params.iter().enumerate() {
            let (key, default) = param
                .split_once('=')
                .map_or((*param, None), |(k, v)| (k, Some(v)));
            let arg = inputs
                .get(i)
                .copied()
                .or_else(|| named.remove(key.trim()))
                .or(default)
                .ok_or("필수 인수가 없습니다.")?;
            let value = self.eval(arg, vars, d + 1)?;
            local.insert(key.trim().into(), value);
        }
        if !named.is_empty() {
            return Err("매개변수 이름을 확인하세요.".into());
        }
        self.active.push(name.to_string());
        let result = if let Some(expr) = def.inline {
            self.eval(expr, &local, d + 1)
        } else {
            self.run(def.body, &mut local, d + 1)
        };
        self.active.pop();
        result
    }

    fn substitute(&mut self, mut s: &str, vars: &Vars, d: usize) -> Result<String> {
        self.charge(s.len(), d)?;
        let mut result = String::new();
        while !s.is_empty() {
            let first = s.chars().next().unwrap();
            if !first.is_ascii_alphanumeric() && !"_$%".contains(first) {
                result.push(first);
                s = &s[first.len_utf8()..];
                continue;
            }
            let n = 1 + s[1..]
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(s.len() - 1);
            let (key, tail) = s.split_at(n);
            s = tail;
            if let Some(rest) = tail.strip_prefix('(')
                && (self.defs.contains_key(key)
                    || matches!(
                        key,
                        "%invoke_procedure" | "%call_user_func" | "%intval" | "%string" | "%strpos"
                    ))
            {
                let end = find(rest, ")").ok_or("함수 호출의 닫는 괄호가 필요합니다.")?;
                let text = self.call(key, &rest[..end], vars, d + 1)?;
                self.charge(text.len(), d)?;
                result.push_str(&text);
                s = &rest[end + 1..];
            } else if let Some(value) = vars.get(key) {
                self.charge(value.len(), d)?;
                if let Some(path) = tail.strip_prefix('.')
                    && value.starts_with('{')
                    && value.ends_with('}')
                {
                    let end = path
                        .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                        .unwrap_or(path.len());
                    let field = &path[..end];
                    let entry = args(&value[1..value.len() - 1])?
                        .iter()
                        .find_map(|pair| {
                            let (k, v) = pair.split_once(':')?;
                            (k.trim().trim_matches('"') == field)
                                .then(|| v.trim().trim_matches('"'))
                        })
                        .ok_or("객체 필드를 확인하세요.")?;
                    result.push_str(entry);
                    s = &path[end..];
                } else {
                    result.push_str(value);
                    if let Some(t) = tail.strip_prefix("##") {
                        s = t
                    }
                }
            } else {
                if key.starts_with('$') && key.len() > 1 {
                    self.warnings
                        .push("정의되지 않은 변수는 원문을 유지합니다.".into());
                }
                if key.starts_with('%') && tail.starts_with('(') {
                    self.warnings
                        .push("일부 내장 함수는 입력 문구로 표시합니다.".into())
                }
                result.push_str(key)
            }
        }
        Ok(result)
    }

    fn run(&mut self, lines: &'a [&'a str], vars: &mut Vars, d: usize) -> Result<String> {
        self.charge(lines.len(), d)?;
        let mut out = String::new();
        let mut i = 0;
        while i < lines.len() {
            let raw = lines[i];
            i += 1;
            self.charge(raw.len(), d)?;
            let line = raw.trim();
            let s = line
                .strip_prefix("!unquoted ")
                .or_else(|| line.strip_prefix('!'));
            let Some(s) = s else {
                let value = self.substitute(raw, vars, d + 1)?;
                if value.trim_start().starts_with('!') {
                    return Err("새 전처리 지시문을 생성할 수 없습니다.".into());
                }
                out.push_str(&value);
                out.push('\n');
                continue;
            };
            let (key, rest) = s
                .split_once(char::is_whitespace)
                .map_or((s, ""), |(a, b)| (a, b.trim()));
            match key {
                "assert" => {
                    let condition = &rest[..find(rest, ":").unwrap_or(rest.len())];
                    let value = self.eval(condition, vars, d + 1)?;
                    match value.trim() {
                        "1" | "true" => {}
                        "0" | "false" => {
                            return Err(format!("{i}행 · 전처리 단언 조건이 거짓입니다."));
                        }
                        _ => return Err(format!("{i}행 · 전처리 단언 식을 확인하세요.")),
                    }
                }
                "procedure" | "function" => {
                    if d != 0 {
                        return Err("중첩 함수 정의는 지원하지 않습니다.".into());
                    }
                    let (name, tail) =
                        rest.split_once('(').ok_or("함수 인수 목록이 필요합니다.")?;
                    let j = find(tail, ")").ok_or("함수 선언의 닫는 괄호가 없습니다.")?;
                    let inline = tail[j + 1..].trim().strip_prefix("!return ");
                    let start = i;
                    if inline.is_none() {
                        let end = if key == "function" {
                            "!endfunction"
                        } else {
                            "!endprocedure"
                        };
                        i += lines[i..]
                            .iter()
                            .position(|l| l.trim() == end)
                            .ok_or("함수 종료 지시문이 필요합니다.")?;
                    }
                    self.defs.insert(
                        name.trim(),
                        Definition {
                            args: &tail[..j],
                            body: &lines[start..i],
                            inline,
                        },
                    );
                    if inline.is_none() {
                        i += 1
                    }
                }
                "return" if !self.active.is_empty() => return self.eval(rest, vars, d + 1),
                "if" | "ifdef" | "ifndef" | "while" => {
                    let end = if key == "while" {
                        "!endwhile"
                    } else {
                        "!endif"
                    };
                    let start = i;
                    let mut nested = 0;
                    let mut alt = None;
                    while i < lines.len() {
                        let part = lines[i].trim();
                        if nested == 0 && part == end {
                            break;
                        }
                        if part.starts_with("!if") || part.starts_with("!while ") {
                            nested += 1
                        }
                        if matches!(part, "!endif" | "!endwhile") {
                            nested -= 1
                        }
                        if part == "!else" && nested == 0 {
                            alt = Some(i)
                        }
                        i += 1;
                    }
                    if i == lines.len() {
                        return Err(format!("{end}가 필요합니다."));
                    }
                    let mut iterations = 0;
                    loop {
                        let yes = match key {
                            "ifdef" => vars.contains_key(rest),
                            "ifndef" => !vars.contains_key(rest),
                            _ => truth(&self.eval(rest, vars, d + 1)?),
                        };
                        if !yes {
                            if let Some(j) = alt {
                                out.push_str(&self.run(&lines[j + 1..i], vars, d + 1)?);
                                out.push('\n');
                            }
                            break;
                        }
                        if iterations >= 256 {
                            return Err(LIMIT.into());
                        }
                        out.push_str(&self.run(&lines[start..alt.unwrap_or(i)], vars, d + 1)?);
                        out.push('\n');
                        iterations += 1;
                        if key != "while" {
                            break;
                        }
                    }
                    i += 1;
                }
                "foreach" => {
                    let (key, list) = rest
                        .split_once(" in ")
                        .ok_or("foreach 대상 목록이 필요합니다.")?;
                    let list = self.eval(list, vars, d + 1)?;
                    let items = list
                        .strip_prefix('[')
                        .and_then(|v| v.strip_suffix(']'))
                        .ok_or("배열 형태의 목록이 필요합니다.")?;
                    let start = i;
                    i += lines[i..]
                        .iter()
                        .position(|l| l.trim() == "!endfor")
                        .ok_or("!endfor가 필요합니다.")?;
                    self.charge(vars.iter().map(|(k, v)| k.len() + v.len() + 32).sum(), d)?;
                    let mut local = vars.clone();
                    for item in args(items)? {
                        local.insert(key.into(), self.eval(item, vars, d + 1)?);
                        out.push_str(&self.run(&lines[start..i], &mut local, d + 1)?);
                        out.push(char::from(10));
                    }
                    i += 1;
                }
                "define" => {
                    let (id, val) = rest.split_once(char::is_whitespace).unwrap_or((rest, "1"));
                    if id.is_empty() || id.contains('(') {
                        return Err("단순 상수 이름이 필요합니다.".into());
                    }
                    vars.insert(id.into(), val.trim().to_string());
                }
                "undef" => {
                    vars.remove(rest);
                }
                _ if s.starts_with('$') || matches!(key, "local" | "global") => {
                    let assignment = if s.starts_with('$') { s } else { rest };
                    let (name, value) = assignment
                        .split_once('=')
                        .ok_or("상수 대입식이 필요합니다.")?;
                    let name = name.trim();
                    let id = name.trim_end_matches('?').trim();
                    if !name.ends_with('?') || !vars.contains_key(id) {
                        let value = self.eval(value, vars, d + 1)?;
                        vars.insert(id.into(), value);
                    }
                }
                "theme" | "pragma" | "option" => {
                    out.push_str(raw);
                    out.push('\n');
                }
                "endwhile" | "endif" | "else" | "endfunction" | "endprocedure" | "elseif"
                | "endfor" => {
                    return Err("전처리 제어문이 잘못되었거나 지원되지 않습니다.".into());
                }
                _ => self
                    .warnings
                    .push("일부 전처리 지시문은 실행하지 않았습니다.".into()),
            }
        }
        Ok(out.trim_end_matches('\n').to_string())
    }
}
pub(super) fn expand(source: &str) -> Result<(String, Vec<String>)> {
    check(source)?;
    if !source.lines().any(|s| s.trim_start().starts_with('!')) {
        let warnings = if source.lines().any(|l| l.contains('%') && l.contains('(')) {
            vec!["내장 함수가 포함된 문구를 확인하세요.".into()]
        } else {
            vec![]
        };
        return Ok((source.into(), warnings));
    }
    let lines = source.lines().collect::<Vec<_>>();
    let mut local = Local {
        defs: HashMap::new(),
        active: vec![],
        warnings: vec![],
        remaining: 4 * 1024 * 1024,
    };
    let result = local.run(&lines, &mut Vars::new(), 0)?;
    check(&result)?;
    local.warnings.sort();
    local.warnings.dedup();
    Ok((result, local.warnings))
}

// Only the prefix preceding a failed top-level assertion may appear. We
// re-evaluate the original block so comments do not skew the source position.
pub(super) fn assertion_report(text: &str) -> Option<super::Output> {
    use super::{Output, escape};
    if !text.starts_with("@startuml")
        || !text.ends_with("@enduml")
        || text.matches("@start").count() != 1
        || text.matches("@end").count() != 1
    {
        return None;
    }
    let error = expand(text).err()?;
    let line = error
        .strip_suffix("행 · 전처리 단언 조건이 거짓입니다.")?
        .parse::<usize>()
        .ok()?;
    let row = text.lines().nth(line.checked_sub(1)?)?.trim();
    let condition = row.strip_prefix("!assert ")?;
    let (expr, msg) = find(condition, ":").map_or((condition, ""), |i| {
        (&condition[..i], condition[i + 1..].trim().trim_matches('"'))
    });
    let warning = format!("{line}행 · 전처리 단언 실패 · 이후 처리 중단");
    let mut out = format!(
        r##"<rect width="100%" height="106" rx="6" fill="#fff1ee"/><text x="18" y="27" font-weight="bold">{warning}</text>"##
    );
    let mut width = 480usize;
    for (label, y) in [(expr, 57), (msg, 86)] {
        width = width.max(label.chars().count() * 16 + 40);
        out += &format!(r#"<text x="18" y="{y}">{}</text>"#, escape(label));
    }
    if width > 100_000 {
        return None;
    }
    let mut height = 106usize;
    let mut unsupported = vec![warning];
    let prefix = text.lines().take(line - 1).collect::<Vec<_>>().join("\n") + "\n@enduml";
    if let Ok(before) = super::render("plantuml", &prefix) {
        let bounds = before.svg.split_once("viewBox=\"")?.1.split_once('"')?.0;
        let mut size = bounds.split_whitespace().skip(2);
        width = width.max(size.next()?.parse::<f64>().ok()?.ceil() as usize);
        height = height.checked_add(size.next()?.parse::<f64>().ok()?.ceil() as usize)?;
        unsupported.extend(before.unsupported);
        out += &before
            .svg
            .replacen("<svg ", r#"<svg y="106" "#, 1)
            .replace(" data-flow-box=", " data-page-box=");
    }
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}" font-family="sans-serif" font-size="14"><g fill="#902a21">{out}</g></svg>"##
    );
    (svg.len() <= 8 * 1024 * 1024).then_some(Output { svg, unsupported })
}

// After local expansion an activity may contain a quoted, multi-line SALT form.
// Lay out directed transitions between those forms rather than rendering their markup.
pub(super) fn salt_activity(source: &str) -> Option<Result<super::Output>> {
    if !source.starts_with("@startuml") || !source.contains("{{salt") {
        return None;
    }
    if source.contains(r"{{salt\n") && source.contains("while (") {
        Some(condition_forms(source))
    } else if source.contains("(*)")
        && source
            .lines()
            .any(|line| line.trim_end().ends_with("{{salt"))
    {
        Some(form_flow(source))
    } else {
        None
    }
}

struct Form {
    svg: String,
    w: i32,
    h: i32,
}
const FORM_ERROR: &str = "SALT 활동의 연결, 양식 또는 별칭을 확인하세요.";
impl Form {
    fn parse(raw: &str, unsupported: &mut Vec<String>) -> Result<Self> {
        let mut rendered =
            super::specialty::render("salt", &format!("@startsalt\n{raw}\n@endsalt"))
                .ok_or(FORM_ERROR)??;
        unsupported.append(&mut rendered.unsupported);
        let svg = rendered.svg;
        let size = svg
            .split_once("viewBox=\"0 0 ")
            .and_then(|(_, t)| t.split_once('"'))
            .and_then(|(d, _)| d.split_once(' '))
            .ok_or(FORM_ERROR)?;
        let w = size.0.parse().map_err(|_| FORM_ERROR)?;
        let h = size.1.parse().map_err(|_| FORM_ERROR)?;
        Ok(Self { svg, w, h })
    }
    fn draw(&self, x: i32, y: i32, scale: f64) -> Result<String> {
        use std::fmt::Write;
        // SALT content is generated internally. Preserve hitboxes in page coordinates.
        let mut parts = self.svg.split(" data-flow-box=\"");
        let mut svg = format!(
            r#"<g class="salt-form" transform="translate({x} {y}) scale({scale})" text-anchor="start">{}"#,
            parts.next().unwrap()
        );
        for item in parts {
            let (coords, rest) = item.split_once('"').ok_or(FORM_ERROR)?;
            let mut values = coords.split_whitespace().map(str::parse::<f64>);
            let mut number = || values.next().ok_or(FORM_ERROR)?.map_err(|_| FORM_ERROR);
            let (a, b, w, h) = (number()?, number()?, number()?, number()?);
            write!(
                svg,
                r#" data-flow-box="{:.2} {:.2} {:.2} {:.2}"{rest}"#,
                x as f64 + a * scale,
                y as f64 + b * scale,
                w * scale,
                h * scale
            )
            .unwrap();
        }
        svg.push_str("</g>");
        Ok(svg)
    }
}

fn form_flow(source: &str) -> Result<super::Output> {
    use std::fmt::Write;
    let mut tail = source
        .strip_prefix("@startuml")
        .and_then(|s| s.strip_suffix("@enduml"))
        .ok_or(FORM_ERROR)?
        .trim();
    let mut warnings = Vec::new();
    let mut nodes = Vec::new();
    let mut aliases = HashMap::from([("(*)", (0i32, 0i32))]);
    let mut occupied = std::collections::HashSet::from([(0, 0)]);
    let mut last = (0i32, 0i32);
    let (mut w, mut h) = (0, 0);
    while !tail.is_empty() {
        let (head, body) = tail.split_once("{{salt").ok_or(FORM_ERROR)?;
        let head = head.trim().strip_suffix('"').ok_or(FORM_ERROR)?.trim();
        let arrow = head.split_whitespace().last().ok_or(FORM_ERROR)?;
        let id = head[..head.len() - arrow.len()].trim();
        let (x, y) = if id.is_empty() {
            last
        } else {
            *aliases.get(id).ok_or(FORM_ERROR)?
        };
        let (dx, dy) = match arrow {
            "-right->" | "-r->" | "->" => (1, 0),
            "-left->" | "-l->" => (-1, 0),
            "-down->" | "-d->" | "-->" => (0, 1),
            "-up->" | "-u->" => (0, -1),
            _ => return Err(FORM_ERROR.into()),
        };
        let (raw, after) = body.split_once("}}").ok_or(FORM_ERROR)?;
        let post = after.trim_start().strip_prefix('"').ok_or(FORM_ERROR)?;
        let (alias, more) = post.split_once('\n').unwrap_or((post, ""));
        tail = more.trim();
        let form = Form::parse(raw, &mut warnings)?;
        w = w.max(form.w);
        h = h.max(form.h);
        last = (x + dx, y + dy);
        while !occupied.insert(last) {
            last = if dx == 0 {
                (last.0 + 1, last.1)
            } else {
                (last.0, last.1 + 1)
            };
        }
        if !alias.trim().is_empty() {
            let name = alias.trim().strip_prefix("as ").ok_or(FORM_ERROR)?.trim();
            if name.is_empty() || aliases.insert(name, last).is_some() {
                return Err(FORM_ERROR.into());
            }
        }
        nodes.push(((x, y), last, form));
        if nodes.len() > 256 {
            return Err(LIMIT.into());
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (0, 0, 0, 0);
    for &(x, y) in &occupied {
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let width = (x1 - x0 + 1) * (w + 60);
    let height = (y1 - y0 + 1) * (h + 50);
    if width > 100000 || height > 120000 {
        return Err(LIMIT.into());
    }
    let cx = |x: i32| (x - x0) * (w + 60) + (w + 60) / 2;
    let cy = |y: i32| (y - y0) * (h + 50) + (h + 50) / 2;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}"><defs><marker id="flow-form" orient="auto" markerWidth="9" markerHeight="9" refX="8" refY="4"><path d="M0 0L8 4L0 8Z" fill="#48759d"/></marker></defs><circle cx="{}" cy="{}" r="10" fill="#163f62"/>"##,
        cx(0),
        cy(0)
    );
    let mut dims = HashMap::from([((0, 0), (20, 20))]);
    for &(from, to, ref form) in &nodes {
        let (fw, fh) = dims[&from];
        dims.insert(to, (form.w, form.h));
        let dx = (to.0 - from.0).signum();
        let dy = (to.1 - from.1).signum();
        let ax = cx(from.0) + dx * (fw / 2 - 2);
        let ay = cy(from.1) + dy * (fh / 2 - 2);
        let bx = cx(to.0) - dx * (form.w / 2 - 12);
        let by = cy(to.1) - dy * (form.h / 2 - 12);
        write!(svg,r##"<path class="transition" d="M{ax} {ay}L{bx} {by}" stroke="#48759d" stroke-width="2" marker-end="url(#flow-form)"/>"##).unwrap();
    }
    for (_, to, form) in nodes {
        svg.push_str(&form.draw(cx(to.0) - form.w / 2, cy(to.1) - form.h / 2, 1.)?)
    }
    svg.push_str("</svg>");
    Ok(super::Output {
        svg,
        unsupported: warnings,
    })
}

// Keep the activity renderer's branch routing and decision shape. A condition
// containing only an inline form gets a real SALT control layout in that diamond.
fn condition_forms(source: &str) -> Result<super::Output> {
    let mut result = super::draw_page("plantuml", source)?;
    let mut tail = result.svg.as_str();
    let mut rebuilt = String::new();
    let mut forms = source.split(r"{{salt\n").skip(1);
    while let Some((prefix, rest)) = tail.split_once("<g data-flow-box=\"") {
        rebuilt.push_str(prefix);
        rebuilt.push_str("<g data-flow-box=\"");
        let Some((box_attr, rest_after)) = rest.split_once("\" data-flow-label=\"") else {
            tail = rest;
            continue;
        };
        let Some((label, content)) = rest_after.split_once("\" data-id=\"") else {
            tail = rest;
            continue;
        };
        let cleaned = label
            .trim()
            .trim_start_matches(r"\n")
            .trim_end_matches(r"\n");
        if !cleaned.starts_with(r"{{salt\n") || !cleaned.ends_with("}}") {
            tail = rest;
            continue;
        }
        let (group, next) = content.split_once("</g>").ok_or(FORM_ERROR)?;
        if !group.contains("data-kind=\"decision\"") {
            tail = rest;
            continue;
        }
        let raw = forms
            .next()
            .and_then(|v| v.split_once(r"\n}}"))
            .ok_or(FORM_ERROR)?
            .0;
        let form = Form::parse(&raw.replace(r"\n", "\n"), &mut result.unsupported)?;
        let mut dims = box_attr.split_whitespace().map(str::parse::<i32>);
        let mut n = || dims.next().ok_or(FORM_ERROR)?.map_err(|_| FORM_ERROR);
        let (x, y, w, h) = (n()?, n()?, n()?, n()?);
        let scale = (w as f64 / (2. * form.w as f64))
            .min(h as f64 / (2. * form.h as f64))
            .min(1.);
        let (left, top) = (
            x + (w - (form.w as f64 * scale) as i32) / 2,
            y + (h - (form.h as f64 * scale) as i32) / 2,
        );
        let (shape, _) = group.split_once("<text ").ok_or(FORM_ERROR)?;
        rebuilt.push_str(box_attr);
        rebuilt.push_str("\" data-flow-label=\"\" data-id=\"");
        rebuilt.push_str(&shape.replace(label, "SALT"));
        rebuilt.push_str("</g>");
        rebuilt.push_str(&form.draw(left, top, scale)?);
        tail = next;
    }
    if forms.next().is_some() {
        result
            .unsupported
            .push("활동 조건 안의 일부 SALT 양식은 문구로 표시합니다.".into())
    }
    rebuilt.push_str(tail);
    result.svg = rebuilt;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::expand;
    #[test]
    fn local_calls_do_not_leak_parameters() {
        let (out, issues) = expand(
            r#"@startuml
!define CLIENT Alice
!$n=3
!function $twice($n) !return $n + $n
!procedure notify($to,$label="ok")
CLIENT -> $to : $label
!endprocedure
!if $n >= 2
notify("Bob")
!else
CLIENT -> Other
!endif
Bob -> CLIENT : $twice(4) / $n
@enduml"#,
        )
        .unwrap();
        assert!(issues.is_empty());
        assert_eq!(
            out,
            "@startuml\nAlice -> Bob : ok\nBob -> Alice : 8 / 3\n@enduml"
        )
    }
    #[test]
    fn bounded_iteration() {
        let (out,_)=expand("@startmindmap\n* 팀\n!foreach $name in [\"기획\",\"개발\"]\n** $name\n!endfor\n@endmindmap").unwrap();
        assert!(out.contains("** 기획\n** 개발"));
        assert!(expand("!while 1\nhello\n!endwhile").is_err());
        assert!(expand("!procedure foo()\nfoo()\n!endprocedure\nfoo()").is_err());
        assert!(expand("!$n=\"abc\"\n!while 1\n!$n=$n+$n\n!endwhile").is_err())
    }
    #[test]
    fn named_args_and_bounded_split() {
        let (out, _) = expand(
            r#"@startmindmap
!procedure item($a,$b="기본")
** $a-$b
!endprocedure
!$list = %splitstr_regex("AbcDefGhi", "(?=[A-Z])")
* 팀
!foreach $name in $list
item($name, $b="완료")
!endfor
@endmindmap"#,
        )
        .unwrap();
        assert!(out.contains("** Abc-완료\n** Def-완료\n** Ghi-완료"));
        assert!(expand("!$list = %splitstr_regex(\"abc\", \"unsupported\")").is_err());
    }
    #[test]
    fn external_operations_remain_blocked() {
        for line in [
            "!include x",
            "!include <stdlib>",
            "!includeurl https://example.com",
            "!import x",
            "%load_json(\"path\")",
            "%getenv(\"X\")",
            "!assert 0",
            "!define F !include\nF x",
        ] {
            assert!(
                expand(&format!("@startuml\n{line}\n@enduml")).is_err(),
                "{line}"
            );
        }
    }

    #[test]
    fn local_salt_procedure_builds_real_form_transitions() {
        let src = r#"@startuml
!unquoted procedure panel($v)
"{{salt
%invoke_procedure("_"+$v)
}}" as $v
!endprocedure
!procedure _start()
{+
()Email
[Next]
}
!endprocedure
!procedure _ok()
{+
[확인]
}
!endprocedure
(*) --> panel(start)
start -right-> panel(ok)
@enduml"#;
        let out = super::super::render("plantuml", src).unwrap();
        assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
        assert_eq!(out.svg.matches("class=\"transition\"").count(), 2);
        for label in ["data-control=\"radio\"", "Email", "Next", "확인"] {
            assert!(out.svg.contains(label))
        }
        assert!(!out.svg.contains("{{salt"));
        assert!(
            super::super::render("plantuml", &src.replace("panel(ok)", "panel(undefined)"))
                .is_err()
        );
        let expr = "@startuml\nstart\nwhile (\\n{{salt\\n{+\\n[Yes]|[No]\\n}\\n}}\\n) is (yes)\n:Wait;\nendwhile (no)\nstop\n@enduml";
        let out = super::super::render("plantuml", expr).unwrap();
        assert!(out.svg.contains("class=\"salt-form\""), "{}", out.svg);
        assert!(!out.svg.contains("{{salt"));
    }
}
