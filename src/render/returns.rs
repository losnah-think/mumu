//! On-page references for dense review chains. An edge still has exactly
//! one path, one guard and one real destination in the source graph.
use super::*;

type Link<'a> = (usize, usize, &'a str);

#[derive(Clone, Copy, PartialEq)]
enum Exit {
    Down,
    Right,
    Left,
}

#[derive(Clone, Copy)]
pub(crate) struct ReturnPort {
    pub x: i32,
    pub y: i32,
    pub rx: i32,
    pub ry: i32,
    pub number: usize,
    pub badge_dy: i32,
    exit: Exit,
}

struct Row {
    main: usize,
    side: Vec<usize>,
    jumps: Vec<(usize, Exit)>,
}

pub(super) struct Plan {
    rows: Vec<Row>,
    // Node index -> destination number. All incoming returns share a
    // destination badge, even if two nodes have identical display text.
    numbers: Vec<Option<usize>>,
}

impl Plan {
    pub(super) fn new(d: &Diagram, links: &[Link]) -> Option<Self> {
        // Four or fewer simultaneous returns fit on ordinary action ports.
        if !activity::enabled(d) || d.nodes.iter().filter(|n| n.kind == "decision").count() < 5 {
            return None;
        }
        let n = d.nodes.len();
        let mut outgoing = vec![vec![]; n];
        let mut incoming = vec![0; n];
        for (edge, &(i, j, _)) in links.iter().enumerate() {
            outgoing[i].push(edge);
            incoming[j] += 1;
        }
        for (i, edges) in outgoing.iter_mut().enumerate() {
            if edges.len() > 3 || (edges.len() > 1 && d.nodes[i].kind != "decision") {
                return None;
            }
            edges.sort_by_key(|&k| activity::priority(links[k].2));
            // Approval down, rejection right, optional hold on the left.
            if edges.len() == 3 && activity::priority(links[edges[2]].2) > 0 {
                edges.swap(1, 2);
            }
        }

        // Reserve the approval spine first. The side of each row holds
        // its correction steps up to (but excluding) the first shared step.
        let mut seen = vec![false; n];
        let mut rows = Vec::new();
        let start = d
            .nodes
            .iter()
            .position(|node| node.kind == "start")
            .or_else(|| incoming.iter().position(|&k| k == 0))?;
        for root in std::iter::once(start)
            .chain((0..n).filter(|&i| incoming[i] > 1))
            .chain(0..n)
        {
            if seen[root] {
                continue;
            }
            let base = rows.len();
            let mut current = root;
            loop {
                seen[current] = true;
                rows.push(Row {
                    main: current,
                    side: vec![],
                    jumps: vec![],
                });
                let Some(&edge) = outgoing[current].first() else {
                    break;
                };
                let to = links[edge].1;
                if seen[to] {
                    let exit = if d.nodes[current].kind == "decision" {
                        Exit::Down
                    } else {
                        Exit::Right
                    };
                    rows.last_mut()?.jumps.push((edge, exit));
                    break;
                }
                current = to;
            }
            for row in &mut rows[base..] {
                if let Some(&edge) = outgoing[row.main].get(2) {
                    row.jumps.push((edge, Exit::Left));
                }
                let Some(mut edge) = outgoing[row.main].get(1).copied() else {
                    continue;
                };
                loop {
                    let to = links[edge].1;
                    if seen[to] || incoming[to] > 1 || outgoing[to].len() > 1 {
                        row.jumps.push((edge, Exit::Right));
                        break;
                    }
                    seen[to] = true;
                    row.side.push(to);
                    let Some(&next) = outgoing[to].first() else {
                        break;
                    };
                    edge = next;
                }
            }
        }
        if rows.iter().map(|r| r.jumps.len()).sum::<usize>() < 5 {
            return None;
        }
        let mut numbers = vec![None; n];
        for &(edge, _) in rows.iter().flat_map(|r| &r.jumps) {
            numbers[links[edge].1] = Some(0)
        }
        let mut code = 0;
        for row in &rows {
            for &i in std::iter::once(&row.main).chain(&row.side) {
                if let Some(slot) = &mut numbers[i] {
                    code += 1;
                    *slot = code;
                }
            }
        }
        Some(Self { rows, numbers })
    }

    fn column(&self, d: &Diagram, links: &[Link], boxes: &[Bounds]) -> i32 {
        let main = self
            .rows
            .iter()
            .map(|row| boxes[row.main].rx)
            .max()
            .unwrap_or(0);
        let side = self
            .rows
            .iter()
            .flat_map(|row| row.side.iter())
            .map(|&i| boxes[i].rx)
            .max()
            .unwrap_or(96);
        let guard_space = links
            .iter()
            .filter(|&&(i, _, _)| d.nodes[i].kind == "decision")
            .map(|&(i, _, s)| Label::new(&guard(s), 160).styled(&d.nodes[i], "arrow.").w + 46)
            .max()
            .unwrap_or(0);
        main + (side + style::gap(d, "ink.nodeGap", 70))
            .max(guard_space)
            .max(174)
    }

