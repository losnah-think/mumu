use super::*;

pub(super) struct Scene<'a> {
    pub labels: Vec<Caption>,
    pub links: Vec<(usize, usize, &'a str)>,
    pub automatic: Vec<Bounds>,
    pub actual: Vec<Bounds>,
    pub panels: Vec<Panel>,
    pub right: bool,
    pub returns: Option<returns::Routing>,
}

pub(super) struct Caption {
    pub title: Label,
    pub details: Vec<Label>,
    pub sub: String,
}

impl Caption {
    fn new(d: &Diagram, n: &Node) -> Self {
        let mut details: Vec<_> = n
            .details
            .iter()
            .map(|s| Label::new(s, 248).styled(n, "detail."))
            .collect();
        if let Some(owner) = &n.owner {
            details.push(Label::new(&format!("담당 · {owner}"), 248));
        }
        let sub = match d.kind {
            Kind::Flow
            | Kind::Swimlane
            | Kind::Mindmap
            | Kind::Sequence
            | Kind::Tree
            | Kind::Timeline
            | Kind::Waterfall => String::new(),
            Kind::Lifecycle if n.kind == "decision" => String::new(),
            Kind::Class if n.kind == "class" => String::new(),
            Kind::Bpmn
                if matches!(
                    n.kind.as_str(),
                    "start"
                        | "end"
                        | "gateway"
                        | "event"
                        | "parallel"
                        | "inclusive"
                        | "complex"
                        | "timer"
                        | "message"
                ) =>
            {
                String::new()
            }
            Kind::Sysml | Kind::Class => format!("«{}»", n.kind),
            _ => n.kind.to_ascii_uppercase(),
        };
        let sub = n
            .properties
            .get("uml.stereotype")
            .map_or(sub, |s| format!("«{s}»"));
        let name = if uml::mark(n).is_some() || mermaid::shape(d.kind, n).is_some() {
            n.label
                .replace("\\n", "\n")
                .replace("<br/>", "\n")
                .replace("<br>", "\n")
        } else {
            n.label.clone()
        };
        let name = if uml::mark(n).is_some() && n.properties.contains_key("uml.stereotype") {
            format!("{sub}\n{name}")
        } else {
            name
        };
        Self {
            title: Label::new(
                &name,
                style::metric(n, "ink.maxwidth").unwrap_or(if diamond(d.kind, n) {
                    136
                } else {
                    200
                }),
            )
            .styled(n, ""),
            details,
            sub,
        }
    }

    fn size(&self, kind: Kind, n: &Node) -> Bounds {
        if let Some(size) = uml::bounds(n, self) {
            return size;
        }
        if let Some(shape) = mermaid::shape(kind, n) {
            return mermaid::bounds(shape, &self.title);
        }
        let mut b = Bounds::new(n, &self.title);
        // An illustration replaces the glyph that some kinds reserve space for.
        let icon = n.icon().is_some();
        if diamond(kind, n) {
            b.rx = (self.title.w + 22).max(91);
            b.ry = self.title.h + 21;
        } else if icon {
            b.ry += iso::ICON / 2;
        } else if matches!(
            n.kind.as_str(),
            "database" | "storage" | "nas" | "cache" | "document" | "data"
        ) {
            b.ry += 12;
        }
        if !self.sub.is_empty() {
            b.ry += 11;
            b.rx = b.rx.max(self.sub.len() as i32 * 4 + 20);
        }
        if !self.details.is_empty() || matches!(kind, Kind::Erd | Kind::Class | Kind::Sysml) {
            b.rx =
                b.rx.max(94)
                    .max(self.details.iter().map(|l| l.w / 2 + 16).max().unwrap_or(0));
            b.ry += (self.details.iter().map(|l| l.h + 7).sum::<i32>() + 8) / 2;
        }
        if event(kind, n) {
            b.ry += 22;
        }
        if !icon && (kind == Kind::Network || n.kind == "person") {
            b.ry += 14;
        }
        b
    }
}

pub(crate) fn event(k: Kind, n: &Node) -> bool {
    k == Kind::Bpmn
        && matches!(
            n.kind.as_str(),
            "start" | "end" | "event" | "timer" | "message"
        )
        && n.owner.is_none()
        && n.details.is_empty()
}

