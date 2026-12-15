use super::*;

// Match a delimiter outside quoted labels. Bracket strings and separators inside
// a quoted node must not accidentally become new edges or editable spans.
pub(super) fn outside<'a>(s: &'a str, sep: &str) -> Option<(&'a str, &'a str)> {
    let mut quote = false;
    let mut escape = false;
    for (n, c) in s.char_indices() {
        if escape {
            escape = false;
            continue;
        }
        if c == '\\' && quote {
            escape = true;
            continue;
        }
        if c == '"' {
            quote = !quote;
            continue;
        }
        if !quote && s[n..].starts_with(sep) {
            return Some((&s[..n], &s[n + sep.len()..]));
        }
    }
    None
}

// Ordered longest first. The closing slash of a Mermaid slanted node
// belongs to the shape; it is not an escape for the closing bracket.
const SHAPES: &[(&str, &str, &str)] = &[
    ("[[", "]]", "fr-rect"),
    ("[(", ")]", "cyl"),
    ("([", "])", "stadium"),
    ("(((", ")))", "dbl-circ"),
    ("((", "))", "circle"),
    ("{{", "}}", "hex"),
    ("[", "]", "rect"),
    ("(", ")", "rounded"),
    ("{", "}", "diam"),
    (">", "]", "odd"),
];

pub(super) fn shaped(s: &str) -> Option<(&str, &str, &str)> {
    if let Some(t) = s.strip_prefix("[/").or_else(|| s.strip_prefix("[\\")) {
        let (body, tail) = outside(t, "]")?;
        let shape = match (s.starts_with("[/"), body.chars().last()?) {
            (true, '/') => "lean-r",
            (false, '\\') => "lean-l",
            (true, '\\') => "trap-b",
            (false, '/') => "trap-t",
            _ => return None,
        };
        return Some((shape, &body[..body.len() - 1], tail));
    }
    for &(open, close, shape) in SHAPES {
        if let Some(t) = s.strip_prefix(open)
            && let Some((label, rest)) = outside(t, close)
        {
            return Some((shape, label, rest));
        }
    }
    None
}

fn semantic(shape: &str) -> &'static str {
    match shape {
        "diam" => "decision",
        "cyl" | "lin-cyl" | "h-cyl" => "database",
        "doc" | "lin-doc" | "docs" | "tag-doc" => "document",
        "fr-rect" => "subprocess",
        "lean-r" | "lean-l" | "trap-b" | "trap-t" => "io",
        "sm-circ" => "start",
        "fr-circ" => "end",
        _ => "task",
    }
}

