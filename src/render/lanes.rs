//! Orthogonal routing for activity graphs that do not have a single approval
//! spine. Corners and labels occupy space. Through tracks can be crossed only
//! at right angles, with a visible bridge added by the normal SVG renderer.
use super::{Bounds, Diagram, Label, activity, edge_width, guard, returns::Wire};

type Point = (i32, i32);
type Link<'a> = (usize, usize, &'a str);
const STEP: i32 = 24;
const WALL: u8 = 3;
const SPACE: u8 = 4;
const OUTSIDE: u8 = 8;
const CROSS: i32 = 80;
const LABEL_PAD: i32 = 8;

pub(super) fn needed(d: &Diagram, links: &[Link]) -> bool {
    let mut count = vec![0; d.nodes.len()];
    links.iter().any(|&(a, _, _)| {
        count[a] += 1;
        count[a] > if d.nodes[a].kind == "decision" { 2 } else { 1 }
    }) || d.nodes.iter().filter(|n| n.kind == "start").count() > 1
}

// Snap column and row centers together, leaving room for port fans and guards.
fn space(d: &Diagram, links: &[Link], boxes: &mut [Bounds]) {
    let mut deg = vec![0; boxes.len()];
    for &(a, b, _) in links {
        deg[a] += 1;
        deg[b] += 1
    }
    for ((b, n), k) in boxes.iter_mut().zip(&d.nodes).zip(deg) {
        if k >= 3 && n.kind != "decision" {
            b.ry = b.ry.max(STEP + 12)
        }
    }
    for horizontal in [false, true] {
        let mut levels = std::collections::BTreeMap::new();
        for b in boxes.iter() {
            let (p, r) = if horizontal { (b.x, b.rx) } else { (b.y, b.ry) };
            let rad = levels.entry(p).or_insert(0);
            *rad = (*rad).max(r);
        }
        let mut last: Option<(i32, i32, i32)> = None;
        for (&p, r) in &mut levels {
            let min_gap = if horizontal { 144 } else { 104 };
            let pos = last.map_or(0, |(prev, rad, x)| {
                x + ((p - prev).max(*r + rad + min_gap) + STEP - 1) / STEP * STEP
            });
            last = Some((p, *r, pos));
            *r = pos;
        }
        for b in boxes.iter_mut() {
            let p = if horizontal { &mut b.x } else { &mut b.y };
            *p = levels[p];
        }
    }
}

#[derive(Clone, Copy)]
struct Port {
    vertex: Point,
    gate: usize,
    tip: usize,
    axis: usize,
    price: i32,
    badge: Option<Bounds>,
}

struct Grid {
    w: usize,
    cells: Vec<u8>,
    marks: Vec<Bounds>,
    wide: bool,
    cross: i32,
    clearance: i32,
}
const PAD: i32 = 32;

// Integer A* scores increase in small steps. Reuse the buckets between
// edges, and resolve ties explicitly so bucket order cannot change a wire.
#[derive(Default)]
struct Queue {
    bins: Vec<Vec<(i32, usize)>>,
    head: usize,
    goals: Vec<usize>,
}
impl Queue {
    fn clear(&mut self) {
        for b in &mut self.bins[self.head..] {
            b.clear();
        }
        self.head = self.bins.len();
    }
    fn push(&mut self, f: i32, g: i32, state: usize) {
        let i = f as usize;
        if i >= self.bins.len() {
            self.bins.resize_with(i + 16, Vec::new);
        }
        self.head = self.head.min(i);
        self.bins[i].push((g, state));
    }
    fn pop(&mut self) -> Option<(i32, i32, usize)> {
        while let Some(bin) = self.bins.get_mut(self.head) {
            if let Some((g, s)) = bin.pop() {
                return Some((self.head as i32, g, s));
            }
            self.head += 1;
        }
        None
    }
}
impl Grid {
    fn surcharge(&self, cell: u8) -> i32 {
        match cell {
            0 => 0,
            SPACE => self.clearance,
            OUTSIDE => 1,
            _ => self.cross,
        }
    }
    fn index(&self, x: i32, y: i32) -> usize {
        (y / STEP + PAD) as usize * self.w + (x / STEP + PAD) as usize
    }
    fn point(&self, k: usize) -> Point {
        (
            ((k % self.w) as i32 - PAD) * STEP,
            ((k / self.w) as i32 - PAD) * STEP,
        )
    }
    fn area(&self, b: Bounds) -> impl Iterator<Item = usize> + use<> {
        let w = self.w;
        let x1 = (b.x - b.rx + STEP * PAD + STEP - 1) / STEP;
        let x2 = (b.x + b.rx + STEP * PAD) / STEP;
        let y1 = (b.y - b.ry + STEP * PAD + STEP - 1) / STEP;
        let y2 = (b.y + b.ry + STEP * PAD) / STEP;
        (y1..=y2).flat_map(move |y| (x1..=x2).map(move |x| y as usize * w + x as usize))
    }
    fn block(&mut self, b: Bounds) {
        for k in self.area(b) {
            self.cells[k] = WALL;
        }
    }