pub(crate) fn diamond(k: Kind, n: &Node) -> bool {
    n.kind == "decision"
        || (k == Kind::Bpmn
            && matches!(
                n.kind.as_str(),
                "gateway" | "parallel" | "inclusive" | "complex"
            ))
}

pub(super) struct Panel {
    pub bounds: Bounds,
    pub label: Label,
    pub lane: bool,
}

impl<'a> Scene<'a> {
    pub fn new(d: &'a Diagram) -> Self {
        Self::preview(d, true)
    }

    pub(super) fn preview(d: &'a Diagram, refine: bool) -> Self {
        let index = |id: &str| d.nodes.iter().position(|n| n.id == id);
        let links: Vec<_> = d
            .edges
            .iter()
            .filter_map(|e| Some((index(&e.from)?, index(&e.to)?, e.label.as_str())))
            .collect();
        let wbs = d
            .nodes
            .first()
            .is_some_and(|n| n.properties.contains_key("tree.wbs"));
        let right = d.kind == Kind::Mindmap && !wbs
            || (d.kind != Kind::Sequence && matches!(d.direction.as_str(), "right" | "left"));
        let labels: Vec<_> = d.nodes.iter().map(|n| Caption::new(d, n)).collect();
        let mut automatic: Vec<_> = d
            .nodes
            .iter()
            .zip(&labels)
            .map(|(n, l)| {
                let mut b = l.size(d.kind, n);
                if let Some(w) = style::metric(n, "ink.minwidth") {
                    b.rx = b.rx.max((w + 1) / 2);
                }
                if let Some(p) = style::metric(n, "ink.padding") {
                    b.rx = b.rx.max(l.title.w / 2 + p);
                    b.ry = b.ry.max(l.title.h / 2 + p);
                }
                b.oriented(right)
            })
            .collect();
        if matches!(d.kind, Kind::Timeline | Kind::Waterfall) {
            let panels = timed::layout(d, &labels, &mut automatic);
            return Self {
                labels,
                links,
                actual: automatic.clone(),
                automatic,
                panels,
                right,
                returns: None,
            };
        }
        let returns = layout(d, &links, &mut automatic, right, refine);
        if matches!(d.direction.as_str(), "left" | "up") {
            let end = automatic
                .iter()
                .map(|b| if right { b.x + b.rx } else { b.y + b.ry })
                .max()
                .unwrap_or_default();
            for b in &mut automatic {
                if right {
                    b.x = end - b.x
                } else {
                    b.y = end - b.y
                }
            }
        }
        if d.kind == Kind::Mindmap
            && right
            && let Some(root) = automatic.first().copied()
        {
            for (n, b) in d.nodes.iter().zip(&mut automatic) {
                if n.properties.contains_key("tree.left") {
                    b.x = 2 * root.x - b.x;
                }
            }
        }
        let panels = if d.kind == Kind::Dataflow && d.groups.iter().any(|g| g.kind == "stage") {
            stages(d, &mut automatic)
        } else if d.groups.is_empty() || containers::place(d, &mut automatic, right) {
            vec![]
        } else {
            bands(d, &mut automatic, right)
        };
        annotations::place(d, &mut automatic);
        let mut actual = automatic.clone();
        for (n, b) in d.nodes.iter().zip(&mut actual) {
            if let Some((x, y)) = n.pos {
                b.x = x;
                b.y = y;
            }
        }
        Self {
            labels,
            links,
            automatic,
            actual,
            panels,
            right,
            returns,
        }
    }

