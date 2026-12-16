//! Scalar spreadsheet expressions. Only IF skips evaluation of the unselected
//! branch. Both branches are still parsed, including function names and arity.
use serde_json::{Map, Value};

const MAX_BYTES: usize = 4096;
const MAX_ARGS: usize = 128;
const MAX_DEPTH: u8 = 32;
type ResultValue = Result<Value, String>;

/// Display a validated scalar without JSON quoting or a trailing `.0`.
pub(super) fn display(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) if n.is_f64() => n.as_f64().unwrap().to_string(),
        _ => value.to_string(),
    }
}

/// Parse a comma-separated argument list without surrounding parentheses.
pub(super) fn arguments(input: &str, vars: &Map<String, Value>) -> Result<Vec<Value>, String> {
    if input.len() > MAX_BYTES {
        return Err(format!("수식은 {MAX_BYTES}바이트까지 입력할 수 있습니다."));
    }
    Parser { rest: input, vars }.list(None, 0, true)
}

fn checked(n: f64) -> Result<f64, String> {
    // Keep integer arithmetic exact across Rust and the browser.
    if !n.is_finite() || n.abs() > 9_007_199_254_740_991.0 {
        return Err("수식의 숫자 범위를 초과했습니다.".into());
    }
    Ok(n)
}

pub(super) fn scalar(name: &str, v: &Value) -> ResultValue {
    match v {
        Value::Number(_) => number(numeric(v)?),
        Value::String(s) if s.len() > MAX_BYTES => {
            Err(format!("‘{name}’ 값은 {MAX_BYTES}바이트까지 허용됩니다."))
        }
        Value::String(_) | Value::Bool(_) => Ok(v.clone()),
        _ => Err(format!(
            "‘{name}’에는 숫자, 문자열 또는 불리언 값이 필요합니다."
        )),
    }
}

fn number(n: f64) -> ResultValue {
    let n = checked(n)?;
    Ok(if n.fract() == 0.0 {
        (n as i64).into()
    } else {
        n.into()
    })
}

fn numeric(v: &Value) -> Result<f64, String> {
    v.as_f64().ok_or_else(|| "숫자가 필요합니다.".into())
}

fn boolean(v: &Value) -> Result<bool, String> {
    v.as_bool()
        .ok_or_else(|| "true 또는 false가 필요합니다.".into())
}

fn concat(args: &[Value]) -> ResultValue {
    let mut text = String::new();
    for v in args {
        text.push_str(&display(v));
        if text.len() > MAX_BYTES {
            return Err(format!("수식 결과는 {MAX_BYTES}바이트까지 허용됩니다."));
        }
    }
    Ok(text.into())
}

fn binary(op: &str, a: Value, b: Value) -> ResultValue {
    match op {
        "&" => concat(&[a, b]),
        "+" => number(numeric(&a)? + numeric(&b)?),
        "-" => number(numeric(&a)? - numeric(&b)?),
        "*" => number(numeric(&a)? * numeric(&b)?),
        "/" => {
            let divisor = numeric(&b)?;
            if divisor == 0.0 {
                return Err("0으로 나눌 수 없습니다.".into());
            }
            number(numeric(&a)? / divisor)
        }
        _ => {
            let order = match (&a, &b) {
                (Value::String(x), Value::String(y)) => x.cmp(y),
                (Value::Bool(x), Value::Bool(y)) if matches!(op, "=" | "!=" | "<>") => x.cmp(y),
                (Value::Number(_), Value::Number(_)) => numeric(&a)?.total_cmp(&numeric(&b)?),
                _ => return Err("비교할 값의 형식이 올바르지 않습니다.".into()),
            };
            Ok(Value::Bool(match op {
                "=" => order.is_eq(),
                "<>" | "!=" => order.is_ne(),
                "<" => order.is_lt(),
                ">" => order.is_gt(),
                "<=" => order.is_le(),
                ">=" => order.is_ge(),
                _ => unreachable!(),
            }))
        }
    }
}

// Longer operators precede their prefixes. All binary operators associate left.
const OPS: &[(&str, u8)] = &[
    ("<>", 1),
    ("!=", 1),
    (">=", 1),
    ("<=", 1),
    ("=", 1),
    (">", 1),
    ("<", 1),
    ("&", 2),
    ("+", 3),
    ("-", 3),
    ("*", 4),
    ("/", 4),
];

struct Parser<'a> {
    rest: &'a str,
    vars: &'a Map<String, Value>,
}

