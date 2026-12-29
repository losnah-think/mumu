//! Indentation defines structure, never executable expressions. Nodes and edges
//! are built directly in the normal model. Source spans point to the original
//! lines, so the right panel can change labels without printing a new file.
mod modes;
use super::*;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Binding {
    pub id: String,
    pub kind: &'static str,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    pub quoted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub insert: Option<&'static str>,
    pub label: String,
}

#[derive(Clone, Copy)]
struct Row<'a> {
    raw: &'a str,
    text: &'a str,
    line: usize,
    depth: usize,
}

impl Row<'_> {
    fn bind(&self, kind: &'static str, id: String, token: &str, label: &str) -> Binding {
        let prefix = token.as_ptr() as usize - self.raw.as_ptr() as usize;
        let start = self.raw[..prefix].encode_utf16().count();
        Binding {
            id,
            kind,
            line: self.line,
            start,
            end: start + token.encode_utf16().count(),
            quoted: token.starts_with('"'),
            insert: None,
            label: label.into(),
        }
    }
}

pub(crate) fn detect(input: &str) -> bool {
    input
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .find(|s| !s.is_empty() && !s.starts_with('#') && !s.starts_with("//"))
        .is_some_and(|s| tokens(s, 1).is_ok_and(|v| v.last().is_some_and(|t| t.ends_with(':'))))
}

fn rows(input: &str) -> Result<Vec<Row<'_>>, Error> {
    let mut all = vec![];
    let mut unit = 0;
    for (i, raw) in input.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = i + 1;
        let parts = tokens(raw, line)?;
        let Some(last) = parts.last() else { continue };
        let indent = raw.len() - raw.trim_start().len();
        if !raw[..indent].bytes().all(|c| c == b' ') {
            return Err(err(line, "들여쓰기에는 탭 대신 공백을 쓰세요."));
        }
        if all.is_empty() {
            if indent > 0 {
                return Err(err(line, "제목은 첫 칸에서 시작하세요."));
            }
        } else {
            if unit == 0 {
                unit = indent
            }
            if indent == 0 || !indent.is_multiple_of(unit) {
                return Err(err(
                    line,
                    format!("본문은 공백 {}개씩 들여쓰세요.", unit.max(1)),
                ));
            }
            if indent / unit > 32 {
                return Err(err(line, "들여쓰기는 최대 32단계입니다."));
            }
        }
        let end = last.as_ptr() as usize - raw.as_ptr() as usize + last.len();
        all.push(Row {
            raw,
            text: &raw[indent..end],
            depth: indent.checked_div(unit).unwrap_or(0),
            line,
        });
    }
    Ok(all)
}

fn value(token: &str, line: usize) -> Result<String, Error> {
    if token.starts_with('"') {
        return label(token, line);
    }
    if token.contains(['"', '{', '}']) || token.contains("->") {
        return Err(err(line, "기호가 들어간 이름은 큰따옴표로 묶으세요."));
    }
    label(&serde_json::to_string(token).unwrap(), line)
}

fn word(s: &str) -> (&str, &str) {
    s.split_once(char::is_whitespace)
        .map_or((s, ""), |(w, r)| (w, r.trim_start()))
}

fn assignment(text: &str) -> (Option<&str>, &str) {
    if let Some((lhs, rhs)) = text.split_once('=')
        && !lhs.contains('"')
        && !lhs.trim().contains(char::is_whitespace)
        && !rhs.starts_with('=')
    {
        (Some(lhs.trim()), rhs.trim_start())
    } else {
        (None, text)
    }
}

// Find a branch separator without treating a quoted pipe as syntax.
fn condition(s: &str) -> (&str, Option<&str>) {
    let (mut quoted, mut escape) = (false, false);
    for (i, c) in s.char_indices() {
        if escape {
            escape = false
        } else if quoted && c == '\\' {
            escape = true
        } else if c == '"' {
            quoted = !quoted
        } else if !quoted && c == '|' {
            return (s[..i].trim_end(), Some(s[i + 1..].trim()));
        }
    }
    (s, None)
}

struct Tail<'a> {
    from: String,
    row: Row<'a>,
    text: String,
    token: Option<&'a str>,
}
impl<'a> Tail<'a> {
    fn new(from: String, row: Row<'a>) -> Self {
        Self {
            from,
            row,
            text: String::new(),
            token: None,
        }
    }
    fn branch(
        from: &str,
        row: Row<'a>,
        token: Option<&'a str>,
        default: &str,
    ) -> Result<Self, Error> {
        let text = if let Some(t) = token {
            value(t, row.line)?
        } else {
            default.into()
        };
        Ok(Self {
            from: from.into(),
            row,
            text,
            token,
        })
    }
}