pub(super) fn node<'a>(a: &mut Analysis<'a>, s: &'a str) -> Option<(&'a str, &'a str)> {
    let s = s.trim_start();
    let end = s
        .char_indices()
        .find(|&(n, c)| {
            !c.is_alphanumeric() && !"_.$-".contains(c)
                || s[n..].starts_with("--")
                || s[n..].starts_with("-.")
        })
        .map_or(s.len(), |(n, _)| n);
    let (id, tail) = s.split_at(end);
    if !valid_id(id) {
        return None;
    }
    let mut rest = tail.trim_start();
    let agent = matches!(a.family, "agentflow" | "agentflow-beta");
    let flowchart = agent || matches!(a.family, "flowchart" | "graph" | "swimlane-beta");
    if let Some((shape, label, after)) = shaped(rest) {
        let reserved = if label.trim().starts_with('"') {
            "\""
        } else {
            "[]{}()\""
        };
        a.slot("node", id, label, reserved);
        a.node(id, semantic(shape), Some(label));
        if flowchart {
            a.d.nodes[a.indices[id]].shape = Some(shape.into())
        }
        rest = after;
    } else {
        a.node(id, "task", None);
        if let Some(group) = a.groups.last() {
            let n = &mut a.d.nodes[a.indices[id]];
            if n.group.is_none() {
                n.group = Some(group.clone())
            }
        }
        if flowchart && a.d.nodes[a.indices[id]].shape.is_none() {
            a.d.nodes[a.indices[id]].shape = Some("rect".into())
        }
    }
    if let Some(attrs) = rest.trim_start().strip_prefix("@{") {
        let (props, after) = outside(attrs, "}")?;
        let mut fields = props;
        while !fields.trim().is_empty() {
            let (attr, tail) = outside(fields, ",").unwrap_or((fields, ""));
            fields = tail;
            let Some((key, value)) = attr.split_once(':') else {
                a.partial = true;
                continue;
            };
            let value = value.trim();
            let idx = a.indices[id];
            match key.trim() {
                "row" | "column" | "horizontalAlign" | "verticalAlign" => {
                    a.d.nodes[idx]
                        .properties
                        .insert(format!("grid.{}", key.trim()), unquote(value).into());
                }
                "label" => {
                    a.slot("node", id, value, "\"{};");
                    a.d.nodes[idx].label = unquote(value).into();
                }
                "protocol" | "endpoint" | "connectorRef" | "params" | "returns" | "value"
                    if agent =>
                {
                    let n = &mut a.d.nodes[idx];
                    let value = unquote(value);
                    n.properties
                        .insert(format!("agent.{}", key.trim()), value.into());
                    n.details.push(format!("{} · {}", key.trim(), value));
                }
                "shape" if agent => {
                    let kind = unquote(value);
                    let shape = match kind {
                        "input" => "lean-r",
                        "task" => "rect",
                        "tool" => "fr-rect",
                        "decision" => "diam",
                        "action" => "rounded",
                        "refdoc" => "doc",
                        "output" => "lean-l",
                        _ => {
                            a.partial = true;
                            "rect"
                        }
                    };
                    let n = &mut a.d.nodes[idx];
                    n.properties.insert("agent.role".into(), kind.into());
                    n.kind = kind.into();
                    n.shape = Some(shape.into());
                }
                "shape" => {
                    let shape = unquote(value);
                    let ty = if let Some(kind) = crate::render::mermaid::canonical(shape) {
                        semantic(kind)
                    } else {
                        a.partial = true;
                        "task"
                    };
                    a.d.nodes[idx].kind = ty.into();
                    if valid_id(shape) {
                        a.d.nodes[idx].shape = Some(shape.into());
                    }
                }
                _ => a.partial = true,
            }
        }
        rest = after;
    }
    if let Some(class) = rest.strip_prefix(":::") {
        let end = class
            .char_indices()
            .find(|&(i, c)| {
                !c.is_alphanumeric() && !"_-".contains(c)
                    || class[i..].starts_with("--")
                    || class[i..].starts_with("-.")
            })
            .map_or(class.len(), |(i, _)| i);
        if valid_id(&class[..end]) {
            a.d.nodes[a.indices[id]]
                .properties
                .insert("flow.class".into(), class[..end].into());
        } else {
            a.partial = true;
        }
        rest = &class[end..];
    }
    Some((id, rest.trim_start()))
}

fn arrow(s: &str) -> Option<(&str, &str, &str)> {
    let s = s.trim_start();
    let start = usize::from(s.starts_with(['x', 'o']));
    let mut n = s[start..]
        .find(|c| !"-<.=>~".contains(c))
        .map_or(s.len(), |i| i + start);
    if n > 0 && s[..n].ends_with('-') && s[n..].starts_with(['o', 'x']) {
        n += 1
    }
    let (mut arrow, rest) = s.split_at(n);
    if !arrow.contains("--")
        && !arrow.contains("==")
        && !arrow.contains("-.")
        && !arrow.contains("~~")
    {
        return None;
    }
    let rest = rest.trim_start();
    if let Some(piped) = rest.strip_prefix('|') {
        let (label, next) = outside(piped, "|")?;
        return Some((arrow, label, next));
    }
    if matches!(arrow, "--" | "==" | "-.") {
        for suffix in ["-->", "==>", ".->", "---", "==="] {
            if let Some((label, next)) = outside(rest, suffix) {
                arrow = if suffix == ".->" { "-.->" } else { suffix };
                return Some((arrow, label, next));
            }
        }
    }
    Some((arrow, "", rest))
}

pub(super) fn mermaid<'a>(a: &mut Analysis<'a>, s: &'a str) {
    let mut text = s;
    loop {
        let (stmt, rest) = outside(text, ";").unwrap_or((text, ""));
        statement(a, stmt.trim());
        if rest.is_empty() {
            break;
        }
        text = rest;
    }
}

