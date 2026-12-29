mod easy;
use crate::{Diagram, Edge, Error, Group, Kind, Node};
pub use easy::Binding;
pub(crate) use easy::detect as indented;
use std::collections::HashSet;

const MAX_BYTES: usize = 256 * 1024;

fn err(line: usize, message: impl Into<String>) -> Error {
    Error {
        line,
        error: message.into(),
    }
}

pub(crate) fn tokens(mut text: &str, line: usize) -> Result<Vec<&str>, Error> {
    let mut out = Vec::new();
    while !text.is_empty() {
        text = text.trim_start();
        if text.is_empty() || text.starts_with('#') || text.starts_with("//") {
            break;
        }
        let n = if text.starts_with("->") {
            2
        } else if text.starts_with(['{', '}']) {
            1
        } else if text.starts_with('"') {
            let mut iter = text.char_indices().skip(1);
            loop {
                match iter.next() {
                    Some((_, '\\')) => {
                        iter.next();
                    }
                    Some((i, '"')) => break i + 1,
                    Some(_) => {}
                    None => return Err(err(line, "큰따옴표를 닫아 주세요.")),
                }
            }
        } else {
            text.char_indices()
                .find(|(i, c)| {
                    c.is_whitespace()
                        || "{}\"#".contains(*c)
                        || text[*i..].starts_with("->")
                        || text[*i..].starts_with("//")
                })
                .map_or(text.len(), |(i, _)| i)
        };
        if out.len() >= 2 * 512 + 3 {
            return Err(err(line, "한 행의 연결이 512개를 초과합니다."));
        }
        out.push(&text[..n]);
        text = &text[n..];
    }
    Ok(out)
}

fn label(s: &str, line: usize) -> Result<String, Error> {
    checked_label(s, line, false)
}

fn checked_label(s: &str, line: usize, multiline: bool) -> Result<String, Error> {
    let v: String =
        serde_json::from_str(s).map_err(|_| err(line, "올바른 큰따옴표 문자열이 필요합니다."))?;
    if v.trim().is_empty()
        || v.chars().count() > 200
        || v.starts_with('\n')
        || v.ends_with('\n')
        || v.chars().any(|c| {
            (c.is_control() && !(multiline && c == '\n')) || matches!(c, '\u{fffe}' | '\u{ffff}')
        })
    {
        return Err(err(
            line,
            "제목과 항목은 제어문자 없이 1~200자로 작성해 주세요.",
        ));
    }
    Ok(v)
}

pub(crate) fn id(s: &str, line: usize) -> Result<String, Error> {
    if s.is_empty()
        || s.chars().count() > 64
        || !s
            .chars()
            .enumerate()
            .all(|(i, c)| c == '_' || c.is_alphabetic() || (i > 0 && c.is_numeric()))
    {
        return Err(err(
            line,
            "식별자는 문자나 _로 시작하며 문자, 숫자, _를 합쳐 64자까지 허용합니다.",
        ));
    }
    Ok(s.into())
}

fn node(kind: &str, id: String, label: String, line: usize) -> Node {
    Node {
        kind: kind.into(),
        id,
        label,
        line,
        pos: None,
        source: None,
        group: None,
        details: Vec::new(),
        shape: None,
        owner: None,
        properties: Default::default(),
    }
}

fn coord(s: &str, line: usize) -> Result<i32, Error> {
    s.parse::<i32>()
        .ok()
        .filter(|n| (-50000..=50000).contains(n))
        .ok_or_else(|| err(line, "위치 좌표는 -50000부터 50000 사이의 정수입니다."))
}