    // One shared vertex can serve more than four connections. Only the short
    // escape from such a diamond fans out. Its endpoints stay exactly on the tip.
    fn ports(
        &self,
        b: Bounds,
        degree: (usize, usize),
        diamond: bool,
        source: bool,
        label: Option<(i32, i32)>,
        priority: i8,
    ) -> Vec<Port> {
        let mut ports = vec![];
        let many = degree.0 + degree.1 > 4;
        for (dx, dy) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
            let front = dy == if source { 1 } else { -1 };
            let axis = usize::from(dx == 0);
            let span = if dx == 0 { b.ry } else { b.rx };
            let reach = (span + 12) / STEP + 1;
            let count = if source { degree.1 } else { degree.0 };
            let spread = if many || (!diamond && count > 2) {
                if dx != 0 {
                    1
                } else {
                    ((b.rx - 12) / STEP).min((count as i32 + 1) / 2)
                }
            } else if !diamond && front && count > 1 {
                1
            } else {
                0
            };
            // Stagger long branch labels on both sides of a busy decision.
            let fan = self.wide && diamond && source && count >= 4 && dx != 0;
            let spread = if fan {
                (count as i32 / 4).min(3)
            } else if self.wide && !diamond && dx != 0 && count >= 8 {
                ((b.ry - 12) / STEP).min(3)
            } else {
                spread
            };
            for offset in -spread..=spread {
                let offset = if fan { 2 * offset } else { offset };
                let (ox, oy) = if dx == 0 {
                    (STEP * offset, 0)
                } else {
                    (0, STEP * offset)
                };
                let vertex = (
                    b.x + dx * b.rx + if diamond { 0 } else { ox },
                    b.y + dy * b.ry
                        + if diamond {
                            0
                        } else {
                            oy.clamp(12 - b.ry, b.ry - 12)
                        },
                );
                let (x, y) = (b.x + dx * reach * STEP + ox, b.y + dy * reach * STEP + oy);
                let gate = self.index(x, y);
                if self.cells[gate] & WALL != 0 {
                    continue;
                }
                let mut tip = gate;
                let mut badge = None;
                if let Some((rx, ry)) = label {
                    let distance = if dx == 0 { ry } else { rx };
                    let extra =
                        (distance + if fan { 21 } else { 13 } - (reach * STEP - span)).max(0);
                    let along = (extra + STEP - 1) / STEP;
                    let mark = Bounds {
                        x: x + dx * along * STEP,
                        y: y + dy * along * STEP,
                        rx: rx + LABEL_PAD,
                        ry: ry + LABEL_PAD,
                    };
                    if self.marks.iter().any(|b| {
                        (b.x - mark.x).abs() < b.rx + mark.rx - 2 * LABEL_PAD
                            && (b.y - mark.y).abs() < b.ry + mark.ry - 2 * LABEL_PAD
                    }) || self.area(mark).any(|k| self.cells[k] & WALL != 0)
                    {
                        continue;
                    }
                    tip = self.index(mark.x, mark.y);
                    badge = Some(mark);
                }
                let cost = if front {
                    if priority > 0 { 12 } else { 0 }
                } else if dy != 0 {
                    24
                } else if priority < 0 {
                    18
                } else {
                    3
                };
                ports.push(Port {
                    vertex,
                    gate,
                    tip,
                    axis,
                    price: cost
                        + if count > 2 && offset == 0 {
                            8
                        } else {
                            offset.abs() * if diamond { 4 } else { 1 }
                        },
                    badge,
                });
            }
        }
        ports
    }

    // State includes arrival axis: a straight continuation is cheaper than
    // another bend. A perpendicular crossing may not turn or end on the track.
    fn search(
        &self,
        from: &[Port],
        to: &[Port],
        target: Bounds,
        best: &mut [(i32, usize)],
        touched: &mut Vec<usize>,
        open: &mut Queue,
    ) -> Option<(Vec<usize>, Port, Port, i32)> {
        if from.is_empty() || to.is_empty() {
            return None;
        }
        for s in touched.drain(..) {
            best[s].0 = i32::MAX
        }
        open.clear();

        // Lower bound to any available target port. From outside the
        // target set, every path pays one entry surcharge, the final
        // port price and any turn required to reach its bounding box.
        let mut left = usize::MAX;
        let mut top = usize::MAX;
        let mut right = 0;
        let mut bottom = 0;
        let mut price = i32::MAX;
        for (i, p) in to.iter().enumerate() {
            left = left.min(p.tip % self.w);
            right = right.max(p.tip % self.w);
            top = top.min(p.tip / self.w);
            bottom = bottom.max(p.tip / self.w);
            price = price.min(p.price + self.surcharge(self.cells[p.tip]));
            open.goals[p.tip] = i;
        }
        let estimate = |k: usize, axis: usize, goal: usize| {
            if let Some(p) = to.get(goal) {
                return p.price.min(price);
            }
            let x = k % self.w;
            let y = k / self.w;
            let dx = x.abs_diff(x.clamp(left, right));
            let dy = y.abs_diff(y.clamp(top, bottom));
            (dx + dy) as i32
                + price
                + if (dy > 0 && axis == 0) || (dx > 0 && axis == 1) {
                    4
                } else {
                    0
                }
        };
        // Keep tie-breaking independent of the search heuristic so an
        // equally cheap path never moves an existing drawing.
        let tie_distance = |k| {
            let (x, y) = self.point(k);
            ((x - target.x).abs() - target.rx - 36).max(0) / STEP
                + ((y - target.y).abs() - target.ry - 36).max(0) / STEP
        };
        for p in from {
            let s = 2 * p.tip + p.axis;
            if p.price < best[s].0 {
                touched.push(s);
                best[s] = (p.price, usize::MAX);
                open.push(
                    p.price + estimate(p.tip, p.axis, open.goals[p.tip]),
                    p.price,
                    s,
                );
            }
        }
        let mut win = None;
        let mut bound = i32::MAX;
        let mut win_key = (i32::MAX, usize::MAX);
        while let Some((f, cost, s)) = open.pop() {
            if f > bound {
                break;
            }
            if cost != best[s].0 {
                continue;
            }
            let k = s / 2;
            let axis = s % 2;
            let occupied = self.cells[k] & WALL != 0;
            if !occupied && let Some(p) = to.get(open.goals[k]) {
                let finish = cost + p.price + if p.axis == axis { 0 } else { 4 };
                if (finish, cost, s) < (bound, win_key.0, win_key.1) {
                    win_key = (cost, s);
                    win = Some((s, *p));
                    bound = finish
                }
            }
            for (u, a) in [(k - 1, 0), (k + 1, 0), (k - self.w, 1), (k + self.w, 1)] {
                let cell = self.cells[u];
                if cell & (1 << a) != 0 || occupied && axis != a {
                    continue;
                }
                let g = cost + 1 + if axis == a { 0 } else { 4 } + self.surcharge(cell);
                let next = 2 * u + a;
                if g == best[next].0 {
                    let prev = best[next].1;
                    if prev != usize::MAX
                        && (cost + tie_distance(k), cost, s)
                            < (best[prev].0 + tie_distance(prev / 2), best[prev].0, prev)
                    {
                        best[next].1 = s;
                    }
                } else if g < best[next].0 {
                    let f = g + estimate(u, a, open.goals[u]);
                    if f > bound {
                        continue;
                    }
                    if best[next].0 == i32::MAX {
                        touched.push(next);
                    }
                    best[next] = (g, s);
                    open.push(f, g, next);
                }
            }
        }
        for p in to {
            open.goals[p.tip] = usize::MAX;
        }
        let (mut s, end) = win?;
        let mut path = vec![];
        loop {
            path.push(s / 2);
            if best[s].1 == usize::MAX {
                break;
            }
            s = best[s].1;
        }
        let start = *from.iter().find(|p| p.tip == s / 2 && p.axis == s % 2)?;
        path.reverse();
        Some((path, start, end, bound))
    }
}