struct Loop<'a> {
    test: String,
    exits: Vec<Tail<'a>>,
}
struct Program<'a> {
    d: Diagram,
    rows: Vec<Row<'a>>,
    next: usize,
    bindings: Vec<Binding>,
    loops: Vec<Loop<'a>>,
}

fn directive(s: &str) -> bool {
    let (name, rest) = word(s);
    // Steps may start with these two words, so the whole form has to match.
    let view = match name {
        "dimension" => matches!(rest, "2d" | "2.5d"),
        "icon" => word(rest).1.starts_with('"'),
        _ => false,
    };
    view || matches!(
        name,
        "direction"
            | "theme"
            | "position"
            | "style"
            | "owner"
            | "field"
            | "source"
            | "property"
            | "shape"
            | "require"
            | "lane"
            | "group"
    )
}

impl<'a> Program<'a> {
    fn statement(&mut self, r: Row<'a>) -> Result<(), Error> {
        let t = tokens(r.text, r.line)?;
        let n = self.d.nodes.len();
        let e = self.d.edges.len();
        body(&mut self.d, &mut vec![], &t, r.line)?;
        if let Some(new) = self.d.nodes.get(n) {
            self.bindings
                .push(r.bind("node", new.id.clone(), t[2], &new.label));
        }
        if let Some(edge) = self.d.edges.get(e)
            && !edge.label.is_empty()
            && let Some(token) = t.iter().find(|s| s.starts_with('"'))
        {
            self.bindings
                .push(r.bind("edge", e.to_string(), token, &edge.label))
        }
        Ok(())
    }
    fn add_node(
        &mut self,
        r: Row<'a>,
        name: Option<&str>,
        kind: &str,
        t: &str,
    ) -> Result<String, Error> {
        let id = match name {
            Some(s) => id(s, r.line)?,
            None => format!(
                "n{}",
                self.d.nodes.len()
                    + usize::from(!matches!(self.d.kind, Kind::Mindmap | Kind::Tree))
            ),
        };
        if self.d.nodes.len() >= 256 {
            return Err(err(r.line, "노드는 최대 256개입니다."));
        }
        if self.d.nodes.iter().any(|n| n.id == id) || self.d.groups.iter().any(|g| g.id == id) {
            return Err(err(
                r.line,
                format!("식별자 ‘{id}’가 중복되었습니다. 다른 이름을 지정하세요."),
            ));
        }
        let text = value(t, r.line)?;
        self.bindings.push(r.bind("node", id.clone(), t, &text));
        self.d.nodes.push(node(kind, id.clone(), text, r.line));
        Ok(id)
    }

    fn link(&mut self, tails: Vec<Tail<'a>>, to: &str, line: usize) -> Result<(), Error> {
        if self.d.edges.len() + tails.len() > 512 {
            return Err(err(line, "연결은 최대 512개입니다."));
        }
        for tail in tails {
            let key = self.d.edges.len().to_string();
            if let Some(token) = tail.token {
                self.bindings
                    .push(tail.row.bind("edge", key, token, &tail.text))
            } else if tail.text == "예"
                || (tail.text == "아니오" && tail.row.text.trim_end_matches(':').trim() == "else")
            {
                // A default branch has no literal span yet. Only a colon on its
                // own declaration may receive a label. Fall-through is read-only.
                let end = tail.row.text.len() - 1;
                let mut b = tail
                    .row
                    .bind("edge", key, &tail.row.text[end..end], &tail.text);
                b.insert = Some(if tail.text == "예" { " | " } else { " " });
                self.bindings.push(b);
            }
            self.d.edges.push(Edge {
                kind: "normal".into(),
                from: tail.from,
                to: to.into(),
                line: if tail.text.is_empty() {
                    line
                } else {
                    tail.row.line
                },
                label: tail.text,
            });
        }
        Ok(())
    }

    fn relation(&mut self, r: Row<'a>) -> Result<(), Error> {
        if let Some((from, tail)) = r.text.split_once("->")
            && !from.contains('"')
            && let Some((to, message)) = tail.split_once(':')
            && !to.contains('"')
        {
            let from = id(from.trim(), r.line)?;
            let to = id(to.trim(), r.line)?;
            if self.d.kind == Kind::Sequence {
                for name in [&from, &to] {
                    if !self.d.nodes.iter().any(|n| &n.id == name) {
                        let quoted = serde_json::to_string(name).unwrap();
                        body(&mut self.d, &mut vec![], &["actor", name, &quoted], r.line)?;
                    }
                }
            }
            let t = message.trim();
            let msg = value(t, r.line)?;
            self.bindings
                .push(r.bind("edge", self.d.edges.len().to_string(), t, &msg));
            connect(
                &mut self.d,
                &[&from, "->", &to, &serde_json::to_string(&msg).unwrap()],
                r.line,
            )
        } else {
            self.statement(r)
        }
    }