    pub(super) fn place(&self, d: &Diagram, links: &[Link], boxes: &mut [Bounds], spacing: &[i32]) {
        let column = self.column(d, links, boxes);
        let mut y = 0;
        for row in &self.rows {
            let i = row.main;
            let b = &mut boxes[i];
            b.x = 0;
            b.y = y + b.ry;
            let top = b.y + b.ry;
            let mut advance = top + spacing[i].max(38);
            if d.nodes[i].kind == "end" {
                advance = advance.max(top + 90);
            }
            let mut offset = top + 22;
            for &j in &row.side {
                let node = &mut boxes[j];
                node.x = column;
                node.y = offset + node.ry;
                offset += 2 * node.ry + spacing[j].max(38);
                if d.nodes[j].kind == "end" {
                    offset += 44;
                }
            }
            // Reserve room for taller multiline destination captions.
            for &(k, exit) in &row.jumps {
                let (from, to, text) = links[k];
                let h = caption(&d.nodes[to]).h / 2 + 12;
                let bottom = if d.nodes[from].kind == "decision" {
                    top + exit.drop(&d.nodes[from], text) + 2 * h
                } else {
                    boxes[from].y + h
                };
                advance = advance.max(bottom + 24);
            }
            y = advance.max(offset - 14);
        }
    }

    fn ports(&self, d: &Diagram, links: &[Link], boxes: &[Bounds]) -> Vec<Option<ReturnPort>> {
        let column = self.column(d, links, boxes);
        let right = self
            .rows
            .iter()
            .flat_map(|r| r.side.iter())
            .map(|&i| boxes[i].x + boxes[i].rx)
            .max()
            .unwrap_or(column + 90);
        let mut result = vec![None; links.len()];
        let mut badge_dy = vec![0; d.nodes.len()];
        for row in &self.rows {
            if row.jumps.iter().any(|&(_, exit)| exit == Exit::Left) {
                // Keep the destination number clear of the third guard.
                badge_dy[row.main] = -boxes[row.main].ry;
            }
        }
        for &(k, exit) in self.rows.iter().flat_map(|r| &r.jumps) {
            let (i, j, text) = links[k];
            let caption = caption(&d.nodes[j]);
            let rx = (caption.w / 2 + 44).max(102);
            let ry = caption.h / 2 + 12;
            let a = boxes[i];
            let (x, y) = if d.nodes[i].kind == "decision" {
                let x = match exit {
                    Exit::Down => a.x,
                    Exit::Left => (-column - 90).min(a.x - a.rx - 200),
                    Exit::Right => column.max(a.x + a.rx + 100),
                };
                (x, a.y + a.ry + exit.drop(&d.nodes[i], text) + ry)
            } else {
                let gap = Label::new(text, 102).styled(&d.nodes[i], "arrow.").w + 54;
                (right.max(a.x + a.rx) + gap + rx, a.y)
            };
            result[k] = Some(ReturnPort {
                x,
                y,
                rx,
                ry,
                number: self.numbers[j].unwrap(),
                badge_dy: badge_dy[j],
                exit,
            });
        }
        result
    }
}

impl Exit {
    fn drop(self, node: &Node, text: &str) -> i32 {
        if self == Exit::Down {
            Label::new(&guard(text), 160).styled(node, "arrow.").h + 34
        } else {
            22
        }
    }
}

fn caption(node: &Node) -> Label {
    Label::new(&node.label, 210)
}

pub(super) fn ports(d: &Diagram, links: &[Link], boxes: &[Bounds]) -> Vec<Option<ReturnPort>> {
    Plan::new(d, links).map_or_else(Vec::new, |plan| plan.ports(d, links, boxes))
}

impl ReturnPort {
    pub(super) fn route(&self, a: Bounds, decision: bool) -> (Vec<(i32, i32)>, (i32, i32)) {
        let (x, y) = (self.x, self.y - self.ry);
        if self.exit == Exit::Down {
            let start = a.y + a.ry;
            return (vec![(x, start), (x, y)], (x, (start + y) / 2));
        }
        let from = if self.exit == Exit::Left {
            a.x - a.rx
        } else {
            a.x + a.rx
        };
        if decision {
            (vec![(from, a.y), (x, a.y), (x, y)], ((from + x) / 2, a.y))
        } else {
            let to = x - self.rx;
            (vec![(from, a.y), (to, a.y)], ((from + to) / 2, a.y))
        }
    }

    pub(super) fn draw(
        &self,
        canvas: &mut Canvas,
        edge: usize,
        node: &Node,
        target: Bounds,
        first: bool,
    ) {
        let Self {
            x,
            y,
            rx,
            ry,
            number,
            ..
        } = *self;
        let id = xml(&node.id);
        let title = xml(&node.label);
        if first {
            let (tx, ty) = (target.x - target.rx - 42, target.y + self.badge_dy);
            canvas.include(tx, ty, 19, 19);
            write!(canvas.body,r##"<g data-return-target="{id}" data-return-number="{number:02}" data-return-box="{} {} 38 38" transform="translate({tx} {ty})"><title>{number:02} · {title}</title><circle r="18" fill="#144997"/><text y="5" font-size="14" fill="#FFFFFF">{number:02}</text></g>"##,tx-19,ty-19).unwrap();
        }
        let (l, t, w, h) = (x - rx, y - ry, 2 * rx, 2 * ry);
        canvas.include(x, y, rx, ry);
        write!(canvas.body,r##"<g data-flow-return="{id}" data-return-number="{number:02}" data-return-edge="{edge}" data-return-box="{l} {t} {w} {h}" transform="translate({x} {y})" aria-label="{number:02} · {title}"><title>{number:02} · {title}</title><rect x="-{rx}" y="-{ry}" width="{w}" height="{h}" rx="20" fill="#EDF5FF" stroke="#84A8E0" stroke-width="1.5"/><g transform="translate({} 0)"><circle r="16" fill="#144997"/><text y="5" font-size="13" fill="#FFFFFF">{number:02}</text></g><path d="M{} -5v6q0 4-4 4h-9m5 -5-5 5 5 5" fill="none" stroke="#144997" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>"##,22-rx,rx-13).unwrap();
        caption(node).draw(&mut canvas.body, 4, 0, 15, "#144997");
        canvas.body.push_str("</g>");
    }
}