fn push(points: &mut Vec<Point>, p: Point) {
    if points.last() == Some(&p) {
        return;
    }
    if let [.., a, b] = points.as_slice()
        && (a.0 == b.0 && b.0 == p.0 || a.1 == b.1 && b.1 == p.1)
    {
        points.pop();
    }
    points.push(p);
}

// A wide fan reads more naturally when the split or merge sits over
// the middle branch. Shift the unbranched continuation with it.
fn center(links: &[Link], boxes: &mut [Bounds]) -> bool {
    let mut incoming = vec![vec![]; boxes.len()];
    let mut outgoing = incoming.clone();
    for &(i, j, _) in links {
        outgoing[i].push(j);
        incoming[j].push(i)
    }
    let mut moved = false;
    for (branches, other) in [(&outgoing, &incoming), (&incoming, &outgoing)] {
        for (i, fan) in branches.iter().enumerate() {
            if fan.len() < 3 {
                continue;
            }
            let mut x: Vec<_> = fan.iter().map(|&j| boxes[j].x).collect();
            x.sort_unstable();
            let cx = x[x.len() / 2];
            let mut k = i;
            for _ in 0..boxes.len() {
                if boxes[k].x == cx
                    || boxes.iter().enumerate().any(|(j, b)| {
                        j != k && boxes[k].y == b.y && (b.x - cx).abs() < boxes[k].rx + b.rx + 112
                    })
                {
                    break;
                }
                moved = true;
                boxes[k].x = cx;
                let [next] = other[k][..] else { break };
                if branches[next].len() != 1 {
                    break;
                }
                k = next;
            }
        }
    }
    moved
}