    fn tree(&mut self) -> Result<(), Error> {
        let mut parents = vec!["n0".to_owned()];
        while let Some(&r) = self.rows.get(self.next) {
            self.next += 1;
            if r.depth == 1
                && directive(r.text)
                && (self.d.kind != Kind::Tree || assignment(r.text).0.is_none())
            {
                self.statement(r)?;
                continue;
            }
            if r.depth > parents.len() {
                return Err(err(
                    r.line,
                    "하위 항목의 부모 뒤에 콜론을 쓰고 한 단계만 들여쓰세요.",
                ));
            }
            parents.truncate(r.depth);
            let title = r.text.strip_suffix(':');
            if title.is_some() {
                self.require_child(r)?
            }
            let text = title.unwrap_or(r.text).trim_end();
            let (name, text) = if self.d.kind == Kind::Tree {
                assignment(text)
            } else {
                (None, text)
            };
            let id = self.add_node(r, name, "branch", text)?;
            self.link(
                vec![Tail::new(parents[r.depth - 1].clone(), r)],
                &id,
                r.line,
            )?;
            if title.is_some() {
                parents.push(id)
            }
        }
        Ok(())
    }
    fn require_child(&self, row: Row<'a>) -> Result<(), Error> {
        if self
            .rows
            .get(self.next)
            .is_some_and(|r| r.depth == row.depth + 1)
        {
            Ok(())
        } else {
            Err(err(
                row.line,
                "콜론 다음 줄에 한 단계 들여쓴 내용이 필요합니다.",
            ))
        }
    }