fn edge_options(a: &mut Analysis<'_>, s: &str) -> bool {
    if let Some((indexes, props)) = s.strip_prefix("linkStyle ").and_then(|s| s.split_once(' ')) {
        let mut styles = vec![];
        for field in props.split(',') {
            let Some((key, v)) = field.trim().split_once(':') else {
                a.partial = true;
                continue;
            };
            match key.trim() {
                "stroke" => {
                    if let Some(rgb) = structure::color(v) {
                        styles.push(("stroke", rgb))
                    } else {
                        a.partial = true
                    }
                }
                "stroke-width" => {
                    if let Ok(w @ 1..=32) = v.trim().trim_end_matches("px").parse::<u8>() {
                        styles.push(("width", w.to_string()))
                    } else {
                        a.partial = true
                    }
                }
                "fill" if v.trim() == "none" => {}
                _ => a.partial = true,
            }
        }
        let len = a.d.edges.len();
        let mut apply = |i| {
            if i < a.d.edges.len() {
                for (key, v) in &styles {
                    structure::decorate(a, i, &[(key, v)])
                }
            } else {
                a.partial = true
            }
        };
        if indexes == "default" {
            for i in 0..len {
                apply(i)
            }
        } else {
            for n in indexes.split(',') {
                apply(n.parse().unwrap_or(usize::MAX))
            }
        }
        return true;
    }
    let Some((id, attrs)) = s.strip_suffix('}').and_then(|s| s.split_once("@{")) else {
        return false;
    };
    let Some(&i) = a.edge_ids.get(id.trim()) else {
        return false;
    };
    for prop in attrs.split(',') {
        let Some((k, v)) = prop.trim().split_once(':') else {
            a.partial = true;
            continue;
        };
        let k = k.trim();
        let v = unquote(v);
        match (k, v) {
            ("step", v) if v.parse::<u32>().is_ok() => structure::decorate(a, i, &[("step", v)]),
            ("animate", "true") => structure::decorate(a, i, &[("animation", "slow")]),
            ("animate", "false") => structure::decorate(a, i, &[("animation", "none")]),
            ("animation", "fast" | "slow") | ("curve", "linear" | "step" | "basis") => {
                structure::decorate(a, i, &[(k, v)])
            }
            _ => a.partial = true,
        }
    }
    true
}

