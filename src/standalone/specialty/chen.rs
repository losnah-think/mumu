//! Chen ER and EER: attributes and subtype selectors are first-class vertices.
use super::*;
use std::collections::VecDeque;

const BAD: &str = "Chen 엔터티, 속성 및 카디널리티를 확인하세요.";
const INK: &str = "#253e58";

#[derive(Copy, Clone, PartialEq)]
enum Shape {
    Entity,
    Relationship,
    Attribute,
    Category,
}
#[derive(Default, Clone, Copy)]
struct Style<'a> {
    fill: Option<&'a str>,
    line: Option<&'a str>,
    font: Option<&'a str>,
}
struct Vertex<'a> {
    shape: Shape,
    name: &'a str,
    domain: &'a str,
    tags: Vec<&'a str>,
    partial_key: bool,
    x: i32,
    y: i32,
    rx: i32,
    ry: i32,
}
impl<'a> Vertex<'a> {
    fn new(shape: Shape, name: &'a str, domain: &'a str, tags: Vec<&'a str>) -> Self {
        let half = measure(name).max(measure(domain)) / 2;
        let (rx, ry) = match shape {
            Shape::Entity => ((half + 28).max(68), 30),
            Shape::Relationship => ((half + 48).max(82), 47),
            Shape::Attribute => ((half + 25).max(52), if domain.is_empty() { 24 } else { 34 }),
            Shape::Category => (22, 22),
        };
        Self {
            shape,
            name,
            domain,
            tags,
            partial_key: false,
            x: 0,
            y: 0,
            rx,
            ry,
        }
    }
    fn has(&self, key: &str) -> bool {
        self.tags.iter().any(|t| t.eq_ignore_ascii_case(key))
    }
    fn draw(&self, p: &mut Page, styles: &HashMap<&str, Style>, partial: &mut bool) {
        let (x, y, rx, ry) = (self.x, self.y, self.rx, self.ry);
        let (name, fill, stroke) = match self.shape {
            Shape::Entity => ("entity", "#e7f1ff", "#3b6898"),
            Shape::Relationship => ("relationship", "#daf4ee", "#208274"),
            Shape::Attribute => ("attribute", "#fffaf1", "#b38442"),
            Shape::Category => ("category", "#f2e9fa", "#8354a1"),
        };
        let mut style = Style::default();
        for tag in &self.tags {
            if let Some(s) = styles.get(tag) {
                style.fill = s.fill.or(style.fill);
                style.font = s.font.or(style.font);
                style.line = s.line.or(style.line);
            } else if !matches!(
                (self.shape, tag.to_ascii_lowercase().as_str()),
                (Shape::Attribute, "key" | "derived" | "multi")
                    | (Shape::Entity, "weak")
                    | (Shape::Relationship, "identifying")
            ) {
                *partial = true;
            }
        }
        let fill = style.fill.unwrap_or(fill);
        let stroke = style.line.unwrap_or(stroke);
        let text = style.font.unwrap_or(INK);
        let double = self.has("weak") || self.has("identifying") || self.has("multi");
        let dash = if self.has("derived") { "6 5" } else { "none" };
        write!(p.body,r#"<g data-chen="{name}"><g stroke="{stroke}" fill="{fill}" stroke-width="2" stroke-dasharray="{dash}">"#).unwrap();
        for inset in [0, 5].into_iter().take(if double { 2 } else { 1 }) {
            let (w, h) = (rx - inset, ry - inset);
            match self.shape {
                Shape::Entity => write!(
                    p.body,
                    r#"<rect x="{}" y="{}" width="{}" height="{}"/>"#,
                    x - w,
                    y - h,
                    2 * w,
                    2 * h
                ),
                Shape::Relationship => write!(
                    p.body,
                    r#"<path d="M{} {y}L{x} {}L{} {y}L{x} {}Z"/>"#,
                    x - w,
                    y - h,
                    x + w,
                    y + h
                ),
                Shape::Attribute => {
                    write!(p.body, r#"<ellipse cx="{x}" cy="{y}" rx="{w}" ry="{h}"/>"#)
                }
                Shape::Category => write!(p.body, r#"<circle cx="{x}" cy="{y}" r="{w}"/>"#),
            }
            .unwrap();
        }
        p.body.push_str("</g>");
        let base = if self.domain.is_empty() { y + 5 } else { y - 4 };
        let w = measure(self.name);
        p.plain_label(x - w / 2, base, self.name, text);
        if self.has("key") {
            let pattern = if self.partial_key { "3 3" } else { "none" };
            write!(p.body,r#"<path data-key="true" d="M{} {}h{w}" stroke="{text}" stroke-dasharray="{pattern}" stroke-width="1.6"/>"#,x-w/2,base+3).unwrap();
        }
        if !self.domain.is_empty() {
            p.body.push_str("<g font-size=\"12\">");
            p.plain_label(x - measure(self.domain) / 2, y + 16, self.domain, text);
            p.body.push_str("</g>");
        }
        p.body.push_str("</g>");
        p.bound(x + rx, y + ry);
    }
}
struct Link<'a> {
    from: usize,
    to: usize,
    cardinality: &'a str,
    total: bool,
    subset: bool,
}
impl<'a> Link<'a> {
    fn new(from: usize, to: usize, cardinality: &'a str, total: bool, subset: bool) -> Self {
        Self {
            from,
            to,
            cardinality,
            total,
            subset,
        }
    }
    fn draw(&self, p: &mut Page, vertices: &[Vertex], horizontal: bool, offset: i32) {
        let a = &vertices[self.from];
        let b = &vertices[self.to];
        let mut mx = (a.x + b.x) / 2;
        let mut my = (a.y + b.y) / 2;
        if horizontal {
            my += offset;
        } else {
            mx += offset;
        }
        let dx = (b.x - a.x).signum();
        let dy = (b.y - a.y).signum();
        let path = if horizontal {
            format!(
                "M{} {}C{} {} {} {} {mx} {my}S{} {} {} {}",
                a.x,
                a.y,
                a.x + a.rx * dx,
                a.y,
                mx - 22 * dx,
                my,
                b.x - b.rx * dx,
                b.y,
                b.x,
                b.y
            )
        } else {
            format!(
                "M{} {}C{} {} {} {} {mx} {my}S{} {} {} {}",
                a.x,
                a.y,
                a.x,
                a.y + a.ry * dy,
                mx,
                my - 22 * dy,
                b.x,
                b.y - b.ry * dy,
                b.x,
                b.y
            )
        };
        let width = if self.total { 6 } else { 2 };
        write!(
            p.body,
            r#"<path d="{path}" fill="none" stroke="{INK}" stroke-width="{width}"/>"#
        )
        .unwrap();
        if self.total {
            write!(
                p.body,
                r#"<path d="{path}" fill="none" stroke="white" stroke-width="2"/>"#
            )
            .unwrap();
        }
        if self.subset {
            // A branch opening toward its superclass is a subset connector.
            let angle = if horizontal {
                if dx >= 0 { 0 } else { 180 }
            } else if dy >= 0 {
                90
            } else {
                -90
            };
            write!(p.body,r#"<path data-subset="true" transform="translate({mx} {my}) rotate({angle})" d="M-7 -9H-1a9 9 0 0 1 0 18H-7" stroke="{INK}" stroke-width="2" fill="none"/>"#).unwrap();
        }
        if !self.cardinality.is_empty() {
            let w = measure(self.cardinality) + 14;
            p.rect(mx - w / 2, my - 13, w, 26, "white", "#cfdeea");
            p.label(mx - w / 2 + 7, my + 5, self.cardinality, INK);
        }
    }
}
fn arrange(nodes: &mut [Vertex], edges: &[Link], horizontal: bool, top: i32) -> Result<(), String> {
    let mut indegree = vec![0; nodes.len()];
    let mut children = vec![vec![]; nodes.len()];
    let mut parent = vec![None; nodes.len()];
    for edge in edges {
        indegree[edge.to] += 1;
        children[edge.from].push(edge.to);
        parent[edge.to] = Some(edge.from);
    }
    let mut rank = vec![0; nodes.len()];
    let mut queue: VecDeque<_> = (0..nodes.len()).filter(|&i| indegree[i] == 0).collect();
    while let Some(i) = queue.pop_front() {
        for &j in &children[i] {
            rank[j] = rank[j].max(rank[i] + 1);
            indegree[j] -= 1;
            if indegree[j] == 0 {
                queue.push_back(j);
            }
        }
    }
    if indegree.iter().any(|n| *n > 0) {
        return Err("Chen 상속 또는 관계의 순환 참조를 확인하세요.".into());
    }
    let mut bands = vec![vec![]; rank.iter().max().unwrap() + 1];
    for (i, r) in rank.into_iter().enumerate() {
        bands[r].push(i);
    }
    let span = |n: &Vertex| if horizontal { n.ry } else { n.rx };
    let depth = |n: &Vertex| if horizontal { n.rx } else { n.ry };
    let totals: Vec<i32> = bands
        .iter()
        .map(|row| row.iter().map(|&i| span(&nodes[i]) * 2 + 55).sum())
        .collect();
    let widest = *totals.iter().max().unwrap();
    let mut along = if horizontal { 26 } else { top + 24 };
    for (row, width) in bands.iter_mut().zip(totals) {
        row.sort_by_key(|&i| {
            parent[i].map_or(0, |j| if horizontal { nodes[j].y } else { nodes[j].x })
        });
        let mut cross = (widest - width) / 2 + if horizontal { top + 30 } else { 30 };
        let max = row.iter().map(|&i| depth(&nodes[i])).max().unwrap_or(0);
        along += max;
        for &i in row.iter() {
            let side = cross + span(&nodes[i]);
            let (x, y) = if horizontal {
                (along, side)
            } else {
                (side, along)
            };
            nodes[i].x = x;
            nodes[i].y = y;
            cross += span(&nodes[i]) * 2 + 55;
        }
        along += max + 100;
    }
    Ok(())
}

fn identifier(s: &str) -> Result<&str, String> {
    let s = s.trim();
    if s.is_empty() || s.contains(['{', '}', '<', '>', '"']) {
        return Err(BAD.into());
    }
    Ok(s)
}
fn declaration(s: &str, shape: Shape) -> Result<(&str, Vertex<'_>), String> {
    let mut names = s.split("<<");
    let raw = names.next().unwrap().trim();
    let mut tags = vec![];
    for name in names {
        tags.push(identifier(name.trim().strip_suffix(">>").ok_or(BAD)?)?);
    }
    let (label, rest) = if let Some(quoted) = raw.strip_prefix('"') {
        let (label, alias) = quoted.split_once('"').ok_or(BAD)?;
        (label, alias.trim().strip_prefix("as ").unwrap_or(label))
    } else {
        ("", raw)
    };
    let (id, domain) = rest.split_once(':').unwrap_or((rest, ""));
    let id = identifier(id)?;
    if shape != Shape::Attribute && !domain.is_empty() {
        return Err(BAD.into());
    }
    Ok((
        id,
        Vertex::new(
            shape,
            if label.is_empty() { id } else { label },
            domain.trim(),
            tags,
        ),
    ))
}
fn valid_bound(value: &str) -> bool {
    matches!(value.trim(), "M" | "N" | "*" | "m" | "n") || value.trim().parse::<u32>().is_ok()
}
fn cardinality(value: &str) -> bool {
    if let Some(range) = value.strip_prefix('(').and_then(|s| s.strip_suffix(')'))
        && let Some((a, b)) = range.split_once(',')
    {
        return valid_bound(a) && valid_bound(b);
    }
    valid_bound(value)
}

pub(super) fn draw(_: &str, lines: &[&str]) -> ResultSvg {
    let mut ids = HashMap::new();
    let mut nodes: Vec<Vertex> = vec![];
    let mut parents: Vec<usize> = vec![];
    let mut edges = vec![];
    let mut pending = vec![];
    let mut horizontal = false;
    let mut partial = false;
    let mut title = "";
    let mut styles = HashMap::<&str, Style>::new();
    let mut style = None;
    for line in lines {
        let s = line.trim().trim_end_matches(';').trim();
        if s.starts_with('\'') {
            continue;
        }
        if s == "<style>" {
            style = Some("");
            continue;
        }
        if s == "</style>" {
            style = None;
            continue;
        }
        if let Some(class) = style {
            if s == "}" {
                style = Some("");
                continue;
            }
            if let Some(key) = s.strip_suffix('{') {
                style = Some(key.trim().trim_start_matches('.'));
                continue;
            }
            let st = styles.entry(class).or_default();
            let (key, value) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
            if let Some(color) = paint(value.trim()) {
                match key.to_ascii_lowercase().as_str() {
                    "backgroundcolor" => st.fill = Some(color),
                    "fontcolor" => st.font = Some(color),
                    "linecolor" => st.line = Some(color),
                    _ => partial = true,
                }
            } else {
                partial = true;
            }
            continue;
        }
        if s == "}" {
            parents.pop().ok_or(BAD)?;
            continue;
        }
        let (part, nest) = if let Some(rest) = s.strip_suffix('{') {
            (rest.trim_end(), true)
        } else if let Some(rest) = s.strip_suffix("{}") {
            (rest.trim_end(), false)
        } else {
            (s, false)
        };
        if let Some(&parent) = parents.last() {
            let (_, mut v) = declaration(part, Shape::Attribute)?;
            v.partial_key = nodes[parent].has("weak");
            edges.push(Link::new(parent, nodes.len(), "", false, false));
            if nest {
                parents.push(nodes.len());
            }
            nodes.push(v);
            continue;
        }
        if s == "left to right direction" || s == "top to bottom direction" {
            horizontal = s.starts_with("left");
            continue;
        }
        if let Some(t) = s.strip_prefix("title ") {
            title = t;
            continue;
        }
        if let Some((kind, rest)) = part.split_once(char::is_whitespace)
            && matches!(kind, "entity" | "relationship")
        {
            let shape = if kind == "entity" {
                Shape::Entity
            } else {
                Shape::Relationship
            };
            let (id, v) = declaration(rest.trim(), shape)?;
            if ids.insert(id, nodes.len()).is_some() {
                return Err("Chen 엔터티 또는 관계 이름이 중복되었습니다.".into());
            }
            if nest {
                parents.push(nodes.len());
            }
            nodes.push(v);
            continue;
        }
        if s.starts_with("skinparam ") || s.starts_with('!') {
            partial = true;
            continue;
        }
        pending.push(s);
    }
    if !parents.is_empty() || nodes.is_empty() || style.is_some() {
        return Err(BAD.into());
    }
    let lookup = |id: &str| {
        ids.get(id.trim())
            .copied()
            .ok_or("선언되지 않은 Chen 엔터티 또는 관계입니다.")
    };
    for line in pending {
        let (src, rest) = line.split_once(char::is_whitespace).ok_or(BAD)?;
        let src = lookup(src)?;
        let rest = rest.trim();
        let mut chars = rest.chars();
        let symbol = chars.next().ok_or(BAD)?;
        if !matches!(symbol, '=' | '-') {
            return Err(BAD.into());
        }
        let (label, dst) = chars.as_str().split_once(symbol).ok_or(BAD)?;
        let dst = dst.trim();
        let total = symbol == '=';
        if matches!(label, ">" | "<") {
            if let Some((code, members)) = dst.split_once('{') {
                let code = code.trim();
                if !matches!(code, "o" | "d" | "U") {
                    return Err(BAD.into());
                }
                let index = nodes.len();
                nodes.push(Vertex::new(Shape::Category, code, "", vec![]));
                edges.push(Link::new(src, index, "", total, false));
                for id in members.trim().strip_suffix('}').ok_or(BAD)?.split(',') {
                    let to = lookup(id)?;
                    if nodes[to].shape != Shape::Entity || nodes[src].shape != Shape::Entity {
                        return Err(BAD.into());
                    }
                    edges.push(Link::new(index, to, "", false, true));
                }
            } else {
                let dst = lookup(dst)?;
                let (a, b) = if label == ">" { (src, dst) } else { (dst, src) };
                if nodes[a].shape != Shape::Entity || nodes[b].shape != Shape::Entity {
                    return Err(BAD.into());
                }
                edges.push(Link::new(a, b, "", total, true));
            }
        } else {
            if !cardinality(label) {
                return Err("Chen 연결에는 수 또는 (최소,최대) 카디널리티가 필요합니다.".into());
            }
            let dst = lookup(dst)?;
            if nodes[src].shape == nodes[dst].shape {
                return Err("카디널리티는 엔터티와 관계 사이에만 지정하세요.".into());
            }
            edges.push(Link::new(src, dst, label, total, false));
        }
    }
    // Cardinality links have no direction. Orient them consistently if their
    // declaration order would otherwise create a cycle in the drawing ranks.
    if arrange(
        &mut nodes,
        &edges,
        horizontal,
        if title.is_empty() { 0 } else { 36 },
    )
    .is_err()
    {
        for e in &mut edges {
            if !e.cardinality.is_empty() && nodes[e.to].shape == Shape::Relationship {
                std::mem::swap(&mut e.from, &mut e.to);
            }
        }
        arrange(
            &mut nodes,
            &edges,
            horizontal,
            if title.is_empty() { 0 } else { 36 },
        )?;
    }
    let mut p = Page::default();
    p.label(28, 26, title, INK);
    let pair = |edge: &Link| (edge.from.min(edge.to), edge.from.max(edge.to));
    let mut remaining = HashMap::new();
    for e in &edges {
        *remaining.entry(pair(e)).or_insert(0) += 1;
    }
    let mut used = HashMap::new();
    for e in &edges {
        let n = used.entry(pair(e)).or_insert(0);
        let offset = (*n * 2 + 1 - remaining[&pair(e)]) * if horizontal { 21 } else { 33 };
        e.draw(&mut p, &nodes, horizontal, offset);
        *n += 1;
    }
    for node in &nodes {
        node.draw(&mut p, &styles, &mut partial);
    }
    p.finish(if partial {
        "일부 Chen 스타일 또는 추가 지시문은 적용하지 않았습니다."
    } else {
        ""
    })
}