impl Parser<'_> {
    fn take(&mut self, token: &str) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            return true;
        }
        false
    }

    fn expr(&mut self, min: u8, depth: u8, run: bool) -> ResultValue {
        if depth > MAX_DEPTH {
            return Err(format!(
                "수식은 최대 {MAX_DEPTH}단계까지 중첩할 수 있습니다."
            ));
        }
        let mut lhs = self.atom(depth + 1, run)?;
        while let Some(&(op, prec)) = OPS.iter().find(|&&(op, prec)| prec >= min && self.take(op)) {
            let rhs = self.expr(prec + 1, depth + 1, run)?;
            if run {
                lhs = binary(op, lhs, rhs)?;
            }
        }
        Ok(lhs)
    }

    fn atom(&mut self, depth: u8, run: bool) -> ResultValue {
        if self.take("(") {
            let result = self.expr(0, depth, run)?;
            if !self.take(")") {
                return Err("닫는 괄호가 필요합니다.".into());
            }
            return Ok(result);
        }
        let first = self.rest.chars().next().ok_or("수식에 값이 필요합니다.")?;
        if self.take("-") || self.take("+") {
            let v = self.expr(5, depth, run)?;
            return if run {
                number(numeric(&v)? * if first == '-' { -1.0 } else { 1.0 })
            } else {
                Ok(Value::Null)
            };
        }
        if first == '"' {
            let mut stream = serde_json::Deserializer::from_str(self.rest).into_iter::<String>();
            let text = stream
                .next()
                .and_then(Result::ok)
                .ok_or("문자열 표기가 올바르지 않습니다.")?;
            self.rest = &self.rest[stream.byte_offset()..];
            return Ok(text.into());
        }
        if first.is_ascii_digit() {
            let digits = |c: char| c.is_ascii_digit();
            let mut rest = self.rest.trim_start_matches(|c| digits(c) || c == '.');
            if let Some(exp) = rest.strip_prefix(['e', 'E']) {
                rest = exp
                    .strip_prefix(['+', '-'])
                    .unwrap_or(exp)
                    .trim_start_matches(digits);
            }
            let literal = &self.rest[..self.rest.len() - rest.len()];
            self.rest = rest;
            return number(serde_json::from_str(literal).map_err(|_| "잘못된 숫자입니다.")?);
        }
        if !first.is_alphabetic() && first != '_' {
            return Err(format!("수식에서 ‘{first}’ 기호를 사용할 수 없습니다."));
        }
        let rest = self
            .rest
            .trim_start_matches(|c: char| c.is_alphanumeric() || c == '_');
        let name = &self.rest[..self.rest.len() - rest.len()];
        self.rest = rest;
        if self.take("(") {
            return self.call(&name.to_ascii_uppercase(), depth, run);
        }
        if name.eq_ignore_ascii_case("true") || name.eq_ignore_ascii_case("false") {
            return Ok(Value::Bool(name.eq_ignore_ascii_case("true")));
        }
        if !run {
            return Ok(Value::Null);
        }
        let value = self
            .vars
            .get(name)
            .ok_or_else(|| format!("‘{name}’ 변수를 찾을 수 없습니다."))?;
        scalar(name, value)
    }

    fn list(&mut self, function: Option<&str>, depth: u8, run: bool) -> Result<Vec<Value>, String> {
        let mut args = Vec::new();
        loop {
            let end = match function {
                Some(_) => self.take(")"),
                None => self.rest.trim().is_empty(),
            };
            if end {
                return Ok(args);
            }
            if !args.is_empty() && !self.take(",") {
                return Err("인수 사이의 쉼표와 닫는 괄호를 확인하세요.".into());
            }
            if args.len() == MAX_ARGS {
                return Err(format!("함수 인수는 최대 {MAX_ARGS}개입니다."));
            }
            let active = run
                && match (function, args.len()) {
                    (Some("IF"), 1) => boolean(&args[0])?,
                    (Some("IF"), 2) => !boolean(&args[0])?,
                    _ => true,
                };
            args.push(self.expr(0, depth, active)?);
        }
    }

    fn call(&mut self, name: &str, depth: u8, run: bool) -> ResultValue {
        let mut args = self.list(Some(name), depth, run)?;
        match name {
            "IF" if args.len() != 3 => {
                return Err("IF에는 조건, 참 값, 거짓 값이 필요합니다.".into());
            }
            "NOT" if args.len() != 1 => return Err("NOT에는 인수 한 개가 필요합니다.".into()),
            "SUM" | "MIN" | "MAX" | "AND" | "OR" | "CONCAT" | "IF" | "NOT" => {}
            _ => return Err(format!("지원하지 않는 함수입니다. {name}")),
        }
        if args.is_empty() {
            return Err(format!("{name} 함수에 인수가 필요합니다."));
        }
        if !run {
            return Ok(Value::Null);
        }
        match name {
            "IF" => Ok(args.swap_remove(if boolean(&args[0])? { 1 } else { 2 })),
            "NOT" => Ok((!boolean(&args[0])?).into()),
            "CONCAT" => concat(&args),
            "AND" | "OR" => {
                let mut result = name == "AND";
                for arg in &args {
                    let value = boolean(arg)?;
                    result = if name == "AND" {
                        result && value
                    } else {
                        result || value
                    };
                }
                Ok(result.into())
            }
            _ => {
                let mut result = numeric(&args[0])?;
                for arg in &args[1..] {
                    let value = numeric(arg)?;
                    result = match name {
                        "MIN" => result.min(value),
                        "MAX" => result.max(value),
                        _ => checked(result + value)?,
                    };
                }
                number(result)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn calc(input: &str) -> Result<Vec<Value>, String> {
        let vars = json!({"매출_1": 1750, "비용": 250, "tax": 0.1, "검토": false, "items": []});
        arguments(input, vars.as_object().unwrap())
    }

    #[test]
    fn multiple_expressions_respect_precedence_and_types() {
        let args = calc(r#"매출_1-비용*2, sUm(1, 2, -3), (매출_1-비용)*tax, "합계 " & 1+2 & "원", 18/3/2, 1.2e+2"#).unwrap();
        assert_eq!(json!(args), json!([1250, 0, 150, "합계 3원", 3, 120]));
        assert_eq!(calc("  ").unwrap(), Vec::<Value>::new());
    }

    #[test]
    fn conditionals_and_strings() {
        let args=calc(r#"If(AnD(매출_1 >= 1000, OR(검토, NOT(FALSE))), CONCAT("승인, ", MiN(1, 2), "회"), 1/0), IF(false, 누락, MAX(비용, 3)), "a\"b\u0031", TRUE"#).unwrap();
        assert_eq!(json!(args), json!(["승인, 1회", 250, "a\"b1", true]));
        assert_eq!(display(&json!(1.0)), "1");
        assert_eq!(display(&json!(true)), "true");
        assert_eq!(display(&json!("12")), "12");
        assert_eq!(
            json!(calc(r#"1=1.0,1<>0,TRUE!=false,1<=1,1<2,2>1,"가"<"나""#).unwrap()),
            json!([true, true, true, true, true, true, true])
        );
    }

    #[test]
    fn rejects_invalid_tokens_types_and_calls() {
        for expr in [
            "1+",
            "1 2",
            "1,,2",
            "1,",
            "1)",
            "(3",
            "(1,2)",
            ".",
            "3e-",
            "1.2.3",
            "0x3",
            "1/0",
            "누락",
            "items",
            "false+1",
            r#""1"=1"#,
            "NOT(0)",
            "AND(false, 2)",
            "OR(1)",
            "IF(0,1,2)",
            "IF(true, 1, BAD())",
            "IF(false, (1+, 2)",
            "sum()",
            "SUM(1,)",
            "IF(,2,3)",
            "IF(true,1,2))",
            "MAX(1, false)",
            "NOT(false,true)",
            "IF(true,1)",
            "ENV(\"HOME\")",
            "5;6",
            "a.b",
            "[2]",
            r#""\z""#,
        ] {
            assert!(calc(expr).is_err(), "{expr}");
        }
    }

    #[test]
    fn enforces_bounds_on_literals_inputs_and_intermediate_results() {
        let vars = json!({"large":9_007_199_254_740_992_u64, "long":"가".repeat(1400), "s":"x".repeat(2100)});
        for expr in [
            "large",
            "long",
            "s & s",
            "CONCAT(s,s)",
            "1e500",
            "9007199254740992",
            "9007199254740991+1",
            "SUM(9007199254740991,1,-1)",
        ] {
            assert!(
                arguments(expr, vars.as_object().unwrap()).is_err(),
                "{expr}"
            );
        }
        assert!(calc(&"-".repeat(4097)).is_err());
        assert!(calc(&format!("{}1", "-".repeat(60))).is_err());
        assert!(calc(&format!("{}1{}", "(".repeat(45), ")".repeat(45))).is_err());
        assert!(calc(&format!("SUM({}1)", "1,".repeat(128))).is_err());
    }
}