pub(super) fn plan(
    d: &Diagram,
    links: &[Link],
    boxes: &mut [Bounds],
    limit: usize,
) -> Option<(Wires, Option<Alternate>)> {
    space(d, links, boxes);
    let mut degrees = vec![(0usize, 0usize); boxes.len()];
    for &(i, j, _) in links {
        degrees[i].1 += 1;
        degrees[j].0 += 1;
    }
    let mut best = route(d, links, boxes, &degrees, false, Order::Standard);
    let mut middle = boxes.to_vec();
    let mut uncentered = None;
    if best.as_ref().is_none_or(|(score, _)| score.0 > 0)
        && center(links, &mut middle)
        && let Some(candidate) = route(d, links, &middle, &degrees, false, Order::Standard)
        && best.as_ref().is_none_or(|(score, _)| candidate.0 < *score)
    {
        uncentered = Some(boxes.to_vec());
        boxes.copy_from_slice(&middle);
        best = Some(candidate);
    }
    // Tight multi-exit decisions may have no room for all guard badges.
    // Center the split first and separate side exits by two tracks.
    if best.is_none()
        && degrees
            .iter()
            .enumerate()
            .any(|(i, &(_, out))| out >= 4 && d.nodes[i].kind == "decision")
    {
        for (i, b) in middle.iter_mut().enumerate() {
            let count = degrees[i].0;
            if count >= 8 && d.nodes[i].kind == "task" {
                b.ry = b.ry.max((count as i32 / 4).min(3) * STEP + 12);
            }
        }
        best = route(d, links, &middle, &degrees, true, Order::Standard);
        if best.is_some() {
            boxes.copy_from_slice(&middle);
        }
    }
    let ((cuts, _), wires) = best.filter(|(score, _)| score.0 < limit)?;
    // Try tighter corridors before axis orders. A centered fan can
    // strand a merge inside a loop. Retry the original columns with
    // labeled exits grouped by destination, keeping their own boxes.
    let retry = if cuts > 0 {
        route(d, links, boxes, &degrees, false, Order::Compact)
            .filter(|(score, _)| score.0 < cuts)
            .or_else(|| {
                route(d, links, boxes, &degrees, false, Order::Axes)
                    .filter(|(score, _)| score.0 < cuts)
            })
            .map(|(_, wires)| (boxes.to_vec(), wires))
            .or_else(|| {
                let candidate = uncentered?;
                let ((n, _), wires) = route(d, links, &candidate, &degrees, false, Order::Fan)?;
                (n < cuts).then_some((candidate, wires))
            })
    } else {
        None
    };
    Some((wires, retry))
}

