// PlantUML decimal placeholders and dotted counters. Only local, known formatting
// tags are translated into SVG, and all literal text goes through the label renderer.
use super::ink;
const INVALID: &str = "autonumber 시작값, 증가량 또는 번호 형식을 확인하세요.";
#[derive(Default, Clone)]
pub(super) struct Number {
    pub text: String,
    pub color: Option<String>,
    pub bold: bool,
    pub underline: bool,
    pub italic: bool,
}
#[derive(Default)]
pub(super) struct Numbering {
    enabled: bool,
    next: Vec<i64>,
    step: i64,
    format: Number,
    digits: usize,
    last: String,
    expanded: usize,
}
impl Numbering {
    pub fn configure(&mut self, spec: &str) -> Result<bool, String> {
        let (numbers, pattern) = if let Some((op, fmt)) = spec.split_once('"') {
            (op.trim(), Some(fmt.strip_suffix('"').ok_or(INVALID)?))
        } else {
            (spec, None)
        };
        let mut fields = numbers.split_whitespace();
        let first = fields.next();
        match first {
            Some("stop") => {
                self.enabled = false;
                return Ok(fields.next().is_none() && pattern.is_none());
            }
            Some("inc") => {
                let key = fields.next().ok_or(INVALID)?;
                if key.len() != 1 || !key.as_bytes()[0].is_ascii_uppercase() {
                    return Err(INVALID.into());
                }
                let i = (key.as_bytes()[0] - b'A') as usize;
                let n = self.next.get_mut(i).ok_or(INVALID)?;
                *n = n.checked_add(1).ok_or(INVALID)?;
                self.next[i + 1..].fill(1);
                return Ok(fields.next().is_none() && pattern.is_none());
            }
            Some("resume") => {
                if self.next.is_empty() {
                    self.next.push(1);
                    self.step = 1;
                }
            }
            _ => {
                self.next = first
                    .unwrap_or("1")
                    .split('.')
                    .map(str::parse::<i64>)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| INVALID)?;
                if self.next.len() > 26 {
                    return Err(INVALID.into());
                }
                self.step = 1;
                self.format = Number::default();
                self.digits = 0;
            }
        }
        self.enabled = true;
        if let Some(s) = fields.next() {
            self.step = s.parse().map_err(|_| INVALID)?
        }
        if fields.next().is_some() {
            return Err(INVALID.into());
        }
        let Some(fmt) = pattern else { return Ok(true) };
        if fmt.len() > 512 {
            return Err(INVALID.into());
        }
        let mut sty = Number::default();
        let mut rest = fmt;
        while let Some((head, t)) = rest.split_once('<') {
            sty.text.push_str(head);
            let Some((tag, t)) = t.split_once('>') else {
                return Ok(false);
            };
            match tag {
                "b" => sty.bold = true,
                "u" => sty.underline = true,
                "i" => sty.italic = true,
                "/b" | "/u" | "/i" | "/font" => (),
                _ if tag.starts_with("font color=") => {
                    let Some(color) = ink(&tag[11..]) else {
                        return Ok(false);
                    };
                    sty.color = Some(color.to_owned())
                }
                _ => return Ok(false),
            }
            rest = t;
        }
        sty.text.push_str(rest);
        let Some(i) = sty.text.find(['0', '#']) else {
            return Ok(false);
        };
        let len = sty.text[i..]
            .bytes()
            .take_while(|c| matches!(c, b'0' | b'#'))
            .count();
        if sty.text[i + len..].contains(['0', '#']) {
            return Ok(false);
        }
        self.digits = sty.text[i..i + len].matches('0').count();
        sty.text.replace_range(i..i + len, "\0");
        self.format = sty;
        Ok(true)
    }
    pub fn advance(&mut self) -> Result<Option<Number>, String> {
        if !self.enabled {
            return Ok(None);
        }
        let mut n = self.format.clone();
        let mut val = self
            .next
            .iter()
            .map(|v| format!("{v:0width$}", width = self.digits))
            .collect::<Vec<_>>()
            .join(".");
        if !n.text.is_empty() {
            val = n.text.replacen('\0', &val, 1)
        }
        self.expanded += val.len();
        if self.expanded > 2097152 {
            return Err(INVALID.into());
        }
        self.last = val.clone();
        n.text = val;
        let counter = self.next.last_mut().ok_or(INVALID)?;
        *counter = counter.checked_add(self.step).ok_or(INVALID)?;
        Ok(Some(n))
    }
    pub fn interpolate(&mut self, text: &str) -> Result<String, String> {
        let count = text.matches("%autonumber%").count();
        self.expanded += count * self.last.len();
        if self.expanded > 2097152 {
            return Err(INVALID.into());
        }
        let text = if self.last.is_empty() {
            text.to_owned()
        } else {
            text.replace("%autonumber%", &self.last)
        };
        let mut rest = text.as_str();
        let mut result = String::with_capacity(text.len());
        while let Some((head, tail)) = rest.split_once("<U+") {
            result.push_str(head);
            if let Some(end) = tail.bytes().take(7).position(|c| c == b'>')
                && let Some(c) = u32::from_str_radix(&tail[..end], 16)
                    .ok()
                    .and_then(char::from_u32)
                    .filter(|c| !c.is_control())
            {
                result.push(c);
                rest = &tail[end + 1..];
            } else {
                result.push_str("<U+");
                rest = tail;
            }
        }
        result.push_str(rest);
        Ok(result)
    }
}
