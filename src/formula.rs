//! Local templates compile to ordinary .flow. A template and its inputs are
//! never embedded in the result. All output is validated by the normal parser.
mod expr;
mod javascript;
use crate::parser;
use serde_json::{Map, Value};

type Values = Map<String, Value>;
type Row = (usize, String);

fn name(text: &str) -> Result<String, String> {
    parser::id(text, 1).map_err(|e| e.error)
}

fn quote(text: &str) -> String {
    Value::String(text.into()).to_string()
}

fn split_arrow(s: &str) -> Option<(&str, &str)> {
    s.split_once('→').or_else(|| s.split_once("->"))
}

// Natural lines and spreadsheet functions share the same node/edge builder.
fn natural(line: &str) -> Result<(&str, Vec<Value>), String> {
    let (kind, body) = match line.split_once(char::is_whitespace) {
        Some(("흐름", title)) => return Ok(("흐름", vec![title.trim().into()])),
        Some((word @ ("시작" | "단계" | "종료"), text)) => (word, text.trim()),
        _ => ("단계", line),
    };
    let mut args = vec![];
    let body = match body.split_once(" = ") {
        Some((id, label)) => {
            args.push(id.trim().into());
            label.trim()
        }
        None => body,
    };
    if let Some((question, branches)) = body.split_once('?')
        && let Some((yes, no)) = branches.split_once('|')
        && kind == "단계"
    {
        args.push(question.trim().into());
        for part in [yes, no] {
            let (guard, to) =
                split_arrow(part).ok_or("분기는 승인 → 발주 | 반려 → 보완 형식입니다.")?;
            args.extend([Value::from(guard.trim()), Value::from(to.trim())]);
        }
        return Ok(("분기", args));
    }
    if let Some((label, to)) = split_arrow(body) {
        if args.is_empty() || kind != "단계" {
            return Err("목적지를 지정할 때는 보완 = 사유 확인 → 검토 형식을 사용하세요.".into());
        }
        args.extend([Value::from(label.trim()), Value::from(to.trim())]);
    } else {
        args.push(body.into());
    }
    Ok((kind, args))
}

#[derive(Default)]
struct Template {
    vars: Values,
    inputs: Values,
    defaults: Values,
    nodes: Vec<Row>,
    edges: Vec<Row>,
    pending: Option<String>,
    explicit: bool,
}

impl Template {
    fn edge(&mut self, line: usize, from: &str, to: &str, label: &str) -> Result<(), String> {
        let mut text = format!("    {} -> {}", name(from)?, name(to)?);
        if !label.is_empty() {
            text.push_str(&format!(" when {}", quote(label)));
        }
        self.edges.push((line, text));
        Ok(())
    }

    fn statement(&mut self, line: usize, source: &str) -> Result<(), String> {
        let (op, values) = if let Some(call) = source.strip_prefix('=') {
            let (op, args) = call
                .strip_suffix(')')
                .and_then(|s| s.split_once('('))
                .ok_or("함수는 =단계(\"업무명\") 형식으로 작성하세요.")?;
            (op.trim(), expr::arguments(args, &self.vars)?)
        } else {
            natural(source)?
        };
        self.apply(line, op, &values)
    }

