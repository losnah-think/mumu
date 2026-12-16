//! A data-only object literal. The fixed schema avoids recursive parsing and
//! preserves declaration order for variables and decision branches.
use super::{Template, Values, expr, name};
use serde_json::Value;
use std::collections::BTreeSet;

type Result<T> = std::result::Result<T, String>;

pub(super) fn matches(source: &str) -> bool {
    let first = source
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty() && !s.starts_with("//") && !s.starts_with('#'));
    first.is_some_and(|s| s.starts_with('{') || s.starts_with("/*"))
}

struct Reader<'a> {
    rest: &'a str,
    line: usize,
}

impl Reader<'_> {
    fn skip(&mut self) -> Result<()> {
        loop {
            let trimmed = self.rest.trim_start();
            self.line += self.rest[..self.rest.len() - trimmed.len()]
                .matches('\n')
                .count();
            self.rest = trimmed;
            if trimmed.starts_with("//") || trimmed.starts_with('#') {
                self.rest = &trimmed[trimmed.find('\n').unwrap_or(trimmed.len())..];
            } else if let Some(comment) = trimmed.strip_prefix("/*") {
                let (text, after) = comment
                    .split_once("*/")
                    .ok_or("주석 끝에 */가 필요합니다.")?;
                self.line += text.matches('\n').count();
                self.rest = after;
            } else {
                return Ok(());
            }
        }
    }

    fn take(&mut self, ch: char) -> Result<bool> {
        self.skip()?;
        if let Some(rest) = self.rest.strip_prefix(ch) {
            self.rest = rest;
            return Ok(true);
        }
        Ok(false)
    }

    fn expect(&mut self, ch: char) -> Result<()> {
        if self.take(ch)? {
            Ok(())
        } else {
            Err(format!("‘{ch}’이 필요합니다."))
        }
    }

    fn string(&mut self) -> Result<String> {
        self.skip()?;
        let mut chars = self.rest.chars();
        let Some(delim @ ('"' | '\'' | '`')) = chars.next() else {
            return Err("문자열을 따옴표로 감싸세요.".into());
        };
        // Convert only the delimiter. serde_json handles all JSON escapes,
        // including UTF-16 surrogate pairs and invalid control characters.
        let mut quoted = String::from("\"");
        while let Some(c) = chars.next() {
            if c == delim {
                self.rest = chars.as_str();
                quoted.push('"');
                return serde_json::from_str(&quoted)
                    .map_err(|_| "문자열의 이스케이프를 확인하세요.".into());
            }
            match c {
                '\\' => {
                    let next = chars.next().ok_or("이스케이프가 끝나지 않았습니다.")?;
                    if next != delim || delim == '"' {
                        quoted.push('\\');
                    }
                    quoted.push(next);
                }
                '"' => quoted.push_str("\\\""),
                _ => quoted.push(c),
            }
        }
        Err("문자열의 닫는 따옴표가 필요합니다.".into())
    }

    fn object(&mut self, mut read: impl FnMut(&mut Self, String) -> Result<()>) -> Result<()> {
        self.expect('{')?;
        let mut seen = BTreeSet::new();
        while !self.take('}')? {
            let key = if self.rest.starts_with(['"', '\'', '`']) {
                self.string()?
            } else {
                let end = self
                    .rest
                    .find(|c: char| c != '_' && !c.is_alphanumeric())
                    .unwrap_or(self.rest.len());
                let (id, rest) = self.rest.split_at(end);
                self.rest = rest;
                name(id)?
            };
            if !seen.insert(key.clone()) {
                return Err(format!("‘{key}’ 속성이 중복되었습니다."));
            }
            self.expect(':')?;
            read(self, key)?;
            if !self.take(',')? {
                self.expect('}')?;
                break;
            }
        }
        Ok(())
    }

    fn scalar(&mut self, key: &str) -> Result<Value> {
        self.skip()?;
        let value = if self.rest.starts_with(['"', '\'', '`']) {
            Value::String(self.string()?)
        } else {
            let end = self
                .rest
                .find(|c: char| c.is_whitespace() || matches!(c, ',' | '}' | '/'))
                .unwrap_or(self.rest.len());
            let (token, rest) = self.rest.split_at(end);
            self.rest = rest;
            if !token.starts_with(|c: char| c == '-' || c.is_ascii_digit() || c == 't' || c == 'f')
            {
                return Err("따옴표로 감싼 문자열, 숫자, true 또는 false를 쓰세요.".into());
            }
            serde_json::from_str(token).map_err(|_| "숫자 또는 불리언 값을 확인하세요.")?
        };
        expr::scalar(key, &value)
    }

    fn array<T>(&mut self, max: usize, read: fn(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        self.expect('[')?;
        let mut items = vec![];
        while !self.take(']')? {
            if items.len() == max {
                return Err(format!("목록은 {max}개까지 허용합니다."));
            }
            items.push(read(self)?);
            if !self.take(',')? {
                self.expect(']')?;
                break;
            }
        }
        Ok(items)
    }

    fn link(&mut self) -> Result<(usize, Vec<Value>)> {
        let line = self.line;
        let (mut from, mut to, mut when) = (None, None, None);
        self.object(|r, key| {
            match key.as_str() {
                "from" => from = Some(r.string()?),
                "to" => to = Some(r.string()?),
                "when" => when = Some(r.string()?),
                _ => {
                    return Err(format!(
                        "links의 ‘{key}’을 확인하세요. from, to, when만 허용합니다."
                    ));
                }
            }
            Ok(())
        })?;
        let (Some(from), Some(to)) = (from, to) else {
            return Err("연결마다 from과 to에 단계 ID를 적으세요.".into());
        };
        let mut args = vec![from.into(), to.into()];
        if let Some(label) = when {
            if label.trim().is_empty() {
                return Err("조건이 없으면 when을 생략하세요.".into());
            }
            args.push(label.into());
        }
        Ok((line, args))
    }

    fn step(&mut self) -> Result<Step> {
        let mut step = Step {
            line: self.line,
            ..Default::default()
        };
        self.object(|r, k| {
            match k.as_str() {
                "id" => step.id = Some(r.string()?),
                "next" => step.next = Some(r.string()?),
                "branches" => {
                    r.object(|r, label| {
                        if label.trim().is_empty() {
                            return Err("분기 조건을 입력하세요.".into());
                        }
                        step.branches.push((label, r.string()?));
                        Ok(())
                    })?;
                    if step.branches.len() < 2 {
                        return Err("branches에는 두 개 이상의 조건과 목적지가 필요합니다.".into());
                    }
                }
                "start" | "task" | "decision" | "end" if step.kind.is_empty() => {
                    step.kind = k;
                    step.label = r.string()?;
                }
                _ => {
                    return Err(format!(
                        "‘{k}’을 확인하세요. 단계마다 start, task, decision, end 중 하나만 씁니다."
                    ));
                }
            }
            Ok(())
        })?;
        Ok(step)
    }

    fn read(&mut self, t: &mut Template) -> Result<usize> {
        let mut title = None;
        let mut inputs = vec![];
        let mut vars = vec![];
        let mut steps = vec![];
        let mut links = vec![];
        self.object(|r, k| match k.as_str() {
            "title" => {
                title = Some((r.line, r.string()?));
                Ok(())
            }
            "inputs" | "vars" => r.object(|r, key| {
                let list = if k == "inputs" {
                    &mut inputs
                } else {
                    &mut vars
                };
                list.push((r.line, key.clone(), r.scalar(&key)?));
                Ok(())
            }),
            "steps" => {
                steps = r.array(256, Self::step)?;
                Ok(())
            }
            "links" => {
                links = r.array(512, Self::link)?;
                if links.is_empty() {
                    return Err("links에는 연결이 하나 이상 필요합니다.".into());
                }
                Ok(())
            }
            _ => Err(format!(
                "알 수 없는 속성 ‘{k}’입니다. title, inputs, vars, steps, links만 허용합니다."
            )),
        })?;
        self.take(';')?;
        self.skip()?;
        if !self.rest.is_empty() {
            return Err("객체 하나만 입력하세요.".into());
        }
        let last = self.line;
        let (line, title) = title.ok_or("title에 제목을 입력하세요.")?;
        if steps.is_empty() {
            return Err("steps에 한 단계 이상 입력하세요.".into());
        }
        for (op, items) in [("입력", inputs), ("변수", vars)] {
            for (line, key, value) in items {
                self.line = line;
                let v = match value {
                    Value::String(s) if op == "변수" => resolve(&s, &t.vars)?,
                    literal => literal,
                };
                t.apply(line, op, &[key.into(), v])?;
                t.limits()?;
            }
        }
        self.line = line;
        t.apply(line, "흐름", &[resolve(&title, &t.vars)?])?;
        t.explicit = !links.is_empty();
        for step in steps {
            self.line = step.line;
            step.append(t)?;
            t.limits()?;
        }
        for (line, args) in links {
            self.line = line;
            t.apply(line, "연결", &args)?;
        }
        Ok(last)
    }
}

