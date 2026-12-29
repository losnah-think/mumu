mod activity;
mod annotations;
mod compact;
mod containers;
mod iso;
mod lanes;
mod links;
pub(crate) mod mermaid;
mod returns;
mod scene;
mod style;
mod timed;
mod uml;
use crate::{Diagram, Kind, Node};
use scene::{Caption, Panel, Scene};
use std::{collections::VecDeque, fmt::Write};

pub(crate) fn xml(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

// Use the same conservative text metrics in the browser, WASM and the CLI.
fn width(c: char) -> i32 {
    match c {
        ' ' => 5,
        'M' | 'W' | 'm' | 'w' | '@' => 15,
        'A'..='Z' => 12,
        _ if c.is_ascii() => 9,
        _ => 16,
    }
}

struct Label {
    lines: Vec<String>,
    size: Option<i32>,
    attrs: String,
    color: Option<String>,
    w: i32,
    h: i32,
}

impl Label {
    fn new(value: &str, limit: i32) -> Self {
        let mut lines = vec![String::new()];
        let (mut w, mut row) = (0, 0);
        for c in value.chars() {
            if c == '\n' {
                lines.push(String::new());
                row = 0;
                continue;
            }
            if row + width(c) > limit {
                lines.push(String::new());
                row = 0;
            }
            lines.last_mut().unwrap().push(c);
            row += width(c);
            w = w.max(row);
        }
        Self {
            w,
            h: lines.len() as i32 * 21,
            size: None,
            attrs: String::new(),
            color: None,
            lines,
        }
    }

    fn styled(mut self, n: &Node, prefix: &str) -> Self {
        let key = |suffix: &str| {
            n.properties
                .get(&format!("ink.{prefix}{suffix}"))
                .map(String::as_str)
        };
        if let Some(size) = key("size")
            .and_then(|v| v.parse::<i32>().ok())
            .filter(|s| (6..=96).contains(s))
        {
            self.size = Some(size);
            self.w = (self.w * size + 15) / 16;
            self.h = (self.lines.len() as i32) * (size + 5);
        }
        if let Some(color) = key("color").filter(|v| crate::is_color(v)) {
            self.color = Some(color.to_owned());
            write!(self.attrs, " data-ink-color=\"{color}\"").unwrap();
        }
        if prefix.is_empty() && n.properties.contains_key("ink.link") {
            self.attrs.push_str(" data-flow-link=\"inert\"");
            if let Some(thickness) = key("underline")
                .unwrap_or("1")
                .parse::<u8>()
                .ok()
                .filter(|v| (1..=20).contains(v))
            {
                write!(
                    self.attrs,
                    " text-decoration=\"underline\" text-decoration-thickness=\"{thickness}px\""
                )
                .unwrap();
            }
        }
        if let Some(font) = key("font") {
            write!(self.attrs, " font-family=\"{}\"", xml(font)).unwrap();
        }
        match key("weightName") {
            Some("bold") => self.attrs.push_str(" font-weight=\"bold\""),
            Some("italic") => self.attrs.push_str(" font-style=\"italic\""),
            Some("plain" | "normal") => self.attrs.push_str(" font-weight=\"normal\""),
            _ => {}
        }
        self
    }
    fn draw(&self, out: &mut String, x: i32, y: i32, size: i32, color: &str) {
        let size = self.size.unwrap_or(size);
        let color = self.color.as_deref().unwrap_or(color);
        let mut top = y - self.h / 2 + self.size.map_or(15, |s| s - 1);
        for line in &self.lines {
            write!(
                out,
                r#"<text x="{x}" y="{top}" font-size="{size}"{} fill="{color}">{}</text>"#,
                self.attrs,
                xml(line)
            )
            .unwrap();
            top += self.size.map_or(21, |s| s + 5);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Bounds {
    x: i32,
    y: i32,
    rx: i32,
    ry: i32,
}

impl Bounds {
    fn new(node: &Node, label: &Label) -> Self {
        let (rx, ry) = match node.kind.as_str() {
            "decision" => ((label.w + 22).max(91), label.h + 21),
            "start" | "end" => ((label.w / 2 + 37).max(70), label.h / 2 + 13),
            "task" => ((label.w / 2 + 37).max(82), label.h / 2 + 16),
            _ => ((label.w / 2 + 20).max(60), label.h / 2 + 13),
        };
        Self {
            rx,
            ry,
            ..Self::default()
        }
    }

    fn oriented(self, right: bool) -> Self {
        if right {
            Self {
                x: self.y,
                y: self.x,
                rx: self.ry,
                ry: self.rx,
            }
        } else {
            self
        }
    }
}

fn layers(d: &Diagram, children: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let n = children.len();
    let mut incoming = vec![0; n];
    for &target in children.iter().flatten() {
        incoming[target] += 1;
    }
    let mut ready: VecDeque<_> = (0..n)
        .filter(|&i| incoming[i] == 0 || d.nodes[i].kind == "start")
        .collect();
    let mut placed = vec![false; n];
    let mut rank = vec![0; n];
    // When only cycles remain, open one at its first declared node.
    while let Some(i) = ready
        .pop_front()
        .or_else(|| placed.iter().position(|&seen| !seen))
    {
        placed[i] = true;
        for &target in &children[i] {
            if !placed[target] && d.nodes[target].kind != "start" {
                rank[target] = rank[target].max(rank[i] + 1);
                incoming[target] -= 1;
                if incoming[target] == 0 {
                    ready.push_back(target);
                }
            }
        }
    }
    let mut rows = vec![vec![]; rank.iter().max().copied().unwrap_or(0) + 1];
    for (i, level) in rank.into_iter().enumerate() {
        rows[level].push(i);
    }
    rows
}

// Reorder neighboring ranks by their barycenters. Keep a sweep only if
// it reduces edge inversions. Ignore back edges routed along outside rails.
fn reduce_crossings(rows: &mut [Vec<usize>], parents: &[Vec<usize>], children: &[Vec<usize>]) {
    if rows.len() < 2 || rows.iter().all(|r| r.len() <= 1) {
        return;
    }
    let mut rank = vec![0; parents.len()];
    let mut pos = rank.clone();
    for (level, row) in rows.iter().enumerate() {
        for (x, &i) in row.iter().enumerate() {
            rank[i] = level;
            pos[i] = x;
        }
    }
    let crossings = |order: &[usize]| {
        let mut total = 0;
        for row in rows.iter().take(rows.len() - 1) {
            let mut edges = Vec::new();
            for &i in row {
                for &j in &children[i] {
                    if rank[j] != rank[i] + 1 {
                        continue;
                    }
                    let (x, y) = (order[i], order[j]);
                    total += edges
                        .iter()
                        .filter(|&&(a, b)| (a < x && b > y) || (a > x && b < y))
                        .count();
                    edges.push((x, y));
                }
            }
        }
        total
    };
    let mut score = crossings(&pos);
    for forward in [true, false, true, false] {
        if score == 0 {
            break;
        }
        let mut candidate = pos.clone();
        for level in 1..rows.len() {
            let r = if forward {
                level
            } else {
                rows.len() - 1 - level
            };
            let adjacent = if forward { r - 1 } else { r + 1 };
            let mut row = rows[r].clone();
            row.sort_by_cached_key(|&i| {
                let neighbors = if forward { &parents[i] } else { &children[i] };
                let mut weight = 0;
                let mut count = 0;
                for &j in neighbors {
                    if rank[j] == adjacent {
                        weight += candidate[j];
                        count += 1;
                    }
                }
                (
                    (weight * 1024)
                        .checked_div(count)
                        .unwrap_or(candidate[i] * 1024),
                    candidate[i],
                )
            });
            for (x, &i) in row.iter().enumerate() {
                candidate[i] = x;
            }
        }
        let next = crossings(&candidate);
        if next < score {
            pos = candidate;
            score = next;
        }
    }
    for row in rows {
        row.sort_by_key(|&i| pos[i]);
    }
}

fn edge_width(kind: Kind) -> i32 {
    match kind {
        Kind::Dataflow => 164,
        Kind::Lifecycle => 122,
        _ => 102,
    }
}

pub(crate) fn guard(text: &str) -> String {
    let s = text.trim();
    if s.is_empty() || (s.starts_with('[') && s.ends_with(']')) {
        s.to_owned()
    } else {
        format!("[{s}]")
    }
}

fn layout(
    d: &Diagram,
    links: &[(usize, usize, &str)],
    boxes: &mut [Bounds],
    right: bool,
    refine: bool,
) -> Option<returns::Routing> {
    let activity = activity::enabled(d);
    let mut children = vec![vec![]; boxes.len()];
    let mut parents = vec![vec![]; boxes.len()];
    let mut spacing = vec![
        style::gap(
            d,
            "ink.rankGap",
            if right {
                98
            } else if activity {
                38
            } else {
                55
            }
        );
        boxes.len()
    ];
    for &(a, b, text) in links {
        if d.kind != Kind::Sequence && !text.is_empty() {
            let label = if activity && d.nodes[a].kind == "decision" {
                Label::new(&guard(text), 160)
            } else {
                Label::new(text, edge_width(d.kind))
            }
            .styled(&d.nodes[a], "arrow.");
            spacing[a] = spacing[a].max(if right { label.w + 44 } else { label.h + 34 });
        }
        children[a].push(b);
        parents[b].push(a);
    }
    if activity {
        return returns::layout(d, links, boxes, &spacing, refine);
    }
    let tree = matches!(d.kind, Kind::Mindmap | Kind::Tree);
    let mut rows = if d.kind == Kind::Sequence {
        vec![(0..boxes.len()).collect()]
    } else {
        layers(d, &children)
    };
    if !tree && d.kind != Kind::Sequence {
        reduce_crossings(&mut rows, &parents, &children);
    }
    let mut y = 0;
    for row in &rows {
        let ry = row.iter().map(|&i| boxes[i].ry).max().unwrap_or(0);
        y += ry;
        let gap = style::gap(
            d,
            "ink.nodeGap",
            match d.kind {
                Kind::Sequence => 100,
                Kind::Lifecycle => 136,
                _ => 64,
            },
        );
        let mut x = -(row.iter().map(|&i| boxes[i].rx * 2 + gap).sum::<i32>() - gap) / 2;
        for &i in row {
            x += boxes[i].rx;
            boxes[i].x = x;
            boxes[i].y = y;
            if row.len() == 1
                && let [parent] = parents[i][..]
                && children[parent].len() == 1
                && boxes[parent].y < y
            {
                boxes[i].x = boxes[parent].x;
            }
            x += boxes[i].rx + gap;
        }
        y += ry + row.iter().map(|&i| spacing[i]).max().unwrap_or(0);
    }
    if tree {
        // Reserve enough space for both the parent and its entire subtree.
        let mut span = vec![0; boxes.len()];
        for &i in rows.iter().rev().flatten() {
            let descendants = children[i].iter().map(|&j| span[j]).sum::<i32>();
            span[i] = descendants.max(2 * boxes[i].rx + 17);
        }
        for &i in rows.iter().flatten() {
            let mut x = boxes[i].x - children[i].iter().map(|&j| span[j]).sum::<i32>() / 2;
            for &j in &children[i] {
                boxes[j].x = x + span[j] / 2;
                x += span[j];
            }
        }
    }
    for b in boxes {
        *b = b.oriented(right);
    }
    None
}

#[derive(Default)]
struct Canvas {
    /// Projected extent, tracked only for the 2.5D view.
    iso: Option<[f64; 4]>,
    reverse: bool,
    activity: bool,
    routes: Option<Vec<Vec<(i32, i32)>>>,
    edge: links::Ink,
    body: String,
    extent: Option<(i32, i32, i32, i32)>,
}

impl Canvas {
    fn include(&mut self, x: i32, y: i32, rx: i32, ry: i32) {
        let (l, t, r, b) = self.extent.unwrap_or((x, y, x, y));
        self.extent = Some((l.min(x - rx), t.min(y - ry), r.max(x + rx), b.max(y + ry)));
        if let Some([l, t, r, b]) = &mut self.iso {
            *l = l.min(iso::project(x - rx, y + ry).0);
            *t = t.min(iso::project(x - rx, y - ry).1);
            *r = r.max(iso::project(x + rx, y - ry).0);
            *b = b.max(iso::project(x + rx, y + ry).1);
        }
    }

    fn badge(&mut self, text: &str, x: i32, y: i32, limit: i32, sequence: bool, source: &Node) {
        if text.is_empty() {
            return;
        }
        let decision = self.activity && source.kind == "decision";
        let display = decision.then(|| guard(text));
        let label = Label::new(display.as_deref().unwrap_or(text), limit).styled(source, "arrow.");
        let (w, h) = (label.w + 10, label.h + 2);
        self.include(x, y, w / 2, h / 2);
        let (fill, stroke, color) = if sequence {
            ("#ffffff", "none", "#146c63")
        } else if decision && activity::priority(text) > 0 {
            ("#FFF1ED", "#F5C0AB", "#A13B18")
        } else if decision {
            ("#EDF5FF", "#C2D8FA", "#144997")
        } else {
            ("#f4fbfa", "#c8e6e0", "#146c63")
        };
        write!(
            self.body,
            r#"<rect x="{}" y="{}" width="{w}" height="{h}" rx="6" fill="{fill}" stroke="{stroke}"/>"#,
            x - w / 2,
            y - h / 2
        ).unwrap();
        write!(
            self.body,
            r#"<g data-flow-box="{} {} {w} {h}" data-flow-label="{}">"#,
            x - w / 2,
            y - h / 2,
            xml(text)
        )
        .unwrap();
        label.draw(&mut self.body, x, y, 14, color);
        self.body.push_str("</g>");
    }

    fn path(&mut self, points: &[(i32, i32)], right: bool) {
        let reverse = self.reverse;
        let xy = |(x, y): (i32, i32)| {
            let y = if reverse { -y } else { y };
            if right { (y, x) } else { (x, y) }
        };
        for &p in points {
            let (x, y) = xy(p);
            self.include(x, y, 0, 0);
        }
        if self.edge.hidden {
            return;
        }
        if !self.edge.qualifier.is_empty() {
            let label = Label::new(&self.edge.qualifier, 180);
            let (x, y) = xy(points[0]);
            let (tx, ty) = xy(points[1]);
            let (w, h) = (label.w + 14, label.h + 6);
            let (l, t) = if x == tx {
                (x + 3, y + if ty < y { -h } else { 0 })
            } else {
                (x + if tx < x { -w } else { 0 }, y - h - 2)
            };
            self.include(l + w / 2, t + h / 2, w / 2 + 1, h / 2 + 1);
            write!(self.body,r##"<rect class="qualifier" x="{l}" y="{t}" width="{w}" height="{h}" fill="#fff" stroke="#687f93"/>"##).unwrap();
            label.draw(&mut self.body, l + w / 2, t + h / 2, 13, "#315777");
        }
        for i in 0..2 {
            let role = &self.edge.roles[i];
            if role.is_empty() {
                continue;
            }
            let (a, b) = if i == 0 {
                (points[0], points[1])
            } else {
                (points[points.len() - 1], points[points.len() - 2])
            };
            let (x, y) = xy(a);
            let (u, v) = xy(b);
            let label = Label::new(role, 124);
            let (x, y) = if x == u {
                (x + label.w / 2 + 12, y + 18 * (v - y).signum())
            } else {
                (x + (16 + label.w / 2) * (u - x).signum(), y - 15)
            };
            self.include(x, y, label.w / 2 + 4, label.h / 2 + 3);
            self.body.push_str(r#"<g class="multiplicity">"#);
            label.draw(&mut self.body, x, y, 13, "#315777");
            self.body.push_str("</g>");
        }
        if let Some(step) = self.edge.step {
            let (x, y) = xy(points[0]);
            let (u, v) = xy(points[1]);
            let (x, y) = (x + (u - x).clamp(-24, 24), y + (v - y).clamp(-24, 24));
            let title = Label::new(&step.to_string(), 110);
            let w = (title.w / 2 + 6).max(12);
            self.include(x, y, w, 12);
            write!(
                self.body,
                r##"<ellipse cx="{x}" cy="{y}" rx="{w}" ry="12" fill="#175c56"/>"##
            )
            .unwrap();
            title.draw(&mut self.body, x, y, 12, "#ffffff");
        }
        let out = &mut self.body;
        let (x, y) = xy(points[0]);
        let mut attrs = self.edge.attrs.clone();
        if !self.edge.id.is_empty() {
            write!(attrs, " data-edge-id=\"{}\"", xml(&self.edge.id)).unwrap();
        }
        if self.edge.animation.is_some() && !attrs.contains("stroke-dasharray") {
            attrs.push_str(" stroke-dasharray=\"9 5\"");
        }
        let weight =
            self.edge
                .width
                .as_deref()
                .unwrap_or(if self.edge.bold { "3.8" } else { "1.8" });
        let stroke = self.edge.stroke.as_deref().unwrap_or("#687f93");
        write!(
            out,
            r##"<path fill="none" stroke="{stroke}" stroke-width="{weight}" {} d="M{x} {y}"##,
            attrs
        )
        .unwrap();
        for triple in points.windows(3) {
            let (x, y) = xy(triple[1]);
            if self.edge.linear {
                write!(out, " L{x} {y}").unwrap();
                continue;
            }
            let radius = self.edge.corner.unwrap_or(11);
            let tangent = |p| {
                let (a, b) = xy(p);
                (
                    x + ((a - x) / 2).clamp(-radius, radius),
                    y + ((b - y) / 2).clamp(-radius, radius),
                )
            };
            let (a, b) = tangent(triple[0]);
            let (c, d) = tangent(triple[2]);
            write!(out, " L{a} {b} Q{x} {y} {c} {d}").unwrap();
        }
        let (x, y) = xy(*points.last().unwrap());
        if let Some(duration) = self.edge.animation {
            write!(out,r#" L{x} {y}"><animate attributeName="stroke-dashoffset" from="14" to="0" dur="{duration}" repeatCount="indefinite"/></path>"#).unwrap()
        } else {
            write!(out, " L{x} {y}\"/>").unwrap();
        }
    }

    fn flow(&mut self, d: &Diagram, scene: &Scene, right: bool, native: bool) {
        let links = scene.links.as_slice();
        let boxes = &scene.actual;
        self.reverse = matches!(d.direction.as_str(), "up" | "left");
        let mut boxes: Vec<_> = boxes
            .iter()
            .zip(&d.nodes)
            .map(|(&b, n)| {
                if right && scene::event(d.kind, n) {
                    Bounds {
                        x: b.x,
                        y: b.y - b.ry + 20,
                        rx: 18,
                        ry: 18,
                    }
                    .oriented(right)
                } else {
                    b.oriented(right)
                }
            })
            .collect();
        if self.reverse {
            for b in &mut boxes {
                b.y = -b.y;
            }
        }
        let left = boxes.iter().map(|b| b.x - b.rx).min().unwrap_or(0);
        let right_edge = boxes.iter().map(|b| b.x + b.rx).max().unwrap_or(0);
        let mut rail = if d.kind == Kind::Lifecycle { 86 } else { 42 };
        let activity = native && activity::enabled(d);
        self.activity = activity;
        let wires = if activity {
            returns::wires(d, scene, &boxes)
        } else {
            vec![]
        };
        let mut captions = Vec::new();
        let threshold = style::gap(d, "ink.groupInheritance", 0) as usize;
        let mut inheritance = std::collections::BTreeMap::new();
        if threshold > 0 {
            for (&(_, dest, _), e) in links.iter().zip(&d.edges) {
                if e.kind == "inherits" {
                    *inheritance.entry(dest).or_insert(0usize) += 1;
                }
            }
        }
        let mut arrowheads = std::collections::BTreeSet::new();
        for (index, (&(i, j, text), edge)) in links.iter().zip(&d.edges).enumerate() {
            if d.nodes[i].properties.contains_key("uml.hidden")
                || d.nodes[j].properties.contains_key("uml.hidden")
            {
                continue;
            }
            self.edge = links::ink(&d.nodes[i], index, &edge.kind);
            if self.edge.hidden {
                continue;
            }
            if activity && self.edge.attrs == style::edge("") {
                self.edge.attrs = r#"marker-end="url(#flow-open)""#.into();
            }
            let decision = activity && d.nodes[i].kind == "decision";
            let limit = if decision { 160 } else { edge_width(d.kind) };
            let (mut a, mut b) = (boxes[i], boxes[j]);
            let grouped = edge.kind == "inherits"
                && inheritance.get(&j).is_some_and(|count| *count >= threshold);
            if grouped && !arrowheads.insert(j) {
                self.edge.attrs.clear();
            }
            if matches!(d.kind, Kind::Class | Kind::Erd | Kind::Sysml) && b.y - b.ry > a.y + a.ry {
                // Separate endpoint markers when several relations share a box.
                let side = (b.x - a.x).signum();
                if links.iter().any(|&(from, to, _)| from == i && to != j) {
                    a.x += side * a.rx / 2;
                }
                if !grouped && links.iter().any(|&(from, to, _)| from != i && to == j) {
                    b.x -= side * b.rx / 2;
                }
            }
            let (start, end) = (a.y + a.ry, b.y - b.ry);
            let wire = wires.get(index).and_then(Option::as_ref);
            if !wires.is_empty() {
                self.edge.linear = true;
                write!(
                    self.edge.attrs,
                    r#" data-flow-route="{index}" data-flow-from="{}" data-flow-to="{}""#,
                    xml(&edge.from),
                    xml(&edge.to)
                )
                .unwrap();
            }
            let (points, (x, y)) = if let Some(w) = wire {
                if let Some(chain) = w.chain {
                    write!(self.edge.attrs, r#" data-flow-chain="{chain}""#).unwrap();
                    self.edge.stroke.get_or_insert_with(|| w.color.into());
                    self.edge.width.get_or_insert_with(|| "2.2".into());
                }
                (w.points.clone(), w.label)
            } else if i == j {
                let x = a.x + a.rx + 44;
                let y = a.y - a.ry - 32;
                (
                    vec![
                        (a.x + a.rx, a.y),
                        (x, a.y),
                        (x, y),
                        (a.x, y),
                        (a.x, a.y - a.ry),
                    ],
                    (x, y),
                )
            } else if (a.y - b.y).abs() <= a.ry + b.ry && (a.x - b.x).abs() > a.rx + b.rx {
                // Dragging a successor beside its parent should connect the facing sides.
                let side = (b.x - a.x).signum();
                let (from, to) = (a.x + side * a.rx, b.x - side * b.rx);
                let x = (from + to) / 2;
                let path = if a.y == b.y {
                    vec![(from, a.y), (to, b.y)]
                } else {
                    vec![(from, a.y), (x, a.y), (x, b.y), (to, b.y)]
                };
                (path, (x, (a.y + b.y) / 2))
            } else if activity
                && let Some(route) = activity::route(d, links, &boxes[..d.nodes.len()], index)
            {
                route
            } else if end > start
                && !boxes[..d.nodes.len()].iter().any(|v| {
                    v.y > start
                        && v.y < end
                        && v.x - v.rx < a.x.max(b.x)
                        && v.x + v.rx > a.x.min(b.x)
                })
            {
                let y = (start + end) / 2;
                let path = if a.x == b.x {
                    vec![(a.x, start), (b.x, end)]
                } else {
                    vec![(a.x, start), (a.x, y), (b.x, y), (b.x, end)]
                };
                (path, ((a.x + b.x) / 2, y))
            } else {
                let side = if a.x + b.x < left + right_edge { -1 } else { 1 };
                let x = if side < 0 {
                    left - rail
                } else {
                    right_edge + rail
                };
                rail += 22;
                (
                    vec![
                        (a.x + side * a.rx, a.y),
                        (x, a.y),
                        (x, b.y),
                        (b.x + side * b.rx, b.y),
                    ],
                    (x, (a.y + b.y) / 2),
                )
            };
            // An already placed badge is an obstacle for later native paths.
            let badge = (native && !text.is_empty()).then(|| {
                let label = if decision {
                    Label::new(&guard(text), limit)
                } else {
                    Label::new(text, limit)
                }
                .styled(&d.nodes[i], "arrow.");
                let (w, h) = (label.w / 2 + 7, label.h / 2 + 3);
                let (rx, ry) = if right { (h, w) } else { (w, h) };
                Bounds { x, y, rx, ry }
            });
            let (points, (x, y)) = if native
                && wire.is_none()
                && i != j
                && (links::obstructed(&points, &boxes, i, j)
                    || links::crowded(&boxes, badge, (x, y)))
                && let Some((path, label)) = links::detour(&boxes, i, j, rail, badge, d.nodes.len())
            {
                (path, label)
            } else {
                (points, (x, y))
            };
            if let Some(routes) = &mut self.routes {
                routes[index] = points;
            } else {
                self.path(&points, right);
            }
            if let Some(b) = badge {
                boxes.push(Bounds { x, y, ..b })
            }
            if self.routes.is_some() {
                continue;
            }
            let y = if self.reverse { -y } else { y };
            let (x, y) = if right { (y, x) } else { (x, y) };
            if matches!(d.kind, Kind::Lifecycle | Kind::Dataflow) {
                captions.push((text, x, y, i));
            } else {
                self.badge(text, x, y, limit, false, &d.nodes[i]);
            }
        }
        if self.routes.is_none() && !wires.is_empty() {
            returns::crossings(Some(self), &wires, links);
        }
        for (text, x, y, i) in captions {
            self.badge(text, x, y, edge_width(d.kind), false, &d.nodes[i]);
        }
    }

    fn sequence(&mut self, d: &Diagram, links: &[(usize, usize, &str)], boxes: &[Bounds]) {
        let mut y = boxes.iter().map(|b| b.y + b.ry).max().unwrap_or(0);
        for (index, (&(i, j, text), edge)) in links.iter().zip(&d.edges).enumerate() {
            self.edge = links::ink(&d.nodes[i], index, &edge.kind);
            let (a, b) = (boxes[i].x, boxes[j].x);
            let w = if i == j {
                140
            } else {
                (a - b).abs().saturating_sub(22).clamp(80, 320)
            };
            let h = Label::new(text, w).h;
            y += h + 46;
            let x = if i == j { a + 86 } else { (a + b) / 2 };
            self.badge(text, x, y - 10 - h / 2, w, true, &d.nodes[i]);
            if i == j {
                self.path(&[(a, y), (x, y), (x, y + 25), (a, y + 25)], false);
                y += 25;
            } else {
                self.path(&[(a, y), (b, y)], false);
            }
        }
        y += 28;
        let messages = std::mem::take(&mut self.body);
        for b in boxes {
            self.include(b.x, y, 0, 0);
            write!(
                self.body,
                r##"<path d="M{} {} V{y}" stroke="#9bafbe" stroke-width="1.5" stroke-dasharray="5 5"/>"##,
                b.x, b.y + b.ry
            ).unwrap();
        }
        self.body.push_str(&messages);
    }

    fn node(&mut self, d: &Diagram, scene: &Scene, i: usize) {
        let node = &d.nodes[i];
        let b = scene.actual[i];
        let base = scene.automatic[i];
        let caption = &scene.labels[i];
        let label = &caption.title;
        let (l, r, t, bottom) = scene.limits(d, i);
        let Bounds { x, y, rx, ry } = b;
        self.include(x, y, rx, ry);
        let (w, h) = (rx * 2, ry * 2);
        let name = node
            .label
            .split('\n')
            .map(xml)
            .collect::<Vec<_>>()
            .join("&#10;");
        if self.activity && node.pos.is_none() {
            // The named start/end steps remain editable actions. The
            // initial and final control nodes are separate from their text.
            let tip = match node.kind.as_str() {
                "start" => Some((y - ry - 36, true)),
                "end" if !scene.links.iter().any(|&(from, _, _)| from == i) => {
                    Some((y + ry + 36, false))
                }
                _ => None,
            };
            if let Some((cy, initial)) = tip {
                self.include(x, cy, 12, 12);
                let (y1, y2) = if initial {
                    (cy + 9, y - ry)
                } else {
                    (y + ry, cy - 12)
                };
                write!(self.body,r##"<g class="activity-terminal"><line x1="{x}" y1="{y1}" x2="{x}" y2="{y2}" stroke="#687f93" stroke-width="1.8" marker-end="url(#flow-open)"/>"##).unwrap();
                if !initial {
                    write!(self.body,r##"<circle cx="{x}" cy="{cy}" r="12" stroke="#263e59" stroke-width="2" fill="none"/>"##).unwrap();
                }
                let radius = if initial { 9 } else { 7 };
                write!(
                    self.body,
                    r##"<circle cx="{x}" cy="{cy}" r="{radius}" fill="#263e59"/></g>"##
                )
                .unwrap();
            }
        }
        let out = &mut self.body;
        let (box_x, box_y) = (x - rx, y - ry);
        let shadow = if node
            .properties
            .get("ink.shadow")
            .is_some_and(|v| v == "true")
        {
            " filter=\"url(#flow-shadow)\""
        } else {
            ""
        };
        write!(out, r#"<g data-flow-box="{box_x} {box_y} {w} {h}" data-flow-label="{name}" data-id="{}" data-x="{x}" data-y="{y}" data-base-x="{}" data-base-y="{}" data-rx="{rx}" data-ry="{ry}" data-min-x="{l}" data-max-x="{r}" data-min-y="{t}" data-max-y="{bottom}" data-kind="{}" data-shape="{}"{shadow} transform="translate({x} {y})" role="group" aria-label="{name}"><title>{name}</title>"#,
               xml(&node.id),base.x,base.y,xml(&node.kind),xml(node.shape.as_deref().unwrap_or(""))).unwrap();
        let iso = self.iso.is_some();
        let b = if iso {
            let edge = iso::lift(node) / 2;
            Bounds {
                rx: rx - edge,
                ry: ry - edge,
                ..b
            }
        } else {
            b
        };
        let Bounds { rx, ry, .. } = b;
        let (w, h) = (rx * 2, ry * 2);
        if matches!(d.kind, Kind::Timeline | Kind::Waterfall) {
            timed::draw(out, d, node, b, caption);
            out.push_str("</g>");
            return;
        }
        if uml::draw(out, node, b, caption) {
            out.push_str("</g>");
            return;
        }
        if let Some(shape) = mermaid::shape(d.kind, node) {
            mermaid::draw(out, shape, b, label);
            out.push_str("</g>");
            return;
        }
        if let Some(name) = node.icon() {
            style::card(out, node, b, caption, name, iso);
            out.push_str("</g>");
            return;
        }
        if (!matches!(
            d.kind,
            Kind::Flow | Kind::Swimlane | Kind::Sequence | Kind::Mindmap | Kind::Tree
        ) && !(d.kind == Kind::Lifecycle && node.kind == "decision"))
            || !caption.details.is_empty()
            || matches!(
                node.kind.as_str(),
                "io" | "document" | "database" | "subprocess" | "process"
            )
        {
            style::shape(out, d.kind, node, b, caption, iso);
            out.push_str("</g>");
            return;
        }
        let mut offset = 0;
        let mut text = "#263e59";
        if node.kind == "decision"
            && node
                .properties
                .get("ink.condition")
                .is_some_and(|v| v == "diamond")
        {
            out.push_str(r##"<path d="M0 -17L18 0 0 17 -18 0Z" fill="#fff6df" stroke="#d7972f" stroke-width="2"/>"##);
            offset = 26 + label.w / 2;
            text = "#805218";
        } else if node.kind == "decision"
            && node
                .properties
                .get("ink.condition")
                .is_some_and(|v| v == "inside")
        {
            let a = rx - 16;
            write!(out,r##"<path d="M-{a} -{ry}H{a}L{rx} 0L{a} {ry}H-{a}L-{rx} 0Z" fill="#fff6df" stroke="#d7972f" stroke-width="2"/>"##).unwrap();
            text = "#805218";
        } else if node.kind == "decision" {
            write!(
                out,
                r##"<path d="M0 -{ry} L{rx} 0 0 {ry} -{rx} 0 Z" fill="#fff6df" stroke="#d7972f" stroke-width="2" stroke-linejoin="round"/>"##
            ).unwrap();
            text = "#805218";
        } else {
            let (fill, stroke, radius, icon) = match node.kind.as_str() {
                "start" => ("#ddf6f0", "#159581", ry, "M-4 -7 L7 0 -4 7 Z"),
                "end" => ("#087f72", "#087f72", ry, "M-7 0 L-2 5 7 -5"),
                "task" => ("#ffffff", "#91a9bd", 11, "M-6 -5 H6 M-6 0 H6 M-6 5 H2"),
                "root" => ("#087f72", "#087f72", 12, ""),
                "actor" => ("#def5ef", "#279b89", 10, ""),
                _ => ("#ffffff", "#8fbdb8", 10, ""),
            };
            let radius = if self.activity { 12 } else { radius };
            let radius = style::metric(node, "ink.corner").unwrap_or(radius);
            if matches!(node.kind.as_str(), "end" | "root") {
                text = "#ffffff";
            }
            if matches!(node.kind.as_str(), "start" | "actor") {
                text = "#075f57";
            }
            write!(
                out,
                r#"<rect x="-{rx}" y="-{ry}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" stroke="{stroke}" stroke-width="1.7"/>"#
            ).unwrap();
            if !self.activity && !icon.is_empty() {
                offset = 12;
                let stroke = if node.kind == "end" {
                    "white"
                } else {
                    "#087f72"
                };
                let fill = if node.kind == "start" { stroke } else { "none" };
                write!(
                    out,
                    r#"<path transform="translate({} 0)" d="{icon}" fill="{fill}" stroke="{stroke}" stroke-linecap="round" stroke-linejoin="round" stroke-width="2"/>"#,
                    -label.w / 2 - 9
                ).unwrap();
            }
        }
        if let Some(outputs) = crate::review::output_ports(d, node) {
            label.draw(out, offset, -9, 16, text);
            let y = label.h / 2 + 5;
            let note = xml(&outputs.summary);
            write!(out, r##"<text data-flow-output="{note}" x="{offset}" y="{y}" font-size="12" fill="#805218">{note}</text>"##).unwrap();
        } else {
            label.draw(out, offset, 0, 16, text);
        }
        out.push_str("</g>");
    }
}

fn coordinates(b: &Bounds) -> (i32, i32, i32, i32) {
    (b.x, b.y, b.rx, b.ry)
}

pub(crate) fn activity_routes(d: &Diagram) -> (Vec<Vec<(i32, i32)>>, bool) {
    if !activity::enabled(d) {
        return (vec![], false);
    }
    let scene = Scene::new(d);
    let dense = scene.returns.is_some();
    if d.nodes.iter().any(|n| n.pos.is_some()) && !dense {
        return (vec![], false);
    }
    let mut canvas = Canvas {
        routes: Some(vec![vec![]; d.edges.len()]),
        ..Canvas::default()
    };
    canvas.flow(d, &scene, false, true);
    (canvas.routes.unwrap(), dense)
}

pub(crate) fn geometry(d: &Diagram) -> Vec<(i32, i32, i32, i32)> {
    Scene::new(d).actual.iter().map(coordinates).collect()
}

pub(crate) fn group_geometry(d: &Diagram) -> Vec<(i32, i32, i32, i32)> {
    Scene::new(d)
        .panels
        .iter()
        .map(|p| coordinates(&p.bounds))
        .collect()
}

pub fn render(d: &Diagram) -> String {
    render_preview(d, true)
}

pub(super) fn render_preview(d: &Diagram, refine: bool) -> String {
    if let Some(view) = &d.view {
        return view.svg().to_owned();
    }
    draw(d, None, &[], true, refine, d.isometric)
}

/// The quality checks read routes and labels on the plane they are laid out on.
pub(crate) fn flat(d: &Diagram) -> String {
    draw(d, None, &[], true, true, false)
}

/// Shapes that carry meaning of their own and cannot become an illustration.
pub(crate) fn symbol(kind: Kind, n: &Node) -> bool {
    scene::diamond(kind, n) || scene::event(kind, n)
}

pub(crate) fn block_grid(
    d: &Diagram,
    positions: &[(i32, i32, i32, i32)],
    width: i32,
    height: i32,
) -> String {
    let mut scene = Scene::new(d);
    let mut canvas = Canvas::default();
    canvas.include(width / 2, height / 2, (width + 1) / 2, (height + 1) / 2);
    for (b, &(x, y, rx, ry)) in scene.actual.iter_mut().zip(positions) {
        *b = Bounds { x, y, rx, ry };
    }
    scene.automatic.clone_from(&scene.actual);
    for group in [true, false] {
        if !group {
            canvas.flow(d, &scene, false, false);
        }
        for (i, n) in d.nodes.iter().enumerate() {
            if group != (uml::mark(n) == Some("grid-group")) {
                continue;
            }
            let start = canvas.body.len();
            canvas.node(d, &scene, i);
            if let Some(colors) = n.palette() {
                let shape = style::outline(canvas.body.split_off(start), n);
                style::paint(&mut canvas.body, &shape, colors);
            }
        }
    }
    let (l, t, r, b) = canvas.extent.unwrap_or_default();
    style::finish(
        d,
        canvas.body,
        l - 24,
        t - 24,
        r - l + 48,
        b - t + 48,
        false,
    )
}

pub(crate) fn annotated(d: &Diagram, title: Option<&str>, notes: &[&str]) -> String {
    draw(d, title, notes, false, true, false)
}

fn draw(
    d: &Diagram,
    title: Option<&str>,
    notes: &[&str],
    native: bool,
    refine: bool,
    isometric: bool,
) -> String {
    let scene = Scene::preview(d, refine);
    let boxes = &scene.actual;
    let links = &scene.links;
    let mut canvas = Canvas {
        iso: isometric.then_some([f64::MAX, f64::MAX, f64::MIN, f64::MIN]),
        ..Canvas::default()
    };
    for panel in &scene.panels {
        let Bounds { x, y, rx, ry } = panel.bounds;
        canvas.include(x, y, rx, ry);
        style::panel(&mut canvas.body, panel);
    }
    containers::draw(&mut canvas, d, &scene);
    annotations::leaders(&mut canvas, d, boxes);
    match d.kind {
        Kind::Sequence => canvas.sequence(d, links, boxes),
        Kind::Timeline | Kind::Waterfall => timed::axis(&mut canvas, d, &scene),
        Kind::Tree | Kind::Mindmap => {
            for &(i, j, _) in links {
                let edge = links::tree_style(&d.nodes[i]);
                let (a, b) = (boxes[i], boxes[j]);
                if !scene.right {
                    let side = if d.kind == Kind::Tree && d.direction == "up" {
                        -1
                    } else {
                        1
                    };
                    let (x, y, tx, ty) = (a.x, a.y + side * a.ry, b.x, b.y - side * b.ry);
                    let middle = (y + ty) / 2;
                    write!(
                        canvas.body,
                        r##"<path d="M{x} {y}V{middle}H{tx}V{ty}" {edge} fill="none"/>"##
                    )
                    .unwrap();
                    continue;
                }
                let side = (b.x - a.x).signum();
                let (x, y, tx, ty) = (a.x + side * a.rx, a.y, b.x - side * b.rx, b.y);
                let mid = (x + tx) / 2;
                write!(
                    canvas.body,
                    r##"<path d="M{x} {y} C{mid} {y} {mid} {ty} {tx} {ty}" {edge} fill="none"/>"##
                )
                .unwrap();
            }
        }
        _ => canvas.flow(d, &scene, scene.right, native),
    }
    let mut order: Vec<_> = (0..d.nodes.len()).collect();
    if isometric {
        // Far to near: an illustration may only cover what stands behind it.
        order.sort_by_key(|&i| boxes[i].x + boxes[i].y);
    }
    for i in order {
        if d.nodes[i].properties.contains_key("uml.hidden")
            || d.nodes[i].properties.contains_key("uml.container")
        {
            continue;
        }
        let start = canvas.body.len();
        canvas.node(d, &scene, i);
        if let Some(colors) = d.nodes[i].palette() {
            let node = canvas.body.split_off(start);
            let node = style::outline(node, &d.nodes[i]);
            style::paint(&mut canvas.body, &node, colors);
        }
        if isometric {
            let node = canvas.body.split_off(start);
            iso::raise(&mut canvas.body, &node, iso::lift(&d.nodes[i]));
        }
    }
    if let Some([l, t, r, b]) = canvas.iso {
        let body = format!(
            r#"<g data-flow-plane="" transform="{}">{}</g>"#,
            iso::PLANE,
            canvas.body
        );
        // Illustrations rise above the far corner of their slab.
        let sky = if d.nodes.iter().any(|n| n.icon().is_some()) {
            60.
        } else {
            24.
        };
        let (x, y) = (l.floor() as i32 - 24, (t - sky).floor() as i32);
        let (w, h) = (r.ceil() as i32 + 24 - x, b.ceil() as i32 + 24 - y);
        return style::finish(d, body, x, y, w, h, native);
    }
    let (l, t, r, b) = canvas.extent.unwrap_or_default();
    let center = (l + r) / 2;
    if let Some(title) = title {
        let mut label = Label::new(title, 660);
        let mut center = center;
        let mut color = "#1c3e5c";
        if let Some(n) = d.nodes.first() {
            label = label.styled(n, "title.");
            center = match n.properties.get("ink.title.align").map(String::as_str) {
                Some("left") => l + label.w / 2,
                Some("right") => r - label.w / 2,
                _ => center,
            };
            if let Some(v) = n
                .properties
                .get("ink.title.text")
                .filter(|v| crate::is_color(v))
            {
                color = v;
            }
        }
        let y = t - 24 - label.h / 2;
        canvas.include(center, y, label.w / 2 + 12, label.h / 2 + 6);
        write!(
            canvas.body,
            r#"<g data-flow-box="{} {} {} {}" data-flow-label="{}">"#,
            center - label.w / 2,
            y - label.h / 2,
            label.w,
            label.h,
            xml(title)
        )
        .unwrap();
        label.draw(&mut canvas.body, center, y, 17, color);
        canvas.body.push_str("</g>");
    }
    let mut y = b + 22;
    for &text in notes {
        let note = Label::new(text, 510);
        let (w, h) = (note.w + 32, note.h + 16);
        let x = center - w / 2;
        canvas.include(center, y + h / 2, w / 2, h / 2);
        write!(canvas.body, r##"<g class="note" data-flow-box="{x} {y} {w} {h}" data-flow-label="{}"><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="#fff7db" stroke="#d7b960"/>"##, xml(text)).unwrap();
        note.draw(&mut canvas.body, center, y + h / 2, 14, "#594616");
        canvas.body.push_str("</g>");
        y += h + 6;
    }
    let (l, t, r, b) = canvas.extent.unwrap_or_default();
    let (x, y, w, h) = (l - 24, t - 24, r - l + 48, b - t + 48);
    style::finish(d, canvas.body, x, y, w, h, native)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn reverses_progression_and_reduces_crossings() {
        for dir in ["up", "left", "down", "right"] {
            let d=parse(&format!("flow \"배치\" {{\n direction {dir}\n task a \"A\"\n task b \"B\"\n task c \"C\"\n task d \"D\"\n a -> d\n b -> c\n}}")).unwrap();
            let scene = Scene::new(&d);
            let [a, b, c, dest] = scene.actual.as_slice() else {
                panic!()
            };
            if scene.right {
                assert_eq!(a.x > dest.x, dir == "left");
                assert_eq!(a.y < b.y, dest.y < c.y);
            } else {
                assert_eq!(a.y > dest.y, dir == "up");
                assert_eq!(a.x < b.x, dest.x < c.x);
            }
            assert_eq!(render(&d), render(&d));
        }
    }
    #[test]
    fn manual_position_does_not_change_drag_bounds_or_neighboring_lanes() {
        let mut d = parse(include_str!("../examples/presets/swimlane.flow")).unwrap();
        let original = geometry(&d);
        let bands = group_geometry(&d);
        assert!(bands.windows(2).all(|w| w[0].1 + w[0].3 < w[1].1 - w[1].3));
        d.nodes[0].pos = Some((-400, 700));
        let s = Scene::new(&d);
        assert_eq!(coordinates(&s.automatic[0]), original[0]);
        assert_eq!(s.actual[0].x, -400);
        assert_eq!(group_geometry(&d), bands);
        let (l, r, t, b) = s.limits(&d, 0);
        let (x, y, rx, ry) = original[0];
        assert!(l <= x && x <= r && t <= y && y <= b);
        assert!(l >= x - 80 && r <= x + 80 && t >= y - 50 && b <= y + 50);
        let (cx, cy, w, h) = bands[0];
        assert!(l - rx > cx - w && r + rx < cx + w && t - ry > cy - h && b + ry < cy + h);
        let svg = render(&d);
        assert!(svg.contains(&format!(
            r#"data-x="-400" data-y="700" data-base-x="{x}" data-base-y="{y}""#
        )));
    }

    #[test]
    fn themes_preserve_user_text_and_fields_are_escaped() {
        let d=parse("erd \"#ffffff\" {\n theme dark\n table a \"#ffffff\"\n field a \"<data>&\"\n table b \"B\"\n a -> b as one_to_many\n}").unwrap();
        let svg = render(&d);
        assert!(svg.contains(r##"aria-label="#ffffff""##));
        assert!(svg.contains("&lt;data&gt;&amp;"));
        assert!(svg.contains("url(#flow-many)") && svg.contains("url(#flow-one)"));
    }

    #[test]
    fn sequence_drag_keeps_the_participant_on_its_row() {
        let d = parse(include_str!("../examples/sequence.flow")).unwrap();
        let scene = Scene::new(&d);
        let (left, right, top, bottom) = scene.limits(&d, 0);
        assert_eq!(top, bottom);
        assert_eq!(right - left, 160);
        assert!(style::edge("composition").starts_with("marker-start"));
    }

    #[test]
    fn cyclic_flow_can_start_without_an_entry_and_route_to_itself() {
        let d = parse("flow \"반복\" {\n direction right\n task a \"한 단계\"\n task b \"두 단계\"\n a->b->a->a\n}").unwrap();
        let mut boxes = vec![
            Bounds {
                rx: 24,
                ry: 80,
                ..Bounds::default()
            };
            2
        ];
        layout(
            &d,
            &[(0, 1, ""), (1, 0, ""), (0, 0, "")],
            &mut boxes,
            true,
            true,
        );
        assert!(boxes[0].x + boxes[0].rx < boxes[1].x - boxes[1].rx);
        assert_eq!(render(&d).matches("marker-end=").count(), 3);
    }

    #[test]
    fn long_map_parents_have_room_even_with_one_small_child() {
        let d = parse("mindmap \"시스템\" {\n \"설계\" {\n \"A\"\n }\n \"구현\" {\n \"B\"\n }\n}")
            .unwrap();
        let mut boxes = vec![
            Bounds {
                rx: 23,
                ry: 60,
                ..Bounds::default()
            };
            5
        ];
        boxes[1].rx = 120;
        layout(
            &d,
            &[(0, 1, ""), (1, 2, ""), (0, 3, ""), (3, 4, "")],
            &mut boxes,
            true,
            true,
        );
        assert!(boxes[1].y + boxes[1].ry < boxes[3].y - boxes[3].ry);
        assert_eq!(boxes[1].y, boxes[2].y);
    }

    #[test]
    fn sequence_self_message_respects_drag_and_escapes_markup() {
        let d = parse("sequence \"메시지\" {\n actor a \"시스템\"\n a -> a \"<send/>\"\n position a -50 72\n}").unwrap();
        let svg = render(&d);
        assert!(svg.contains("translate(-50 72)"));
        assert!(svg.contains("&lt;send/&gt;"));
        assert!(svg.contains("marker-end="));
    }
}