fn statement<'a>(a: &mut Analysis<'a>, s: &'a str) {
    if s.is_empty() {
        return;
    }
    if matches!(a.family, "agentflow" | "agentflow-beta") && s == "global" {
        a.group("_global", "global", "global");
        return;
    }
    if let Some(name) = s
        .strip_prefix("subgraph ")
        .or_else(|| s.strip_prefix("systemBoundary "))
        .or_else(|| s.strip_prefix("flow "))
    {
        let name = name.trim();
        let (id, label) = name
            .split_once('[')
            .and_then(|(id, rest)| Some((id.trim(), outside(rest, "]")?.0)))
            .unwrap_or(("", name));
        // A boundary without an explicit ID derives its reference key from
        // its label (e.g. "Payment service" -> Payment_service). A rename
        // can silently detach later links or metadata. Preserve that key.
        if valid_id(id) {
            a.slot("group", "그룹", label, "[]\";");
        } else if !id.is_empty() || name.trim().is_empty() {
            a.partial = true;
        }
        if !a.groups.is_empty() {
            a.partial = true
        }
        let generated = format!("subgraph{}", a.line);
        let id = if valid_id(id) {
            id
        } else if valid_id(name) {
            name
        } else {
            &generated
        };
        a.group(
            id,
            label,
            if a.d.kind == Kind::Swimlane {
                "lane"
            } else {
                "group"
            },
        );
        return;
    }
    if s == "end" {
        if a.groups.pop().is_none() {
            a.partial = true
        }
        return;
    }
    if edge_options(a, s) || structure::style(a, s) {
        return;
    }
    if matches!(
        s.split_whitespace().next(),
        Some("style" | "class" | "classDef" | "linkStyle" | "click" | "direction")
    ) {
        a.partial = true;
        return;
    }
    let actor = s.starts_with("actor ");
    let connector =
        s.starts_with("connector ") && matches!(a.family, "agentflow" | "agentflow-beta");
    if a.family == "usecase-beta" {
        let relation = s
            .split_once("--|>")
            .map(|(from, to)| (from, to, "inherits", ""))
            .or_else(|| {
                let (from, tail) = s.split_once("..>")?;
                let (role, to) = tail
                    .trim()
                    .strip_prefix(':')?
                    .trim()
                    .split_once(char::is_whitespace)?;
                let label = match role {
                    "include" => "«include»",
                    "extend" => "«extend»",
                    _ => return None,
                };
                Some((from, to, "dependency", label))
            });
        if let Some((from, to, ty, label)) = relation
            && valid_id(from.trim())
            && valid_id(to.trim())
        {
            for endpoint in [from.trim(), to.trim()] {
                a.node(endpoint, "task", None)
            }
            a.edge(from.trim(), to.trim(), ty, label);
            return;
        }
    }
    let s = s
        .strip_prefix("actor ")
        .or_else(|| s.strip_prefix("connector "))
        .unwrap_or(s);
    let Some((mut prev, mut rest)) = nodes(a, s) else {
        a.partial = true;
        return;
    };
    if actor {
        a.d.nodes[a.indices[prev[0]]].kind = "person".into();
    }
    if connector {
        let n = &mut a.d.nodes[a.indices[prev[0]]];
        n.kind = "connector".into();
        n.shape = Some("hex".into());
    }
    while !rest.is_empty() {
        let mut edge_id = None;
        if rest.starts_with(|c: char| c.is_alphanumeric() || c == '_')
            && let Some((id, after)) = rest.split_once('@')
            && valid_id(id)
            && after.starts_with(['-', '='])
        {
            rest = after;
            edge_id = Some(id);
        }
        let Some((symbol, label, tail)) = arrow(rest) else {
            a.partial = true;
            return;
        };
        let Some((next, after)) = nodes(a, tail) else {
            a.partial = true;
            return;
        };
        let reverse = symbol.starts_with('<') && !symbol.contains('>');
        let both = symbol.starts_with('<') && symbol.contains('>');
        let (from, to) = if reverse {
            (&next, &prev)
        } else {
            (&prev, &next)
        };
        let branch = a.d.nodes[a.indices[from[0]]].kind == "decision";
        a.slot(
            if branch { "condition" } else { "edge" },
            &format!("{} → {}", from[0], to[0]),
            label,
            "|\";",
        );
        let kind = match symbol {
            "-->" | "<--" | "<-->" | "==>" | "<==" | "<==>" => "normal",
            "--" | "o--" | "x--" if a.family == "usecase-beta" => "association",
            "---" | "===" | "~~~" | "--o" | "--x" | "x--x" | "o--o" | "x--o" | "o--x" => {
                "association"
            }
            "-.->" => "dependency",
            "-.-" => "logical",
            _ => {
                a.partial = true;
                "normal"
            }
        };
        // A short fan-out declaration can encode a quadratic number of edges.
        let count = from
            .len()
            .saturating_mul(to.len())
            .saturating_mul(if both { 2 } else { 1 });
        if count > 4096usize.saturating_sub(a.d.edges.len())
            || count.saturating_mul(label.len()) > 1024 * 1024
        {
            a.partial = true;
            return;
        }
        for x in from {
            for y in to {
                let index = a.d.edges.len();
                a.edge(x, y, kind, label);
                if let Some(id) = edge_id {
                    a.partial |= a.edge_ids.insert(id.to_owned(), index).is_some();
                    structure::decorate(a, index, &[("id", id)]);
                }
                let start = match symbol.chars().next() {
                    Some('o') => "circle",
                    Some('x') => "cross",
                    _ if both => "tip",
                    _ => "",
                };
                let end = match symbol.chars().last() {
                    Some('o') => "circle",
                    Some('x') => "cross",
                    Some('>') => "tip",
                    _ if reverse => "tip",
                    _ => "",
                };
                if symbol.contains(['=', '~', 'x', 'o']) || both {
                    let line = if symbol.contains('=') {
                        "thick"
                    } else if symbol.contains('~') {
                        "hidden"
                    } else {
                        "solid"
                    };
                    structure::decorate(
                        a,
                        index,
                        &[("line", line), ("start", start), ("end", end)],
                    );
                }
                if both {
                    a.edge(y, x, kind, label);
                    structure::decorate(a, index + 1, &[("line", "hidden")]);
                }
            }
        }
        prev = next;
        rest = after;
    }
}
fn nodes<'a>(a: &mut Analysis<'a>, s: &'a str) -> Option<(Vec<&'a str>, &'a str)> {
    let (first, mut rest) = node(a, s)?;
    let mut result = vec![first];
    while let Some(tail) = rest.strip_prefix('&') {
        let (id, after) = node(a, tail)?;
        result.push(id);
        rest = after;
    }
    Some((result, rest))
}

pub(super) fn block<'a>(a: &mut Analysis<'a>, s: &'a str) {
    a.partial = true; // Column widths and manual spaces are not graph properties.
    if s.starts_with("columns ") || s.starts_with("space") {
        return;
    }
    if let Some(name) = s.strip_prefix("block:") {
        let id = name.split([':', '[']).next().unwrap_or("");
        let label = name
            .split_once('[')
            .and_then(|(_, v)| v.split_once(']'))
            .map(|(v, _)| v);
        if let Some(label) = label {
            a.slot("group", id, label, "[];\"");
        }
        a.group(&format!("block{}", a.line), label.unwrap_or(id), "group");
        return;
    }
    if s == "end" || s.contains("--") || s.contains("-.") || s.starts_with("style ") {
        statement(a, s);
        return;
    }
    let mut rest = s;
    while let Some((_, tail)) = node(a, rest) {
        rest = tail.strip_prefix(':').unwrap_or(tail);
        if rest != tail {
            rest = rest
                .trim_start_matches(|c: char| c.is_ascii_digit())
                .trim_start();
        }
        if rest.is_empty() {
            break;
        }
    }
}
#[derive(Default)]
pub(super) struct Activity {
    tails: Vec<(String, String)>,
    branches: Vec<Branch>,
    loops: Vec<(String, bool)>,
    forks: Vec<(String, Vec<(String, String)>)>,
    switches: Vec<Branch>,
    multiline: Option<String>,
    quoted: Option<String>,
    breaks: Vec<Vec<(String, String)>>,
    back: Vec<Option<String>>,
    legacy: HashMap<String, String>,
    splits: Vec<BranchSet>,
    hidden: bool,
}