pub(crate) fn vocabulary(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Flow | Kind::Swimlane => (
            "start task decision end document database process io subprocess",
            "conditional default",
        ),
        Kind::Mindmap | Kind::Tree | Kind::Timeline | Kind::Waterfall => ("", ""),
        Kind::Dataflow => (
            "input output ingest transform stream consumer process storage frontend backend database cloud security messagebus external",
            "batch stream async security emphasis dashed",
        ),
        Kind::Lifecycle => (
            "start state active waiting decision success failure neutral external end",
            "retry timeout security emphasis dashed",
        ),
        Kind::Sequence => ("actor object", "sync async return"),
        Kind::Erd => (
            "table entity",
            "one_to_one one_to_many many_to_one many_to_many",
        ),
        Kind::Class => (
            "class interface abstract enum",
            "inherits implements composition aggregation association dependency",
        ),
        Kind::C4 => (
            "person system external container component database",
            "uses",
        ),
        Kind::Architecture => (
            "client service database queue gateway external server cache storage function frontend backend cloud security messagebus",
            "sync async return dependency security emphasis dashed",
        ),
        Kind::Ml => (
            "input output layer conv pooling attention transformer rnn lstm gru linear loss activation",
            "skip",
        ),
        Kind::Sysml => (
            "block part port requirement constraint value testcase",
            "composition aggregation inherits connector contains derive satisfy verify refine trace binding",
        ),
        Kind::Bpmn => (
            "start end task user service script manual send receive rule event timer message gateway parallel inclusive complex data annotation",
            "conditional default message association",
        ),
        Kind::Network => (
            "router switch firewall loadbalancer server storage nas pc laptop ap cloud",
            "physical logical vpn",
        ),
    }
}

fn connect(d: &mut Diagram, t: &[&str], line: usize) -> Result<(), Error> {
    let (parts, relation) = match t {
        [parts @ .., "as", relation] if parts.len() >= 3 && parts.last() != Some(&"->") => {
            (parts, *relation)
        }
        _ => (t, "normal"),
    };
    let allowed = vocabulary(d.kind).1;
    if relation != "normal" && !allowed.split_whitespace().any(|v| v == relation) {
        return Err(err(
            line,
            format!("허용하는 연결 종류는 normal {allowed}입니다."),
        ));
    }
    let (path, text) = match parts {
        [a, "->", b, "\"\""] if d.kind == Kind::Sequence => (vec![*a, *b], String::new()),
        [a, "->", b, msg] => (vec![*a, *b], label(msg, line)?),
        [a, "->", b, "when", cond]
            if matches!(
                d.kind,
                Kind::Flow | Kind::Bpmn | Kind::Swimlane | Kind::Lifecycle
            ) =>
        {
            (vec![*a, *b], label(cond, line)?)
        }
        _ if d.kind == Kind::Sequence => {
            return Err(err(
                line,
                "발신자 -> 수신자 \"메시지\" 형식으로 입력하세요.",
            ));
        }
        _ if parts.len() >= 3
            && parts.len() % 2 == 1
            && parts.iter().skip(1).step_by(2).all(|s| *s == "->") =>
        {
            (parts.iter().step_by(2).copied().collect(), String::new())
        }
        _ => {
            return Err(err(
                line,
                "연결은 A -> B 또는 A -> B \"설명\" as 관계 형식입니다.",
            ));
        }
    };
    if d.edges.len() + path.len() - 1 > 512 {
        return Err(err(line, "연결은 최대 512개입니다."));
    }
    for pair in path.windows(2) {
        d.edges.push(Edge {
            from: id(pair[0], line)?,
            to: id(pair[1], line)?,
            kind: relation.into(),
            label: text.clone(),
            line,
        });
    }
    Ok(())
}

pub(crate) fn shape_name(s: &str) -> bool {
    s.len() <= 128
        && s.starts_with("mxgraph.")
        && s.split('.').all(|p| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        })
}

fn timed(kind: Kind) -> bool {
    matches!(kind, Kind::Timeline | Kind::Waterfall)
}