    fn apply(&mut self, line: usize, op: &str, values: &[Value]) -> Result<(), String> {
        let args: Vec<_> = values.iter().map(expr::display).collect();
        let args = args.as_slice();
        if matches!(op, "입력" | "변수") {
            let [key, _] = args else {
                return Err(format!("={op}(\"이름\", 값) 형식입니다."));
            };
            name(key)?;
            if key.eq_ignore_ascii_case("true")
                || key.eq_ignore_ascii_case("false")
                || self.vars.contains_key(key)
            {
                return Err(format!("‘{key}’은 이미 사용한 이름입니다."));
            }
            let mut value = values[1].clone();
            if op == "입력" {
                self.defaults.insert(key.clone(), value.clone());
            }
            if op == "입력"
                && let Some(v) = self.inputs.remove(key)
            {
                if !(v.is_string() && value.is_string()
                    || v.is_number() && value.is_number()
                    || v.is_boolean() && value.is_boolean())
                {
                    return Err(format!("‘{key}’의 외부 값과 기본값의 자료형이 다릅니다."));
                }
                value = expr::scalar(key, &v)?;
            }
            self.vars.insert(key.clone(), value);
            return Ok(());
        }
        if self.nodes.is_empty() {
            let ("흐름", [title]) = (op, args) else {
                return Err("첫 줄에 흐름과 제목을 적어 주세요.".into());
            };
            self.nodes.push((line, format!("flow {} {{", quote(title))));
            return Ok(());
        }
        if op == "연결" {
            let [from, to, rest @ ..] = args else {
                return Err("연결에는 출발과 도착이 필요합니다.".into());
            };
            if rest.len() > 1 {
                return Err("연결에는 조건을 하나만 넣을 수 있습니다.".into());
            }
            return self.edge(line, from, to, rest.first().map_or("", String::as_str));
        }
        let auto = format!("_n{}", self.nodes.len());
        let (kind, id, label) = match (op, args) {
            ("시작", [text]) => ("start", &auto, text),
            ("시작", [id, text]) => ("start", id, text),
            ("단계", [text]) => ("task", &auto, text),
            ("단계", [id, text]) => ("task", id, text),
            ("단계", [id, text, to]) => {
                self.edge(line, id, to, "")?;
                ("task", id, text)
            }
            ("종료", [text]) => ("end", &auto, text),
            ("종료", [id, text]) => ("end", id, text),
            ("조건", [id, text]) if self.explicit => ("decision", id, text),
            ("조건", _) => {
                return Err(
                    "=조건은 =연결과 함께 사용하세요. 두 갈래는 =분기로 그릴 수 있습니다.".into(),
                );
            }
            ("분기", [.., text, yes, a, no, b]) if args.len() <= 6 => {
                let id = if args.len() == 6 { &args[0] } else { &auto };
                if yes.trim().is_empty() || no.trim().is_empty() || yes == no {
                    return Err("두 분기에 서로 다른 조건 이름을 적어 주세요.".into());
                }
                self.edge(line, id, a, yes)?;
                self.edge(line, id, b, no)?;
                ("decision", id, text)
            }
            ("흐름", _) => return Err("흐름 제목은 한 번만 지정하세요.".into()),
            _ => return Err(format!("‘{op}’ 함수 이름과 인수 개수를 확인하세요.")),
        };
        self.node(
            line,
            kind,
            id,
            label,
            kind == "start" || kind == "task" && args.len() < 3,
        )
    }

    fn node(
        &mut self,
        line: usize,
        kind: &str,
        id: &str,
        label: &str,
        link_next: bool,
    ) -> Result<(), String> {
        self.nodes
            .push((line, format!("    {kind} {} {}", name(id)?, quote(label))));
        if let Some(from) = self.pending.take()
            && kind != "start"
        {
            self.edge(line, &from, id, "")?;
        }
        if !self.explicit && link_next {
            self.pending = Some(id.to_owned());
        }
        Ok(())
    }

    fn limits(&self) -> Result<(), String> {
        if self.nodes.len() > 257 || self.edges.len() > 512 || self.vars.len() > 256 {
            return Err("단계 256개, 연결 512개, 변수 256개까지 허용합니다.".into());
        }
        Ok(())
    }
}

pub fn compile(source: &str, variables: &str) -> Result<String, String> {
    compile_with_inputs(source, variables).map(|(flow, _)| flow)
}

pub(crate) fn compile_with_inputs(
    source: &str,
    variables: &str,
) -> Result<(String, Values), String> {
    if source.len() > 256 * 1024 || variables.len() > 256 * 1024 {
        return Err("문법과 외부 값은 각각 256 KiB 이하여야 합니다.".into());
    }
    let inputs: Values =
        serde_json::from_str(variables).map_err(|_| "외부 값에는 JSON 객체를 입력하세요.")?;
    let source = source.trim_start_matches('\u{feff}');
    let mut t = Template {
        inputs,
        ..Default::default()
    };
    let object = javascript::matches(source);
    let last = if object {
        javascript::compile(source, &mut t)?
    } else {
        let rows = source.lines().map(str::trim);
        // In explicit graph mode, declaring nodes never implies a link.
        t.explicit = rows.clone().any(|s| {
            s.strip_prefix('=')
                .and_then(|s| s.split_once('('))
                .is_some_and(|(f, _)| f.trim() == "연결")
        });
        let mut last = 1;
        for (i, line) in rows.enumerate() {
            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                continue;
            }
            last = i + 1;
            t.statement(last, line)
                .and_then(|_| t.limits())
                .map_err(|e| format!("{last}행 · {e}"))?;
        }
        last
    };
    if let Some(key) = t.inputs.keys().next() {
        let declaration = if object { "inputs" } else { "=입력" };
        return Err(format!(
            "‘{key}’은 {declaration}에 선언되지 않은 외부 값입니다."
        ));
    }
    if t.nodes.len() < 2 {
        return Err("흐름 제목과 단계를 적어 주세요.".into());
    }
    t.nodes.extend(t.edges);
    t.nodes.push((last, "}".into()));
    let flow = t
        .nodes
        .iter()
        .map(|(_, s)| s.as_str())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    parser::parse(&flow).map_err(|e| format!("{}행 · {}", t.nodes[e.line - 1].0, e.error))?;
    Ok((flow, t.defaults))
}