struct BranchSet {
    inputs: Vec<(String, String)>,
    exits: Vec<(String, String)>,
}
struct Branch {
    decision: String,
    exits: Vec<(String, String)>,
    has_else: bool,
}

impl Activity {
    pub(super) fn closed(&self) -> bool {
        self.branches.is_empty()
            && self.loops.is_empty()
            && self.forks.is_empty()
            && self.switches.is_empty()
            && self.multiline.is_none()
            && self.quoted.is_none()
            && self.splits.is_empty()
            && !self.hidden
    }
    fn step(&mut self, a: &mut Analysis<'_>, ty: &str, label: &str) -> String {
        let id = if a.d.nodes.last().is_some_and(|n| n.line == a.line) {
            format!("n{}_2", a.line)
        } else {
            format!("n{}", a.line)
        };
        a.node(&id, ty, Some(label));
        let symbol = match ty {
            "task" => "action",
            "parallel" => "bar",
            "start" | "end" => ty,
            _ => "",
        };
        if !symbol.is_empty() {
            a.d.nodes[a.indices[&id]]
                .properties
                .insert("uml.symbol".into(), symbol.into());
        }
        self.connect(a, &id);
        if ty != "end" {
            self.tails.push((id.clone(), String::new()))
        }
        id
    }
    fn connect(&mut self, a: &mut Analysis<'_>, id: &str) {
        for (prev, edge) in self.tails.drain(..) {
            let index = a.d.edges.len();
            a.edge(&prev, id, "normal", &edge);
            if self.hidden {
                structure::decorate(a, index, &[("line", "hidden")]);
            }
        }
        self.hidden = false;
    }

    // Quoted actions, aliases and synchronization bars in the original
    // activity syntax refer back to a single node, even across partitions.
    fn legacy_step(&mut self, a: &mut Analysis<'_>, text: &str, source: bool) {
        let (name, alias) = text
            .rsplit_once(" as ")
            .filter(|(_, v)| valid_id(v))
            .unwrap_or((text, ""));
        let name = name.trim();
        let bar = name.starts_with("==") && name.ends_with("==");
        let (label, ty, key) = if bar {
            let key = name.trim_matches('=').trim();
            (key, "parallel", format!("bar:{key}"))
        } else {
            let label = unquote(name);
            a.partial |= !valid_id(label) && !(name.starts_with('"') && name.ends_with('"'))
                || label.contains('<');
            let key = if alias.is_empty() { label } else { alias };
            (label, "task", format!("action:{key}"))
        };
        if source {
            self.tails.clear();
        }
        if let Some(id) = self.legacy.get(&key).cloned() {
            self.connect(a, &id);
            self.tails.push((id, String::new()));
        } else {
            let id = self.step(a, ty, label);
            self.legacy.insert(key, id);
        }
    }