fn body(d: &mut Diagram, parents: &mut Vec<String>, t: &[&str], line: usize) -> Result<(), Error> {
    let outer = parents.len() <= 1;
    match t {
        [_, "->", ..]
            if !matches!(
                d.kind,
                Kind::Mindmap | Kind::Tree | Kind::Timeline | Kind::Waterfall
            ) =>
        {
            connect(d, t, line)?
        }
        [
            "theme",
            preset @ ("default" | "corporate" | "handdrawn" | "colorblind-safe" | "dark"),
        ] if outer && d.theme.is_empty() => d.theme = preset.to_string(),
        ["dimension", view @ ("2d" | "2.5d")] if outer && !timed(d.kind) => {
            d.isometric = *view == "2.5d";
        }
        ["icon", name, text] if outer && !timed(d.kind) => {
            let icon = label(text, line)?;
            if crate::icons::find(&icon).is_none() {
                return Err(err(
                    line,
                    format!(
                        "아이콘 이름을 확인하세요. 사용 가능 · {}",
                        crate::icons::names()
                    ),
                ));
            }
            let kind = d.kind;
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "아이콘을 지정할 노드를 먼저 선언하세요."))?;
            if crate::render::symbol(kind, n) {
                return Err(err(
                    line,
                    "조건과 이벤트는 모양에 뜻이 있어 아이콘을 지정할 수 없습니다.",
                ));
            }
            if n.properties.insert("flow.icon".into(), icon).is_some() {
                return Err(err(line, "한 노드의 아이콘은 한 번만 지정할 수 있습니다."));
            }
        }
        [kind @ ("group" | "lane"), name, text]
            if outer
                && !matches!(
                    d.kind,
                    Kind::Mindmap | Kind::Tree | Kind::Timeline | Kind::Waterfall
                ) =>
        {
            let id = id(name, line)?;
            if d.groups.len() >= 64
                || d.groups.iter().any(|g| g.id == id)
                || d.nodes.iter().any(|n| n.id == id)
            {
                return Err(err(
                    line,
                    "그룹은 최대 64개이며 노드와 그룹 식별자는 고유해야 합니다.",
                ));
            }
            d.groups.push(Group {
                id,
                kind: kind.to_string(),
                label: label(text, line)?,
            });
        }
        ["style", name, bg, border, fg] if outer => {
            let colors = [label(bg, line)?, label(border, line)?, label(fg, line)?];
            if !colors.iter().all(|s| crate::is_color(s)) {
                return Err(err(line, "배경·테두리·글자색은 각각 #RRGGBB로 지정하세요."));
            }
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "색상을 지정할 노드를 먼저 선언하세요."))?;
            if n.properties
                .insert("flow.style".into(), colors.join(" "))
                .is_some()
            {
                return Err(err(line, "한 노드의 색상은 한 번만 지정할 수 있습니다."));
            }
        }
        ["require", name, "after", prior]
            if outer && matches!(d.kind, Kind::Flow | Kind::Swimlane | Kind::Bpmn) =>
        {
            if name == prior || !d.nodes.iter().any(|n| n.id == *prior) {
                return Err(err(
                    line,
                    "서로 다른 선행 단계와 대상 단계를 먼저 선언하세요.",
                ));
            }
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "필수 절차를 검사할 단계를 먼저 선언하세요."))?;
            if n.properties
                .insert(format!("flow.after.{prior}"), prior.to_string())
                .is_some()
            {
                return Err(err(line, "동일한 필수 선행 단계가 중복되었습니다."));
            }
        }
        ["property", name, key, text] if outer => {
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "속성을 지정할 노드를 먼저 선언하세요."))?;
            let key = id(key, line)?;
            if n.properties
                .keys()
                .filter(|key| !key.starts_with("flow."))
                .count()
                >= 24
                || n.properties.contains_key(&key)
                || matches!(
                    key.as_str(),
                    "__proto__" | "constructor" | "prototype" | "owner" | "fields" | "source_line"
                )
            {
                return Err(err(
                    line,
                    "property는 노드마다 고유한 키 24개까지 허용합니다. 예약어는 사용할 수 없습니다.",
                ));
            }
            n.properties.insert(key, label(text, line)?);
        }
        [attr @ ("field" | "shape" | "owner"), name, text] if outer => {
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "속성을 지정할 노드를 먼저 선언하세요."))?;
            let value = label(text, line)?;
            match *attr {
                "field" if n.details.len() < 24 => n.details.push(value),
                "shape" if !shape_name(&value) => {
                    return Err(err(
                        line,
                        "도형은 mxgraph.으로 시작하는 128자 이내 영문·숫자·점·밑줄·하이픈 식별자만 허용합니다.",
                    ));
                }
                "shape" if n.shape.is_none() => n.shape = Some(value),
                "owner" if n.owner.is_none() => n.owner = Some(value),
                _ => {
                    return Err(err(
                        line,
                        "노드마다 field는 24개, shape와 owner는 각각 한 개만 허용합니다.",
                    ));
                }
            }
        }
        ["position", name, x, y] if outer => {
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "위치를 지정할 노드가 먼저 선언되어야 합니다."))?;
            if n.pos.is_some() {
                return Err(err(line, "위치가 중복되었습니다."));
            }
            n.pos = Some((coord(x, line)?, coord(y, line)?));
        }
        ["source", name, num] if outer => {
            let n = d
                .nodes
                .iter_mut()
                .find(|n| n.id == *name)
                .ok_or_else(|| err(line, "근거를 지정할 노드가 먼저 선언되어야 합니다."))?;
            if n.source.is_some() {
                return Err(err(line, "근거가 중복되었습니다."));
            }
            n.source = Some(
                num.parse::<usize>()
                    .ok()
                    .filter(|v| (1..=1_000_000).contains(v))
                    .ok_or_else(|| err(line, "근거 행 번호는 1~1000000 사이의 정수입니다."))?,
            );
        }
        ["direction", dir @ ("down" | "right" | "left" | "up")]
            if !matches!(d.kind, Kind::Sequence | Kind::Mindmap) && d.direction.is_empty() =>
        {
            d.direction = dir.to_string();
        }
        [text] | [text, "{"] if matches!(d.kind, Kind::Mindmap | Kind::Tree) => {
            let child = format!("n{}", d.nodes.len());
            d.nodes
                .push(node("branch", child.clone(), label(text, line)?, line));
            d.edges.push(Edge {
                kind: "normal".into(),
                from: parents.last().unwrap().clone(),
                to: child.clone(),
                label: String::new(),
                line,
            });
            if t.len() == 2 {
                if parents.len() >= 32 {
                    return Err(err(line, "마인드맵은 최대 32단계까지 허용합니다."));
                }
                parents.push(child);
            }
        }
        [ty, name, text, rest @ ..]
            if vocabulary(d.kind).0.split_whitespace().any(|k| k == *ty) =>
        {
            let id = id(name, line)?;
            if d.nodes.iter().any(|n| n.id == id) || d.groups.iter().any(|g| g.id == id) {
                return Err(err(line, format!("식별자 ‘{name}’가 중복되었습니다.")));
            }
            let mut n = node(ty, id, checked_label(text, line, true)?, line);
            match rest {
                [] => (),
                ["in", group] if d.groups.iter().any(|g| g.id == *group) => {
                    n.group = Some(group.to_string())
                }
                _ => {
                    return Err(err(
                        line,
                        "소속은 먼저 선언한 그룹의 ID를 사용해 in 그룹ID 형식으로 지정하세요.",
                    ));
                }
            }
            d.nodes.push(n);
        }
        _ => {
            return Err(err(
                line,
                match d.kind {
                    Kind::Mindmap => {
                        "항목을 큰따옴표로 묶고 한 줄에 하나씩 작성해 주세요.".to_string()
                    }
                    _ => format!(
                        "지시문 또는 노드 종류를 확인하세요. 허용 노드 · {}",
                        vocabulary(d.kind).0
                    ),
                },
            ));
        }
    }
    if d.nodes.len() > 256 || d.edges.len() > 512 {
        return Err(err(line, "노드 256개, 연결 512개를 초과했습니다."));
    }
    Ok(())
}