    pub fn limits(&self, d: &Diagram, i: usize) -> (i32, i32, i32, i32) {
        let b = self.automatic[i];
        if matches!(d.kind, Kind::Timeline | Kind::Waterfall) {
            return (b.x, b.x, b.y, b.y);
        }
        let (mut l, mut r, mut t, mut bottom) = (b.x - 80, b.x + 80, b.y - 50, b.y + 50);
        if let Some(p) = d
            .groups
            .iter()
            .position(|g| Some(&g.id) == d.nodes[i].group.as_ref())
            .and_then(|n| self.panels.get(n))
        {
            let a = p.bounds;
            l = l.max(a.x - a.rx + b.rx + 12);
            r = r.min(a.x + a.rx - b.rx - 12);
            t = t.max(a.y - a.ry + b.ry + p.label.h + 30);
            bottom = bottom.min(a.y + a.ry - b.ry - 12);
        }
        if d.kind == Kind::Sequence {
            t = b.y;
            bottom = b.y;
        }
        (l, r, t, bottom)
    }
}

// Partition each rank across lanes, keeping a shared progression axis.
fn bands(d: &Diagram, boxes: &mut [Bounds], right: bool) -> Vec<Panel> {
    for b in boxes.iter_mut() {
        *b = b.oriented(right);
    }
    let end = boxes.iter().map(|b| b.y + b.ry).max().unwrap_or(0);
    let mut cursor = 0;
    let mut panels = Vec::new();
    for group in d.groups.iter().map(Some).chain([None]) {
        let mut ranks = std::collections::BTreeMap::<i32, Vec<usize>>::new();
        for (i, n) in d.nodes.iter().enumerate() {
            if n.group.as_ref() == group.map(|g| &g.id) {
                ranks.entry(boxes[i].y).or_default().push(i);
            }
        }
        let label = Label::new(group.map_or("", |g| &g.label), 210);
        let header = label.h + 20;
        if right {
            cursor += header;
        }
        let size = |rank: &Vec<usize>| rank.iter().map(|&i| boxes[i].rx * 2 + 40).sum::<i32>() - 40;
        let span = ranks.values().map(size).max().unwrap_or(0);
        let half = ((span + 1) / 2 + 52).max(if right { 0 } else { label.w / 2 + 24 });
        let center = cursor + half;
        for row in ranks.values_mut() {
            row.sort_by_key(|&i| boxes[i].x);
            let mut x = center - (row.iter().map(|&i| boxes[i].rx * 2 + 40).sum::<i32>() - 40) / 2;
            for &i in row.iter() {
                let b = &mut boxes[i];
                b.x = x + b.rx;
                x += b.rx * 2 + 40;
            }
        }
        if let Some(g) = group {
            let mut b = Bounds {
                x: center,
                y: end / 2,
                rx: half,
                ry: (end / 2 + 52).max(if right { label.w / 2 + 20 } else { 0 }),
            }
            .oriented(right);
            b.y -= header / 2;
            b.ry += (header + 1) / 2;
            panels.push(Panel {
                bounds: b,
                label,
                lane: g.kind == "lane",
            });
        }
        cursor += half * 2 + 22;
    }
    for b in boxes {
        *b = b.oriented(right);
    }
    panels
}

// A stage is a pipeline column, independent of the graph's topological depth.
fn stages(d: &Diagram, boxes: &mut [Bounds]) -> Vec<Panel> {
    let mut x = 0;
    let mut top = 0;
    let mut height = 0;
    let mut panels = vec![];
    for g in &d.groups {
        let label = Label::new(&g.label, 210);
        let mut column: Vec<_> = boxes
            .iter_mut()
            .zip(&d.nodes)
            .filter_map(|(b, n)| (n.group.as_ref() == Some(&g.id)).then_some(b))
            .collect();
        let half = column
            .iter()
            .map(|b| b.rx)
            .max()
            .unwrap_or(0)
            .max(label.w / 2)
            + 32;
        let mut y = 0;
        for b in &mut column {
            b.x = x + half;
            b.y = y + b.ry;
            y += b.ry * 2 + 64;
        }
        for b in column {
            b.y -= (y - 64) / 2;
        }
        top = top.max(label.h + 20);
        height = height.max(y + 20);
        panels.push(Panel {
            bounds: Bounds {
                x: x + half,
                rx: half,
                ..Bounds::default()
            },
            label,
            lane: true,
        });
        x += 2 * half + 150;
    }
    for p in &mut panels {
        p.bounds.ry = (height + top) / 2;
        p.bounds.y = -top / 2;
    }
    panels
}