    fn legacy_arrow<'a>(&mut self, a: &mut Analysis<'a>, lhs: &'a str, mut dest: &'a str) {
        let lhs = lhs.trim_end();
        let left = lhs.trim_end_matches('-').trim_end();
        let left = if let Some((name, dir)) = left.rsplit_once('-')
            && matches!(dir, "up" | "left" | "right" | "down")
        {
            a.partial = true; // directional constraints still require the layout solver
            name.trim()
        } else {
            left
        };
        if left == "(*)" {
            self.step(a, "start", "시작");
        } else if !left.is_empty() {
            self.legacy_step(a, left, true);
        }
        if let Some((cond, target)) = dest.strip_prefix('[').and_then(|v| v.split_once(']')) {
            a.slot("condition", "분기", cond, "[];");
            for (_, edge) in &mut self.tails {
                *edge = cond.to_owned();
            }
            dest = target.trim();
        }
        if dest == "(*)" {
            self.step(a, "end", "종료");
        } else if dest.starts_with("if ") || dest.starts_with("If ") {
            self.line(a, dest)
        } else if dest.starts_with('"') && !dest[1..].contains('"') {
            self.quoted = Some(dest.to_owned());
        } else if dest.is_empty() {
            a.partial = true
        } else {
            self.legacy_step(a, dest, false);
        }
    }

    fn action(&mut self, a: &mut Analysis<'_>, body: &str, style: &str) {
        a.partial |=
            body.contains("**") || body.contains("__") || body.contains('<') || body.contains("//");
        let id = self.step(a, "task", body);
        if style.is_empty() {
            return;
        }
        let node = &mut a.d.nodes[a.indices[&id]];
        match style.strip_prefix("<<").and_then(|s| s.strip_suffix(">>")) {
            Some(name) if name.starts_with('#') => {
                if let Some(color) = structure::color(name) {
                    node.properties
                        .insert("flow.style".into(), format!("{color} #4774b2 #263e59"));
                } else {
                    a.partial = true;
                }
            }
            Some("task") => {}
            Some(
                sym @ ("input" | "output" | "object" | "procedure" | "acceptEvent" | "sendSignal"
                | "load" | "save" | "continuous"),
            ) => {
                node.properties.insert("uml.symbol".into(), sym.into());
            }
            _ => a.partial = true,
        }
    }

    pub(super) fn line<'a>(&mut self, a: &mut Analysis<'a>, s: &'a str) {
        if let Some(mut body) = self.quoted.take() {
            body.push('\n');
            body.push_str(s);
            if s.contains('"') {
                self.legacy_step(a, &body, false)
            } else {
                self.quoted = Some(body)
            }
            return;
        }
        if self.multiline.is_some() || s.starts_with(':') {
            let text = if self.multiline.is_some() { s } else { &s[1..] };
            let (fragment, style) = text
                .split_once(';')
                .map_or((text, None), |(label, tail)| (label, Some(tail.trim())));
            if let Some(mut body) = self.multiline.take() {
                if let Some(value) = fragment.trim_start_matches(['*', '-']).strip_prefix(' ')
                    && fragment.starts_with(['*', '-'])
                {
                    a.slot("node", "활동", value, ";");
                }
                body.push('\n');
                body.push_str(fragment);
                if let Some(style) = style {
                    self.action(a, &body, style)
                } else {
                    self.multiline = Some(body)
                }
            } else if let Some(style) = style {
                if style.is_empty() {
                    a.slot("node", "활동", fragment, ";");
                }
                self.action(a, fragment, style);
            } else {
                self.multiline = Some(fragment.to_owned());
            }
            return;
        }
        if s == "-[hidden]->" {
            self.hidden = true;
            return;
        }
        if !s.starts_with("if ")
            && !s.starts_with("If ")
            && let Some((left, dest)) = outside(s, "->")
            && (!s.starts_with("->") || !s.ends_with(';'))
        {
            self.legacy_arrow(a, left, dest.trim());
            return;
        }
        let (connector, fill) = s
            .split_once(":(")
            .filter(|(color, _)| color.starts_with('#'))
            .map_or((s, None), |(color, _)| (&s[color.len() + 1..], Some(color)));
        if let Some(name) = connector
            .strip_prefix('(')
            .and_then(|t| t.strip_suffix(')'))
            && valid_id(name)
        {
            let id = self.step(a, "task", name);
            let n = &mut a.d.nodes[a.indices[&id]];
            n.properties.insert("uml.symbol".into(), "connector".into());
            if let Some(color) = fill {
                if let Some(color) = structure::color(color) {
                    n.properties
                        .insert("flow.style".into(), format!("{color} #4774b2 #263e59"));
                } else {
                    a.partial = true;
                }
            }
            return;
        }
        if let Some(input) = s.strip_prefix("switch ") {
            let id = self.step(a, "decision", parens(input));
            self.tails.clear();
            self.switches.push(Branch {
                decision: id,
                exits: vec![],
                has_else: false,
            });
            return;
        }
        if let Some(choice) = s.strip_prefix("case ") {
            if let Some(frame) = self.switches.last_mut() {
                frame.exits.append(&mut self.tails);
                self.tails
                    .push((frame.decision.clone(), parens(choice).into()));
                frame.has_else = true;
            } else {
                a.partial = true
            }
            return;
        }
        if s == "endswitch" {
            if let Some(mut frame) = self.switches.pop() {
                self.tails.append(&mut frame.exits);
                a.partial |= !frame.has_else;
            } else {
                a.partial = true
            }
            return;
        }
        if let Some(label) = s.strip_prefix("->").and_then(|s| s.strip_suffix(';')) {
            a.partial |= self.tails.is_empty();
            for (_, text) in &mut self.tails {
                *text = label.trim().into()
            }
            return;
        }
        if sequence::note(a, s) {
            return;
        }
        if let Some(text) = s
            .trim_start_matches(['*', '-'])
            .strip_prefix(' ')
            .filter(|_| s.starts_with(['*', '-']))
        {
            self.step(a, "task", text);
            a.slot("node", "활동", text, ";");
            a.partial |= s.starts_with("**") || s.starts_with("--");
        } else if s == "split" {
            // Empty alternatives must never multiply an existing frontier.
            // Keep expansion inside the same budget as the graph projection.
            if self.splits.len() >= 64
                || self.tails.len() > 4096
                || self
                    .tails
                    .iter()
                    .map(|(_, label)| label.len())
                    .sum::<usize>()
                    > 65536
            {
                a.partial = true;
                self.tails.clear();
                return;
            }
            self.splits.push(BranchSet {
                inputs: self.tails.clone(),
                exits: vec![],
            });
        } else if s == "split again" {
            if let Some(frame) = self.splits.last_mut() {
                if self
                    .tails
                    .iter()
                    .map(|(id, _)| id)
                    .eq(frame.inputs.iter().map(|(id, _)| id))
                    && !self.tails.is_empty()
                {
                    a.partial = true;
                } else {
                    frame.exits.append(&mut self.tails);
                }
                self.tails.clone_from(&frame.inputs);
            } else {
                a.partial = true;
            }
        } else if s == "end split" {
            if let Some(mut frame) = self.splits.pop() {
                self.tails.append(&mut frame.exits);
            } else {
                a.partial = true;
            }
        } else if s == "fork" {
            let id = self.step(a, "parallel", "분기");
            self.forks.push((id, Vec::new()));
        } else if s == "fork again" {
            if let Some((id, tails)) = self.forks.last_mut() {
                tails.append(&mut self.tails);
                self.tails.push((id.clone(), String::new()));
            } else {
                a.partial = true;
            }
        } else if matches!(s, "end fork" | "endfork" | "end merge") {
            if let Some((_, mut tails)) = self.forks.pop() {
                self.tails.append(&mut tails);
                if s == "end merge" {
                    let id = self.step(a, "decision", "합류");
                    a.d.nodes[a.indices[&id]]
                        .properties
                        .insert("uml.symbol".into(), "choice".into());
                } else {
                    self.step(a, "parallel", "합류");
                }
            } else {
                a.partial = true;
            }
        } else if s == "repeat" || s.starts_with("repeat :") {
            let action = s.strip_prefix("repeat :").and_then(|v| v.strip_suffix(';'));
            let id = self.step(a, "task", action.unwrap_or("반복"));
            if let Some(label) = action {
                a.slot("node", "반복 시작", label, ";");
            }
            self.loops.push((id, true));
            self.back.push(None);
            self.breaks.push(vec![]);
        } else if s == "break" {
            if let Some(exits) = self.breaks.last_mut() {
                exits.append(&mut self.tails);
            } else {
                a.partial = true;
            }
        } else if let Some(label) = s
            .strip_prefix("backward")
            .and_then(|s| s.trim().strip_prefix(':'))
            .and_then(|s| s.strip_suffix(';'))
        {
            if let Some(slot) = self.back.last_mut() {
                a.partial |= slot.replace(label.to_owned()).is_some();
            } else {
                a.partial = true;
            }
        } else if let Some(rest) = s.strip_prefix("while ") {
            let (test, yes) = rest.split_once(" is ").unwrap_or((rest, ""));
            let test = parens(test);
            let yes = parens(yes);
            let id = self.step(a, "decision", test);
            a.slot("node", "반복 조건", test, "()");
            a.slot("condition", "반복", yes, "()");
            self.tails = vec![(id.clone(), yes.into())];
            self.loops.push((id, false));
            self.back.push(None);
            self.breaks.push(vec![]);
        } else if let Some(rest) = s.strip_prefix("endwhile") {
            if let Some((id, false)) = self.loops.pop() {
                if let Some(Some(body)) = self.back.pop() {
                    self.step(a, "task", &body);
                }
                self.connect(a, &id);
                self.tails = self.breaks.pop().unwrap_or_default();
                let no = parens(rest);
                a.slot("condition", "반복 종료", no, "()");
                self.tails.push((id, no.into()));
            } else {
                a.partial = true;
            }
        } else if let Some(rest) = s
            .strip_prefix("repeat while ")
            .or_else(|| s.strip_prefix("repeatwhile "))
        {
            if let Some((entry, true)) = self.loops.pop() {
                let (parts, no) = rest.split_once(" not ").unwrap_or((rest, ""));
                let (cond, yes) = parts.split_once(" is ").unwrap_or((parts, ""));
                let (cond, yes, no) = (parens(cond), parens(yes), parens(no));
                let id = self.step(a, "decision", cond);
                a.slot("node", "반복 조건", cond, "()");
                a.slot("condition", "반복", yes, "()");
                a.slot("condition", "반복 종료", no, "()");
                self.tails = vec![(id.clone(), yes.into())];
                if let Some(Some(body)) = self.back.pop() {
                    self.step(a, "task", &body);
                }
                self.connect(a, &entry);
                self.tails = self.breaks.pop().unwrap_or_default();
                self.tails.push((id, no.into()));
            } else {
                a.partial = true;
            }
        } else if let Some(rest) = s.strip_prefix("elseif ") {
            let Some(mut frame) = self.branches.pop() else {
                a.partial = true;
                return;
            };
            frame.exits.append(&mut self.tails);
            self.tails.push((frame.decision, String::new()));
            let (test, label) = rest.rsplit_once(" then").unwrap_or((rest, ""));
            let (test, label) = (parens(test), parens(label));
            a.slot("node", "추가 판단", test, "()");
            a.slot("condition", "추가 분기", label, "()");
            frame.decision = self.step(a, "decision", test);
            self.tails = vec![(frame.decision.clone(), label.into())];
            self.branches.push(frame);
        } else if let Some(group) = s.strip_prefix("group ").and_then(|s| s.strip_suffix('{')) {
            a.group(&format!("group{}", a.line), group.trim(), "group");
        } else if let Some(name) = s
            .strip_prefix("partition ")
            .and_then(|t| t.strip_suffix('{'))
        {
            let name = name.trim();
            let title = name.split_once(" #").map_or(name, |(name, _)| name);
            a.partial |= name != title || name.starts_with('#');
            if let Some(partition) = a.d.groups.iter().find(|g| g.label == unquote(title)) {
                a.groups.push(partition.id.clone());
            } else {
                a.group(&format!("partition{}", a.line), title, "group");
            }
            a.slot("group", "활동 그룹", title, "{}\";");
        } else if s == "}" {
            a.partial |= a.groups.pop().is_none();
        } else if s == "start" {
            self.step(a, "start", "시작");
        } else if s == "detach" {
            self.tails.clear()
        } else if matches!(s, "stop" | "end" | "kill") {
            let id = self.step(a, "end", "종료");
            if s != "stop" {
                a.d.nodes[a.indices[&id]]
                    .properties
                    .insert("uml.symbol".into(), "terminate".into());
            }
        } else if let Some(v) = s
            .strip_prefix("if ")
            .or_else(|| s.strip_prefix("If "))
            .or_else(|| s.strip_prefix("if(").map(|_| &s[2..]))
        {
            let (test, result) = v.rsplit_once(" then").unwrap_or((v, ""));
            a.partial |= test.is_empty() || !v.contains(" then");
            let (test, result) = test
                .split_once(" is ")
                .or_else(|| test.split_once(" equals "))
                .unwrap_or((test, result));
            let test = parens(test);
            let result = parens(result);
            let id = self.step(a, "decision", test);
            a.slot("node", "판단", test, "()");
            a.slot("condition", "분기", result, "()");
            self.tails = vec![(id.clone(), result.into())];
            self.branches.push(Branch {
                decision: id,
                exits: vec![],
                has_else: false,
            });
        } else if let Some(rest) = s.strip_prefix("else").filter(|r| !r.starts_with("if")) {
            let Some(frame) = self.branches.last_mut() else {
                a.partial = true;
                return;
            };
            a.partial |= frame.has_else;
            frame.exits.append(&mut self.tails);
            frame.has_else = true;
            let label = parens(rest);
            a.slot("condition", "대체 분기", label, "()");
            self.tails = vec![(frame.decision.clone(), label.into())];
        } else if s.eq_ignore_ascii_case("endif") {
            let Some(mut frame) = self.branches.pop() else {
                a.partial = true;
                return;
            };
            self.tails.append(&mut frame.exits);
            if !frame.has_else {
                self.tails.push((frame.decision, String::new()));
            }
        } else if let Some(lane) = s.strip_prefix('|').and_then(|t| t.strip_suffix('|')) {
            a.groups.clear();
            let id = format!("lane{}", a.d.groups.len() + 1);
            if let Some(group) = a.d.groups.iter().find(|g| g.label == lane) {
                a.groups.push(group.id.clone())
            } else {
                a.group(&id, lane, "lane")
            }
            if !self.tails.is_empty() || !a.d.nodes.is_empty() {
                a.partial = true;
            }
            a.d.kind = Kind::Swimlane;
            a.block("lane", lane);
        } else {
            a.partial = true;
            self.tails.clear()
        }
    }
}
fn parens(s: &str) -> &str {
    let s = s.trim();
    s.strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(s)
        .trim()
}