#[derive(Default)]
struct Step {
    line: usize,
    id: Option<String>,
    kind: String,
    label: String,
    next: Option<String>,
    branches: Vec<(String, String)>,
}

impl Step {
    fn append(self, t: &mut Template) -> Result<()> {
        let id = self.id.unwrap_or_else(|| format!("_n{}", t.nodes.len()));
        let label = expr::display(&resolve(&self.label, &t.vars)?);
        let has_branches = !self.branches.is_empty();
        if t.explicit && (has_branches || self.next.is_some()) {
            return Err("links와 next 또는 branches를 함께 사용할 수 없습니다.".into());
        }
        if self.kind.is_empty() {
            return Err("start, task, decision, end 중 하나를 지정하세요.".into());
        }
        if !t.explicit && (self.kind == "decision") != has_branches {
            return Err(
                "start, task, decision, end 중 하나를 쓰고 decision에는 branches를 지정하세요."
                    .into(),
            );
        }
        let link = matches!(self.kind.as_str(), "start" | "task");
        if let Some(next) = &self.next {
            if !link {
                return Err("next는 start와 task에만 쓸 수 있습니다.".into());
            }
            t.edge(self.line, &id, next, "")?;
        }
        for (guard, to) in self.branches {
            t.edge(self.line, &id, &to, &guard)?;
        }
        t.node(
            self.line,
            &self.kind,
            &id,
            &label,
            link && self.next.is_none(),
        )
    }
}