fn new_diagram(ty: &str, title: String, line: usize) -> Result<Diagram, Error> {
    let kind = match ty {
        "flow" | "workflow" => Kind::Flow,
        "tree" => Kind::Tree,
        "dataflow" => Kind::Dataflow,
        "lifecycle" => Kind::Lifecycle,
        "timeline" => Kind::Timeline,
        "waterfall" => Kind::Waterfall,
        "mindmap" => Kind::Mindmap,
        "sequence" => Kind::Sequence,
        "erd" => Kind::Erd,
        "class" => Kind::Class,
        "c4" => Kind::C4,
        "architecture" => Kind::Architecture,
        "ml" => Kind::Ml,
        "sysml" => Kind::Sysml,
        "bpmn" => Kind::Bpmn,
        "network" => Kind::Network,
        "swimlane" => Kind::Swimlane,
        _ => {
            return Err(err(
                line,
                "지원 유형은 flow, mindmap, sequence, erd, class, c4, architecture, ml, sysml, bpmn, network, swimlane, tree, dataflow, lifecycle, timeline, waterfall입니다.",
            ));
        }
    };

    let mut nodes = Vec::new();
    if matches!(kind, Kind::Mindmap | Kind::Tree) {
        nodes.push(node("root", "n0".into(), title.clone(), line));
    }
    Ok(Diagram {
        kind,
        title,
        direction: String::new(),
        theme: String::new(),
        isometric: false,
        view: None,
        groups: vec![],
        nodes,
        edges: Vec::new(),
    })
}