type Wires = Vec<Option<Wire>>;
type Alternate = (Vec<Bounds>, Wires);
enum Order {
    Standard,
    Compact,
    Axes,
    Fan,
}

type Solution = ((usize, i32), Wires);
fn route(
    d: &Diagram,
    links: &[Link],
    boxes: &[Bounds],
    degrees: &[(usize, usize)],
    wide: bool,
    strategy: Order,
) -> Option<Solution> {
    let mut order: Vec<_> = (0..links.len()).collect();
    let w = (boxes.iter().map(|b| b.x).max()? / STEP + 2 * PAD) as usize;
    let h = (boxes.iter().map(|b| b.y).max()? / STEP + 2 * PAD) as usize;
    if w.checked_mul(h)? > 150_000 || boxes.iter().any(|b| b.rx > 300 || b.ry > 300) {
        return None;
    }
    let (passes, cross, clearance) = match strategy {
        Order::Standard => (0..12, CROSS, 10),
        Order::Compact => (12..13, 180, 4),
        Order::Axes => (12..15, 120, 10),
        Order::Fan => (15..16, 120, 10),
    };
    let mut base = Grid {
        w,
        cells: vec![0; w * h],
        marks: vec![],
        wide,
        cross,
        clearance,
    };
    for x in 0..w {
        base.cells[x] = WALL;
        base.cells[w * (h - 1) + x] = WALL
    }
    for y in 0..h {
        base.cells[y * w] = WALL;
        base.cells[y * w + w - 1] = WALL
    }
    for b in boxes {
        for k in base.area(Bounds {
            rx: b.rx + 38,
            ry: b.ry + 38,
            ..*b
        }) {
            base.cells[k] = SPACE;
        }
    }
    for (b, n) in boxes.iter().zip(&d.nodes) {
        base.block(Bounds {
            rx: b.rx + 12,
            ry: b.ry + 12,
            ..*b
        });
        if matches!(n.kind.as_str(), "start" | "end") {
            base.block(Bounds {
                x: b.x,
                y: b.y
                    + if n.kind == "start" {
                        -b.ry - 30
                    } else {
                        b.ry + 30
                    },
                rx: 21,
                ry: 34,
            });
        }
    }
    let labels: Vec<_> = links
        .iter()
        .map(|&(i, _, text)| {
            if text.is_empty() {
                return None;
            }
            let v = if d.nodes[i].kind == "decision" {
                Label::new(&guard(text), 160)
            } else {
                Label::new(text, edge_width(d.kind))
            }
            .styled(&d.nodes[i], "arrow.");
            Some((v.w / 2 + 6, v.h / 2 + 2))
        })
        .collect();
    if labels.iter().flatten().any(|&(w, h)| w > 140 || h > 140) {
        return None;
    }
    let mut best = None;
    let mut score = (usize::MAX, i32::MAX);
    let priorities: Vec<_> = links
        .iter()
        .map(|&(_, _, text)| activity::priority(text))
        .collect();
    let reverse: Vec<_> = links
        .iter()
        .map(|&(i, j, _)| links.iter().any(|&(u, v, _)| i == v && j == u))
        .collect();
    let mut distances = vec![(i32::MAX, usize::MAX); 2 * w * h];
    let mut touched = vec![];
    let mut open = Queue {
        goals: vec![usize::MAX; w * h],
        ..Default::default()
    };
    // Try guard-first, aligned, fan-out and layer orders. Later passes
    // reserve adjacent ports for loops and ordered ports for wide fans.
    // A small per-step cost outside the existing columns encourages a
    // detour through a free interior corridor without forbidding escape.
    if matches!(strategy, Order::Compact) {
        let left = boxes.iter().map(|b| b.x - b.rx).min()? - STEP;
        let right = boxes.iter().map(|b| b.x + b.rx).max()? + STEP;
        for k in 0..base.cells.len() {
            let x = base.point(k).0;
            if (x < left || x > right) && base.cells[k] == 0 {
                base.cells[k] = OUTSIDE;
            }
        }
    }
    for pass in passes {
        let mut grid = Grid {
            w,
            cells: base.cells.clone(),
            marks: vec![],
            wide,
            cross,
            clearance,
        };
        let mut result: Vec<_> = (0..links.len()).map(|_| None).collect();
        order.sort_by_key(|&k| {
            let (i, j, text) = links[k];
            let (a, b) = (boxes[i], boxes[j]);
            let len = (a.x - b.x).abs() + (a.y - b.y).abs();
            let priority = priorities[k];
            match pass {
                0 => (i32::from(text.is_empty()), priority as i32, len),
                1 => (i32::from(a.x != b.x), i32::from(a.y > b.y), len),
                2 => (-(degrees[i].1 as i32), i32::from(text.is_empty()), len),
                3 => (i32::from(text.is_empty()), a.y, len),
                4 => (a.y, -b.y, len),
                5 => (a.y, b.y, len),
                6 => (-b.y, a.y, len),
                7 => (len, priority as i32, a.y),
                8 => (i32::from(!reverse[k]), -a.y, len),
                9 => (i32::from(a.y < b.y), len, a.x),
                10 => (-a.y, b.x, len),
                11 => (a.y, b.x, len),
                12 => (a.x, -a.y, -len),
                13 => ((a.x - b.x).abs(), a.x, -len),
                14 => ((a.y - b.y).abs(), a.y, -len),
                15 => (i32::from(text.is_empty()), j as i32, -len),
                _ => unreachable!(),
            }
        });
        let mut exits = std::collections::HashMap::new();
        let mut cost = (0, 0);
        for &k in &order {
            if cost >= score {
                break;
            }
            let (i, j, _) = links[k];
            let mut from = grid.ports(
                boxes[i],
                degrees[i],
                d.nodes[i].kind == "decision",
                true,
                labels[k],
                priorities[k],
            );
            let mut to = grid.ports(
                boxes[j],
                degrees[j],
                d.nodes[j].kind == "decision",
                false,
                None,
                0,
            );
            from.retain(|p| exits.get(&p.vertex) != Some(&false));
            to.retain(|p| exits.get(&p.vertex) != Some(&true));
            // A bidirectional pair should take adjacent vertices rather than
            // splitting the two unrelated paths on opposite sides of a gate.
            if pass >= 8 && reverse[k] && boxes[i].x != boxes[j].x {
                for p in &mut to {
                    let (_, y) = grid.point(p.gate);
                    if p.axis != 1
                        || (y - boxes[j].y).signum() != (boxes[i].y - boxes[j].y).signum()
                    {
                        p.price += 60
                    }
                }
            }
            if pass >= 8 && degrees[i].1 >= 3 && boxes[i].y < boxes[j].y {
                let delta = boxes[j].x - boxes[i].x;
                let rank = links
                    .iter()
                    .filter(|&&(u, v, _)| {
                        u == i
                            && (boxes[v].x - boxes[i].x).signum() == delta.signum()
                            && (boxes[v].x - boxes[i].x).abs() < delta.abs()
                    })
                    .count() as i32;
                for p in &mut from {
                    let (x, y) = grid.point(p.gate);
                    if delta == 0 {
                        if p.axis != 1 || x != boxes[i].x || y < boxes[i].y {
                            p.price += 50
                        }
                    } else if p.axis != 0 || (x - boxes[i].x).signum() != delta.signum() {
                        p.price += 50
                    } else {
                        let expected = if wide && d.nodes[i].kind == "decision" && degrees[i].1 >= 4
                        {
                            2 * ((degrees[i].1 as i32 / 4).min(3) - rank)
                        } else {
                            1 - rank
                        };
                        p.price += 25 * ((y - boxes[i].y) / STEP - expected).abs()
                    }
                }
            }
            let Some((steps, a, b, price)) = grid.search(
                &from,
                &to,
                boxes[j],
                &mut distances,
                &mut touched,
                &mut open,
            ) else {
                break;
            };
            exits.insert(a.vertex, true);
            exits.insert(b.vertex, false);
            cost.1 += price;
            let mut points = vec![a.vertex];
            push(&mut points, grid.point(a.gate));
            grid.cells[a.gate] = WALL;
            for (n, &cell) in steps.iter().enumerate() {
                let p = grid.point(cell);
                if n == 0 || n + 1 == steps.len() {
                    grid.cells[cell] = WALL;
                } else {
                    let old = grid.cells[cell] & WALL;
                    cost.0 += usize::from(old != 0);
                    let (u, v) = (grid.point(steps[n - 1]), grid.point(steps[n + 1]));
                    grid.cells[cell] = old
                        | if u.0 == v.0 {
                            2
                        } else if u.1 == v.1 {
                            1
                        } else {
                            WALL
                        };
                }
                push(&mut points, p);
            }
            push(&mut points, b.vertex);
            if let Some(mark) = a.badge {
                grid.marks.push(mark);
                grid.block(mark)
            }
            result[k] = Some(Wire {
                points,
                label: grid.point(a.tip),
                chain: None,
                color: "#687f93",
            });
        }
        if result.iter().all(Option::is_some) && cost < score {
            score = cost;
            best = Some((score, result));
            if score.0 == 0 {
                break;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::Queue;

    #[test]
    fn search_frontier_reuses_buckets_without_stale_candidates() {
        let mut q = Queue::default();
        q.clear();
        q.push(132, 100, 1);
        q.push(8, 5, 2);
        q.push(8, 6, 3);
        assert_eq!(q.pop().unwrap().0, 8);
        q.push(7, 4, 4);
        assert_eq!(q.pop(), Some((7, 4, 4)));
        assert_eq!(q.pop().unwrap().0, 8);
        q.clear();
        q.push(41, 40, 5);
        assert_eq!(q.pop(), Some((41, 40, 5)));
        assert_eq!(q.pop(), None);
        q.clear();
        assert_eq!(q.pop(), None);
    }

    #[test]
    fn target_entry_is_paid_only_once_and_ports_are_reset() {
        use super::{Bounds, CROSS, Grid, Port, SPACE, WALL};

        let mut grid = Grid {
            w: 7,
            cells: vec![WALL; 21],
            marks: vec![],
            wide: false,
            cross: CROSS,
            clearance: 10,
        };
        grid.cells[8..13].fill(0);
        grid.cells[10] = SPACE;
        let port = |k| Port {
            vertex: grid.point(k),
            gate: k,
            tip: k,
            axis: 0,
            price: 0,
            badge: None,
        };
        let (x, y) = grid.point(10);
        let target = Bounds {
            x,
            y,
            rx: 24,
            ry: 24,
        };
        let mut open = Queue {
            goals: vec![usize::MAX; grid.cells.len()],
            ..Default::default()
        };
        let mut best = vec![(i32::MAX, usize::MAX); 2 * grid.cells.len()];
        let mut touched = Vec::new();
        for (start, end, expected) in [(8, 10, 12), (10, 10, 0), (10, 12, 2)] {
            let (path, _, _, cost) = grid
                .search(
                    &[port(start)],
                    &[port(end)],
                    target,
                    &mut best,
                    &mut touched,
                    &mut open,
                )
                .unwrap();
            assert_eq!(path.last(), Some(&end));
            assert_eq!(cost, expected);
            assert!(open.goals.iter().all(|&i| i == usize::MAX));
        }
    }
}