fn resolve(text: &str, vars: &Values) -> Result<Value> {
    if let Some(expression) = text.strip_prefix('=') {
        let mut args = expr::arguments(expression, vars)?;
        if args.len() != 1 {
            return Err("등호 뒤에 하나의 수식을 입력하세요.".into());
        }
        return Ok(args.pop().unwrap());
    }
    let mut rest = text;
    let mut out = String::new();
    while let Some((literal, tail)) = rest.split_once("${") {
        out.push_str(literal);
        let (key, after) = tail
            .split_once('}')
            .ok_or("변수 참조에 닫는 중괄호가 필요합니다.")?;
        let key = key.trim();
        let v = vars
            .get(key)
            .ok_or_else(|| format!("‘{key}’ 변수를 찾을 수 없습니다."))?;
        out.push_str(&expr::display(v));
        if out.len() > 4096 {
            return Err("문자열 결과는 4096바이트까지 허용됩니다.".into());
        }
        rest = after;
    }
    out.push_str(rest);
    expr::scalar("문자열", &out.into())
}

pub(super) fn compile(source: &str, t: &mut Template) -> Result<usize> {
    let mut reader = Reader {
        rest: source,
        line: 1,
    };
    reader
        .read(t)
        .map_err(|e| format!("{}행 · {e}", reader.line))
}