pub fn parse(input: &str) -> Result<Diagram, Error> {
    with_bindings(input).map(|v| v.0)
}
pub(crate) fn with_bindings(input: &str) -> Result<(Diagram, Option<Vec<Binding>>), Error> {
    if input.len() > MAX_BYTES {
        return Err(err(1, ".flow 입력은 256 KiB 이하여야 합니다."));
    }
    if input
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with("view ")
    {
        return crate::foreign::view::parse(input).map(|d| (d, None));
    }
    let (mut d, bindings) = if easy::detect(input) {
        let (d, b) = easy::parse(input)?;
        (d, Some(b))
    } else {
        (braces(input)?, None)
    };
    finish(&mut d, input.lines().count().max(1))?;
    Ok((d, bindings))
}
fn braces(input: &str) -> Result<Diagram, Error> {
    let mut lines = input.trim_start_matches('\u{feff}').lines().enumerate();
    let mut d = loop {
        let Some((i, raw)) = lines.next() else {
            return Err(err(1, "다이어그램을 입력해 주세요."));
        };
        let t = tokens(raw, i + 1)?;
        if t.is_empty() {
            continue;
        }
        let [ty, title, "{"] = t.as_slice() else {
            return Err(err(
                i + 1,
                "첫 줄은 유형과 \"제목\" { 형식으로 작성해 주세요.",
            ));
        };
        if matches!(*ty, "timeline" | "waterfall") {
            return Err(err(
                i + 1,
                "시간 도표는 유형 제목: 다음에 들여쓰기로 작성하세요.",
            ));
        }
        break new_diagram(ty, label(title, i + 1)?, i + 1)?;
    };
    let mut parents = vec!["n0".to_owned()];
    for (i, raw) in lines {
        let line = i + 1;
        let t = tokens(raw, line)?;
        if t.is_empty() {
            continue;
        }
        if parents.is_empty() {
            return Err(err(line, "최상위 닫는 괄호 뒤에 내용이 있습니다."));
        }
        if t == ["}"] {
            parents.pop();
            continue;
        }
        body(&mut d, &mut parents, &t, line)?;
    }
    let last = input.lines().count().max(1);
    if !parents.is_empty() {
        return Err(err(last, "닫는 중괄호 }가 필요합니다."));
    }
    Ok(d)
}
fn finish(d: &mut Diagram, last: usize) -> Result<(), Error> {
    if d.nodes.is_empty() {
        return Err(err(last, "노드를 하나 이상 선언해 주세요."));
    }
    let ids: HashSet<_> = d.nodes.iter().map(|n| n.id.as_str()).collect();
    for e in &d.edges {
        for name in [&e.from, &e.to] {
            if !ids.contains(name.as_str()) {
                return Err(err(e.line, format!("‘{name}’ 노드가 선언되지 않았습니다.")));
            }
        }
    }
    if d.theme.is_empty() {
        d.theme = "default".into();
    }
    if d.direction.is_empty() {
        d.direction = if matches!(
            d.kind,
            Kind::Mindmap
                | Kind::Bpmn
                | Kind::Swimlane
                | Kind::Dataflow
                | Kind::Timeline
                | Kind::Waterfall
        ) {
            "right"
        } else {
            "down"
        }
        .into();
    }
    Ok(())
}

// Proleptic Gregorian calendar, 0001-01-01 is day zero.
pub(crate) fn day_index(s: &str) -> Option<i32> {
    let mut parts = s.trim().split(['-', '/', '.']);
    let mut year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<usize>().ok()?;
    let day = parts.next()?.parse::<i32>().ok()?;
    if parts.next().is_some() || !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if day < 1 || day > days[month - 1] {
        return None;
    }
    year -= 1;
    Some(
        365 * year + year / 4 - year / 100
            + year / 400
            + days[..month - 1].iter().sum::<i32>()
            + day
            - 1,
    )
}