    fn branch(
        &mut self,
        r: Row<'a>,
        name: Option<&str>,
        test: &'a str,
        incoming: Vec<Tail<'a>>,
        repeat: bool,
    ) -> Result<Vec<Tail<'a>>, Error> {
        let (mut r, mut test, mut name, mut incoming) = (r, test, name, incoming);
        let mut exits = vec![];
        loop {
            let clause = test
                .strip_suffix(':')
                .ok_or_else(|| err(r.line, "조건 뒤에 콜론(:)이 필요합니다."))?;
            let (title, positive) = condition(clause.trim_end());
            let key = self.add_node(r, name, "decision", title)?;
            self.link(incoming, &key, r.line)?;
            self.require_child(r)?;
            if repeat {
                self.loops.push(Loop {
                    test: key.clone(),
                    exits: vec![],
                })
            }
            let start = Tail::branch(&key, r, positive, "예")?;
            let arm = self.scope(r.depth + 1, vec![start])?;
            let no = Tail::branch(&key, r, None, "아니오")?;
            if repeat {
                self.link(arm, &key, r.line)?;
                exits = self.loops.pop().unwrap().exits;
            } else {
                exits.extend(arm);
                if let Some(&other) = self.rows.get(self.next)
                    && other.depth == r.depth
                {
                    if let Some(next) = other.text.strip_prefix("elif ") {
                        self.next += 1;
                        (r, test, name, incoming) = (other, next, None, vec![no]);
                        continue;
                    }
                    if other.text == "else:" || other.text.starts_with("else ") {
                        self.next += 1;
                        let title = other.text[4..]
                            .strip_suffix(':')
                            .ok_or_else(|| err(other.line, "else 뒤에 콜론이 필요합니다."))?
                            .trim();
                        let start = Tail::branch(
                            &key,
                            other,
                            (!title.is_empty()).then_some(title),
                            "아니오",
                        )?;
                        self.require_child(other)?;
                        exits.extend(self.scope(other.depth + 1, vec![start])?);
                        return Ok(exits);
                    }
                }
            }
            exits.push(no);
            return Ok(exits);
        }
    }
    fn scope(&mut self, depth: usize, mut tails: Vec<Tail<'a>>) -> Result<Vec<Tail<'a>>, Error> {
        while let Some(&r) = self.rows.get(self.next) {
            if r.depth < depth {
                break;
            }
            if r.depth > depth {
                return Err(err(
                    r.line,
                    "if, else, while 아래에서만 한 단계 들여쓸 수 있습니다.",
                ));
            }
            self.next += 1;
            if directive(r.text) {
                if depth > 1 {
                    return Err(err(r.line, "설정은 본문 첫 단계에 작성하세요."));
                }
                self.statement(r)?;
                continue;
            }
            let (name, s) = assignment(r.text);
            let (op, rest) = word(s);
            if matches!(op, "else" | "else:" | "elif") {
                return Err(err(
                    r.line,
                    "elif와 else는 if 바로 뒤에 같은 깊이로 쓰세요.",
                ));
            }
            if tails.is_empty() && !self.d.nodes.is_empty() && op != "start" {
                return Err(err(
                    r.line,
                    "이전 경로가 끝났습니다. 들여쓰기 또는 시작 위치를 확인하세요.",
                ));
            }
            if matches!(op, "if" | "while") {
                tails = self.branch(r, name, rest, tails, op == "while")?;
                continue;
            }
            if matches!(op, "break" | "continue" | "goto") {
                if name.is_some() || tails.is_empty() || op != "goto" && !rest.is_empty() {
                    return Err(err(r.line, "이동 구문의 위치와 인수를 확인하세요."));
                }
                if op == "goto" {
                    let target = id(rest, r.line)?;
                    if !self.d.nodes.iter().any(|n| n.id == target) {
                        return Err(err(r.line, format!("‘{target}’ 단계를 먼저 선언하세요.")));
                    }
                    self.link(tails, &target, r.line)?;
                } else {
                    let frame = self.loops.last_mut().ok_or_else(|| {
                        err(r.line, "break와 continue는 while 안에서만 쓸 수 있습니다.")
                    })?;
                    if op == "break" {
                        frame.exits.extend(tails)
                    } else {
                        let key = frame.test.clone();
                        self.link(tails, &key, r.line)?;
                    }
                }
                tails = vec![];
                continue;
            }
            if s.ends_with(':') {
                return Err(err(
                    r.line,
                    "if 조건: 또는 while 조건: 형식으로 작성하세요.",
                ));
            }
            if op == "start" && (!tails.is_empty() || depth > 1) {
                return Err(err(r.line, "start는 새 경로의 첫 단계에만 쓸 수 있습니다."));
            }
            let (kind, t) = if vocabulary(Kind::Flow).0.split_whitespace().any(|w| w == op) {
                if op == "decision" {
                    return Err(err(r.line, "조건은 if 조건: 형식으로 작성하세요."));
                }
                (
                    op,
                    if rest.is_empty() && matches!(op, "start" | "end") {
                        op
                    } else {
                        rest
                    },
                )
            } else {
                ("task", s)
            };
            let key = self.add_node(r, name, kind, t)?;
            if rest.is_empty() && matches!(kind, "start" | "end") {
                let b = self.bindings.last_mut().unwrap();
                b.start = b.end;
                b.insert = Some(" ");
            }
            self.link(tails, &key, r.line)?;
            tails = if kind == "end" {
                vec![]
            } else {
                vec![Tail::new(key, r)]
            }
        }
        Ok(tails)
    }
}

pub(super) fn parse(input: &str) -> Result<(Diagram, Vec<Binding>), Error> {
    let rows = rows(input)?;
    let header = *rows.first().ok_or_else(|| err(1, "제목을 입력하세요."))?;
    let (kind, name) = word(
        header
            .text
            .strip_suffix(':')
            .ok_or_else(|| err(header.line, "제목 뒤에 콜론이 필요합니다."))?,
    );
    let name = name.trim_end();
    let title = value(name, header.line)?;
    let d = new_diagram(kind, title, header.line)?;
    let mut p = Program {
        d,
        rows,
        next: 1,
        bindings: vec![],
        loops: vec![],
    };
    p.require_child(header)?;
    match p.d.kind {
        Kind::Flow => {
            let exits = p.scope(1, vec![])?;
            if let Some(t) = exits.iter().find(|t| !t.text.is_empty()) {
                return Err(err(
                    t.row.line,
                    "조건 또는 반복 뒤에 이어질 단계를 작성하세요.",
                ));
            }
        }
        Kind::Timeline | Kind::Waterfall => p.timed()?,
        Kind::Lifecycle | Kind::Dataflow => p.graph()?,
        Kind::Mindmap | Kind::Tree => {
            p.bindings
                .push(header.bind("node", "n0".into(), name, &p.d.title));
            p.tree()?;
        }
        kind => {
            for i in 1..p.rows.len() {
                let row = p.rows[i];
                if row.depth != 1 {
                    return Err(err(
                        row.line,
                        "이 유형의 선언은 첫 본문 행과 들여쓰기를 맞추세요.",
                    ));
                }
                if kind == Kind::Sequence {
                    p.relation(row)?
                } else {
                    p.statement(row)?
                }
            }
        }
    }
    Ok((p.d, p.bindings))
}
