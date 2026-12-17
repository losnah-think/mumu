//! Dense approvals use the same real endpoints as the source graph. A correction
//! stays beside its gate. Only wires returning to the same node share a rail.
mod weave;
use super::*;
use std::collections::{BTreeMap, BTreeSet};
type Point = (i32, i32);
type Link<'a> = (usize, usize, &'a str);

#[derive(Clone, Copy, PartialEq)]
enum Exit {
    Down,
    Right,
    Left,
}

struct Row {
    main: usize,
    sides: [Vec<usize>; 2],
    jumps: Vec<(usize, Exit)>,
    sign: i32,
    retry: Option<usize>,
}

impl Row {
    fn fixed(&self, exit: Exit) -> i32 {
        match exit {
            Exit::Left | Exit::Down => -1,
            Exit::Right
                if !self.sides[1].is_empty()
                    || self.jumps.iter().any(|&(_, e)| e != Exit::Right) =>
            {
                1
            }
            Exit::Right => 0,
        }
    }
    fn tap(&self, rank: &[i32], from: usize, stride: i32) -> i32 {
        rank[self.main] + stride / 2 + if from == self.main { 1 } else { 2 }
    }
}

pub(super) enum Routing {
    Spine(Plan),
    Network(Vec<Option<Wire>>),
}

// A rename or a new label can leave all routing inputs unchanged. Keep
// just the last automatic spine on this worker. Text, IDs and document
// contents are not part of the key or the cached drawing.
#[derive(PartialEq)]
struct Geometry {
    nodes: Vec<(u8, i32, i32, i32)>,
    edges: Vec<(usize, usize, i8, i32, i32)>,
}

struct Drawing {
    pending: Option<Plan>,
    key: Geometry,
    boxes: Vec<Bounds>,
    wires: Vec<Option<Wire>>,
}

thread_local! {
    static LAST: std::cell::RefCell<Option<Drawing>> = const { std::cell::RefCell::new(None) };
}

impl Geometry {
    fn new(d: &Diagram, links: &[Link], boxes: &[Bounds], spacing: &[i32]) -> Option<Self> {
        if boxes.len() < 12
            || boxes.len() > 2048
            || links.len() > 4096
            || d.nodes
                .iter()
                // Ordering requirements are checked on every edit but carry no geometry.
                .any(|n| {
                    n.pos.is_some() || n.properties.keys().any(|k| !k.starts_with("flow.after."))
                })
        {
            return None;
        }
        let mut nodes = Vec::with_capacity(boxes.len());
        for ((node, b), &space) in d.nodes.iter().zip(boxes).zip(spacing) {
            let kind = match node.kind.as_str() {
                "start" => 0,
                "end" => 1,
                "decision" => 2,
                "task" => 3,
                _ => return None,
            };
            nodes.push((kind, b.rx, b.ry, space));
        }
        let edges = links
            .iter()
            .map(|&(a, b, text)| {
                let (width, height) = if text.is_empty() {
                    (0, 0)
                } else {
                    let label = if d.nodes[a].kind == "decision" {
                        Label::new(&guard(text), 160)
                    } else {
                        Label::new(text, edge_width(d.kind))
                    };
                    (label.w, label.h)
                };
                (a, b, activity::priority(text), width, height)
            })
            .collect();
        Some(Self { nodes, edges })
    }
}

pub(super) fn layout(
    d: &Diagram,
    links: &[Link],
    boxes: &mut [Bounds],
    spacing: &[i32],
    refine: bool,
) -> Option<Routing> {
    let key = Geometry::new(d, links, boxes, spacing);
    if let Some(key) = &key
        && let Some(wires) = LAST.with_borrow_mut(|last| {
            let saved = last.as_mut().filter(|p| p.key == *key)?;
            if !refine && saved.pending.is_some() {
                return None;
            }
            boxes.copy_from_slice(&saved.boxes);
            // Continue the worker's first frame instead of repeating the seed search.
            if let Some(mut plan) = saved.pending.take() {
                weave::refine(&mut plan, d, links, boxes, spacing, &mut saved.wires);
                saved.boxes.copy_from_slice(boxes);
            }
            Some(saved.wires.clone())
        })
    {
        return Some(Routing::Network(wires));
    }
    let spine = Plan::layout(d, links, boxes, spacing);
    let movable = d.nodes.iter().all(|n| n.pos.is_none()) && links.iter().all(|(i, j, _)| i != j);
    let limit = match &spine {
        Some(plan) if plan.secondary && movable => {
            let paths = spine_wires(d, links, boxes, plan);
            crossings(None, &paths, links)
        }
        Some(_) => 0,
        None => {
            activity::arrange(d, links, boxes, spacing);
            if movable && lanes::needed(d, links) {
                usize::MAX
            } else {
                0
            }
        }
    };
    if limit > 0 {
        let mut candidate = boxes.to_vec();
        if spine.is_some() {
            activity::arrange(d, links, &mut candidate, spacing);
        }
        if let Some((mut wires, retry)) = lanes::plan(d, links, &mut candidate, limit) {
            boxes.copy_from_slice(&candidate);
            compact::pack(d, links, boxes, &mut wires);
            if let Some((mut candidate, mut other)) = retry {
                let budget = weave::size(d, links, boxes, &wires);
                for margin in [10, 8, 4] {
                    compact::pack_with_margin(d, links, &mut candidate, &mut other, margin);
                    let (w, h) = weave::size(d, links, &candidate, &other);
                    if w <= budget.0 && h <= budget.1 {
                        boxes.copy_from_slice(&candidate);
                        wires = other;
                        break;
                    }
                }
            }
            return Some(Routing::Network(wires));
        }
    }
    let mut plan = spine?;
    // A saved pin may be exactly on the refined drawing. Recover that
    // network only if every pinned coordinate agrees. Otherwise preserve
    // the existing drag and legacy-position handling in Scene.
    if !movable
        && plan.rows.len() > 3
        && !plan.secondary
        && links.iter().all(|(a, b, _)| a != b)
        && d.nodes
            .iter()
            .zip(boxes.iter())
            .any(|(n, b)| n.pos.is_some_and(|pos| pos != (b.x, b.y)))
        && let Some(mut auto) = Plan::new(d, links, true)
        && !auto.secondary
    {
        let mut candidate = boxes.to_vec();
        auto.place(d, links, &mut candidate, spacing);
        let mut wires = spine_wires(d, links, &candidate, &auto);
        if wires.iter().all(Option::is_some) {
            compact::pack(d, links, &mut candidate, &mut wires);
            weave::refine(&mut auto, d, links, &mut candidate, spacing, &mut wires);
            if reattach(d, links, &candidate, &mut wires, &auto) {
                boxes.copy_from_slice(&candidate);
                return Some(Routing::Network(wires));
            }
        }
    }
    if movable && plan.rows.len() > 3 {
        let mut wires = spine_wires(d, links, boxes, &plan);
        compact::pack(d, links, boxes, &mut wires);
        if !plan.secondary && wires.iter().all(Option::is_some) {
            if refine {
                weave::refine(&mut plan, d, links, boxes, spacing, &mut wires);
            }
            if let Some(key) = key {
                LAST.replace(Some(Drawing {
                    pending: (!refine).then_some(plan),
                    key,
                    boxes: boxes.to_vec(),
                    wires: wires.clone(),
                }));
            }
            if !refine {
                compact::pack_with_margin(d, links, boxes, &mut wires, 2);
            }
        }
        return Some(Routing::Network(wires));
    }
    Some(Routing::Spine(plan))
}

// A horizontally dragged correction can keep its packed tracks. Move
// the terminal elbow with the box; never reroute unrelated shared tails
// from uncompressed track offsets. Other edits use the normal pin layout.
fn reattach(
    d: &Diagram,
    links: &[Link],
    boxes: &[Bounds],
    wires: &mut [Option<Wire>],
    plan: &Plan,
) -> bool {
    for (i, (node, b)) in d.nodes.iter().zip(boxes).enumerate() {
        let Some((x, y)) = node.pos else { continue };
        if (x, y) == (b.x, b.y) {
            continue;
        }
        if y != b.y
            || node.kind != "task"
            || !plan.rows.iter().any(|row| {
                row.sides[0].first() == Some(&i) && row.sides[0].len() == 1 && row.retry.is_none()
            })
        {
            return false;
        }
        for (k, &(from, to, _)) in links.iter().enumerate() {
            if from != i && to != i {
                continue;
            }
            let Some(w) = wires[k].as_mut() else {
                return false;
            };
            let pts = &mut w.points;
            if from == i {
                if pts.len() < 2 || pts[0].1 != pts[1].1 {
                    return false;
                }
                let dir = (pts[0].0 - b.x).signum();
                if dir * (pts[1].0 - x) <= b.rx {
                    return false;
                }
                pts[0].0 = x + dir * b.rx;
            } else {
                let [(_, sy), (u, v), (a, _)] = pts.as_mut_slice() else {
                    return false;
                };
                if *u != b.x || *a != b.x || *v != *sy {
                    return false;
                }
                let gate = boxes[from];
                if (gate.x - x).signum() != (gate.x - b.x).signum() || (gate.x - x).abs() <= gate.rx
                {
                    return false;
                }
                *u = x;
                *a = x;
            }
        }
    }
    true
}

pub(super) struct Plan {
    refined: bool,
    secondary: bool,
    rails: Vec<Bundle>,
    rows: Vec<Row>,
    lanes: Vec<i32>,
    bends: Bends,
    chains: Vec<Option<usize>>,
}

impl Plan {
    pub(super) fn layout(
        d: &Diagram,
        links: &[Link],
        boxes: &mut [Bounds],
        spacing: &[i32],
    ) -> Option<Self> {
        let plan = Self::new(d, links, true)?;
        plan.place(d, links, boxes, spacing);
        // A saved position may be from before review pairs moved beside their
        // gates. Keep the layout closest to the pins, then apply the pins in Scene.
        if d.nodes.iter().any(|n| n.pos.is_some()) {
            let mut legacy = boxes.to_vec();
            let distance = |bs: &[Bounds]| {
                d.nodes
                    .iter()
                    .zip(bs)
                    .filter_map(|(n, b)| {
                        let (x, y) = n.pos?;
                        Some(u64::from(x.abs_diff(b.x)) + u64::from(y.abs_diff(b.y)))
                    })
                    .sum::<u64>()
            };
            // A pin may have been saved on the compact automatic drawing.
            // Compare all layout generations before rerouting around moved nodes.
            if plan.rows.len() > 3 && links.iter().all(|(i, j, _)| i != j) {
                let mut wires = spine_wires(d, links, boxes, &plan);
                let mut packed = boxes.to_vec();
                // A small drag may start from either the standard or the
                // dense drawing. Keep its row when reattaching the wires.
                for margin in [10, 2] {
                    compact::pack_with_margin(d, links, &mut packed, &mut wires, margin);
                    if distance(&packed) < distance(boxes) {
                        boxes.copy_from_slice(&packed);
                    }
                }
            }
            let Some(old) = Self::new(d, links, false) else {
                return Some(plan);
            };
            old.place(d, links, &mut legacy, spacing);
            if distance(&legacy) < distance(boxes) {
                boxes.copy_from_slice(&legacy);
                return Some(old);
            }
        }
        Some(plan)
    }
    fn new(d: &Diagram, links: &[Link], allow_turns: bool) -> Option<Self> {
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
        let mut secondary = false;
        let mut rows = Vec::new();
        let mut chains = vec![None; links.len()];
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
            if !rows.is_empty() && !secondary {
                secondary = outgoing
                    .iter()
                    .enumerate()
                    .any(|(k, edges)| !seen[k] && edges.len() > 1);
            }
            let base = rows.len();
            let mut current = root;
            loop {
                seen[current] = true;
                rows.push(Row {
                    main: current,
                    sides: Default::default(),
                    jumps: vec![],
                    sign: 1,
                    retry: None,
                });
                let Some(&edge) = outgoing[current].first() else {
                    break;
                };
                let to = links[edge].1;
                if seen[to] {
                    chains[edge] = Some(edge);
                    rows.last_mut()?.jumps.push((edge, Exit::Down));
                    break;
                }
                current = to;
            }
            for row in &mut rows[base..] {
                for (slot, exit) in [Exit::Right, Exit::Left].into_iter().enumerate() {
                    let Some(&first) = outgoing[row.main].get(slot + 1) else {
                        continue;
                    };
                    let mut edge = first;
                    loop {
                        chains[edge] = Some(first);
                        let to = links[edge].1;
                        // Keep a private edit/review cycle beside its gate. A
                        // shared task or external entry still needs its own row.
                        if allow_turns
                            && !seen[to]
                            && incoming[to] == 2
                            && d.nodes[to].kind == "task"
                            && outgoing[row.main].len() == 2
                            && row.jumps.is_empty()
                            && exit == Exit::Right
                            && let [next] = outgoing[to][..]
                            && let review = links[next].1
                            && !seen[review]
                            && incoming[review] == 1
                            && let [pass, retry] = outgoing[review][..]
                            && links[retry].1 == to
                            && seen[links[pass].1]
                            && activity::priority(links[pass].2) < 0
                            && activity::priority(links[retry].2) > 0
                        {
                            row.retry = Some(retry);
                            row.sides[slot].extend([to, review]);
                            row.jumps.push((pass, exit));
                            chains[pass] = Some(pass);
                            chains[retry] = Some(retry);
                            seen[to] = true;
                            seen[review] = true;
                            break;
                        }
                        if seen[to] || incoming[to] > 1 || outgoing[to].len() > 1 {
                            row.jumps.push((edge, exit));
                            break;
                        }
                        seen[to] = true;
                        row.sides[slot].push(to);
                        let Some(&next) = outgoing[to].first() else {
                            break;
                        };
                        edge = next;
                    }
                }
            }
        }
        // A side vertex is a single port. Even a short chain needs the
        // rail router when multiple corrections enter one step or when
        // a reviewer is both an entry and an exit on the same side.
        let mut targets = BTreeSet::new();
        if rows.iter().all(|r| r.retry.is_none())
            && rows.iter().map(|r| r.jumps.len()).sum::<usize>() < 5
            && rows.iter().flat_map(|r| &r.jumps).all(|&(k, _)| {
                let j = links[k].1;
                d.nodes[j].kind != "decision" && targets.insert(j)
            })
        {
            return None;
        }
        let rails = allocate(&rows, links, d, allow_turns);
        let (lanes, bends) = tracks(&rails, &mut rows, links);
        Some(Self {
            refined: false,
            secondary,
            rails,
            rows,
            lanes,
            bends,
            chains,
        })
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
            .flat_map(|row| row.sides.iter().flatten())
            .map(|&i| boxes[i].rx)
            .max()
            .unwrap_or(96);
        let guard_space = links
            .iter()
            .filter(|&&(i, _, _)| d.nodes[i].kind == "decision")
            .map(|&(i, _, s)| Label::new(&guard(s), 160).styled(&d.nodes[i], "arrow.").w + 46)
            .max()
            .unwrap_or(0);
        // Correction stacks start below the diamond. Leave room for both
        // the horizontal guard and the central approval stem at that height.
        let review = self.rows.iter().any(|r| r.retry.is_some());
        if self.refined
            && !self.secondary
            && d.nodes.first().is_some_and(|n| {
                !n.properties.contains_key("ink.nodeGap")
                    && !n.properties.contains_key("ink.rankGap")
            })
        {
            return (main + guard_space / 2 - if review { 22 } else { 31 })
                .max(side + guard_space / 2 - if review { 5 } else { 15 });
        }
        if (review || !self.bends.tracks.is_empty())
            && d.nodes.first().is_some_and(|node| {
                !node.properties.contains_key("ink.nodeGap")
                    && !node.properties.contains_key("ink.rankGap")
            })
        {
            return (main + guard_space - if review { 20 } else { 28 })
                .max(side + guard_space / 2 + 4);
        }
        main + (side + style::gap(d, "ink.nodeGap", 70))
            .max(guard_space)
            .max(174)
    }

    fn place(&self, d: &Diagram, links: &[Link], boxes: &mut [Bounds], spacing: &[i32]) {
        let column = self.column(d, links, boxes);
        let mut y = 0;
        for row in &self.rows {
            let i = row.main;
            if let Some(count) = self.bends.gaps.get(&i) {
                y += count * PITCH
                    + 24
                    + if self.bends.inner.contains_key(&i) {
                        16
                    } else {
                        0
                    };
            }
            let b = &mut boxes[i];
            b.x = 0;
            b.y = y + b.ry;
            let top = b.y + b.ry;
            let mut advance = top + spacing[i].max(38) + 36;
            if d.nodes[i].kind == "end" {
                advance = advance.max(top + 90);
            }
            let body_y = b.y;
            for (side, sign) in row.sides.iter().zip([row.sign, -1]) {
                let mut offset = if !self.refined
                    || self.secondary
                    || side.is_empty()
                    || d.nodes[i].properties.contains_key("ink.rankGap")
                {
                    top + 22
                } else {
                    (body_y + 36).max(top)
                };
                for &j in side {
                    let node = &mut boxes[j];
                    node.x = sign * column;
                    node.y = offset + node.ry;
                    offset += 2 * node.ry + spacing[j].max(38);
                    if row.retry.is_some() && d.nodes[j].kind == "decision" {
                        offset += 36;
                    }
                    if d.nodes[j].kind == "end" {
                        offset += 44;
                    }
                }
                advance = advance.max(offset + 14);
            }
            if row.jumps.iter().any(|&(_, exit)| exit == Exit::Down) {
                advance = advance.max(top + spacing[i] + 46);
            }
            y = advance;
        }
    }
}

const PITCH: i32 = 18;

// Reserve separate ranks for turns between an incoming junction and the
// gate, and for turns after the rejection exits. Each half has room for
// two orderings of every return. These are not drawing coordinates.
fn rank_stride(rows: &[Row], links: &[Link]) -> i32 {
    4 * (links.len().max(rows.len()) as i32 + 4)
}
// Ordinary ranks are bounded by the input size. Use the other end of
// the rank space for the outside tracks below the last row.
const BOTTOM: i32 = i32::MAX / 2;
#[derive(Default)]
struct Bends {
    gaps: BTreeMap<usize, i32>,
    // How many tracks run below this incoming junction.
    inner: BTreeMap<usize, i32>,
    // For each route that changes sides: the destination rail, the node
    // below the horizontal leg and the distance above its top.
    tracks: BTreeMap<usize, Vec<(i32, usize, i32)>>,
}

#[derive(Default, Clone)]
struct Bundle {
    // A virtual coordinate orders entries to a diamond before its exit,
    // then the corrections on that row. No pixel or text-width guesses.
    target: i32,
    // Zero stays on one side. Negative ranks go above the start. Interior
    // ranks cross the spine. Ranks from BOTTOM on go around the end.
    turn: i32,
    taps: Vec<i32>,
    members: Vec<(usize, usize, Exit)>,
    fixed: i32,
    sign: i32,
    lane: i32,
}

impl Bundle {
    fn crosses_spine(&self) -> bool {
        (1..BOTTOM).contains(&self.turn)
    }
    fn spine_cost(&self) -> usize {
        usize::from(self.crosses_spine() && !self.taps.contains(&self.target))
    }
    fn start(&self) -> i32 {
        self.taps[0]
    }
    fn end(&self) -> i32 {
        self.taps[self.taps.len() - 1]
    }

    // Only the outer rail's horizontal legs cut across the inner rail.
    #[inline(always)]
    fn cuts(&self, inner: &Self) -> usize {
        if let [a, b] = self.taps[..] {
            let l = inner.start();
            let r = inner.end();
            return usize::from((l < a) & (a < r)) + usize::from((l < b) & (b < r));
        }
        self.taps
            .iter()
            .filter(|&&t| (inner.start() < t) & (t < inner.end()))
            .count()
    }

    // Moving the bundle past another rail exchanges the two directed
    // costs. Scan every possible depth in one pass, from inside to out.
    fn best_slot(&self, rails: &[&Self]) -> (usize, usize) {
        if self.members.is_empty() && self.turn == 0 {
            return (0, 0);
        }
        let (mut inside, mut delta) = (0usize, 0isize);
        let mut best = (0, 0);
        for (i, r) in rails.iter().enumerate() {
            if r.end() <= self.start() || self.end() <= r.start() {
                continue;
            }
            let cuts = r.cuts(self);
            inside += cuts;
            delta += self.cuts(r) as isize - cuts as isize;
            if delta < best.0 {
                best = (delta, i + 1);
            }
        }
        (inside - best.0.unsigned_abs(), best.1)
    }
}

fn allocate(rows: &[Row], links: &[Link], d: &Diagram, allow_turns: bool) -> Vec<Bundle> {
    let n = d.nodes.len();
    // Leave enough virtual positions between rows for one track per edge.
    let stride = rank_stride(rows, links);
    let mut rank = vec![0; n];
    for (r, row) in rows.iter().enumerate() {
        rank[row.main] = stride * r as i32;
    }
    let mut groups = BTreeMap::<(usize, i32), Bundle>::new();
    for (r, row) in rows.iter().enumerate() {
        for &(edge, exit) in &row.jumps {
            let (from, to, _) = links[edge];
            let fixed = row.fixed(exit);
            let bundle = groups.entry((to, fixed)).or_default();
            if bundle.taps.is_empty() {
                bundle.target = rank[to];
                bundle.taps.push(rank[to]);
            }
            bundle.taps.push(row.tap(&rank, from, stride));
            bundle.fixed = fixed;
            bundle.members.push((r, edge, exit));
        }
    }
    // Merge a flexible branch with an existing forced side at that target.
    for (to, fixed) in groups
        .keys()
        .copied()
        .filter(|&(_, s)| s != 0)
        .collect::<Vec<_>>()
    {
        if let Some(mut free) = groups.remove(&(to, 0)) {
            let b = groups.get_mut(&(to, fixed)).unwrap();
            b.members.append(&mut free.members);
            b.taps.extend_from_slice(&free.taps[1..]);
        }
    }
    let mut best: Vec<_> = groups.into_values().collect();
    for b in &mut best {
        b.taps.sort_unstable();
    }
    let original = assign(&mut best);
    if original > 0 {
        improve(&mut best, original, rows, links, &rank, allow_turns);
    }
    best
}

// Each change of side has a unique gap rank. Walk the rails toward the
// destination so every feeder follows the exact same path after merging.
fn tracks(best: &[Bundle], rows: &mut [Row], links: &[Link]) -> (Vec<i32>, Bends) {
    let stride = rank_stride(rows, links);
    let mut bends = Bends::default();
    let mut tracks: Vec<_> = best
        .iter()
        .filter(|b| b.turn != 0 && !b.taps.contains(&b.target))
        .collect();
    tracks.sort_by_key(|b| b.turn);
    let mut caps = 0;
    let mut bottom = tracks.iter().filter(|b| b.turn >= BOTTOM).count() as i32;
    let mut heights = BTreeMap::new();
    for b in tracks.iter().rev() {
        let pos = b.turn;
        let next = best
            .iter()
            .find(|a| a.target == b.target && a.sign != b.sign && a.taps.contains(&pos))
            .unwrap();
        let lane = next.sign * next.lane;
        let (node, offset) = if pos >= BOTTOM {
            let offset = -(60 + bottom * PITCH);
            bottom -= 1;
            (rows.last().unwrap().main, offset)
        } else if pos < 0 {
            // Clear the start marker above the first box.
            caps += 1;
            (rows[0].main, 48 + caps * PITCH)
        } else {
            let inside = pos % stride < stride / 2;
            let node = rows[(pos / stride + i32::from(!inside)) as usize].main;
            if inside {
                *bends.inner.entry(node).or_default() += 1;
            }
            let count = bends.gaps.entry(node).or_default();
            *count += 1;
            (
                node,
                24 + *count * PITCH
                    + if !inside && bends.inner.contains_key(&node) {
                        16
                    } else {
                        0
                    },
            )
        };
        heights.insert(pos, ((lane, node, offset), next));
    }
    let mut lanes = vec![0; links.len()];
    for b in best {
        for &(r, edge, exit) in &b.members {
            let mut rail = b;
            while rail.turn != 0 && !rail.taps.contains(&rail.target) {
                let (step, next) = heights[&rail.turn];
                bends.tracks.entry(edge).or_default().push(step);
                rail = next;
            }
            lanes[edge] = b.sign * b.lane;
            if exit == Exit::Right {
                rows[r].sign = b.sign;
            }
        }
    }
    (lanes, bends)
}

fn assign(groups: &mut [Bundle]) -> usize {
    groups.sort_by_key(|b| b.end() - b.start());
    // Nest short intervals inside longer ones. The cost of the outer route
    // is the number of its horizontal legs cutting through an inner rail.
    let mut costs = vec![vec![]; groups.len()];
    for (i, b) in groups.iter().enumerate() {
        for (j, inner) in groups[..i].iter().enumerate() {
            if b.start() > inner.end() || b.end() < inner.start() {
                continue;
            }
            let cut = b.cuts(inner) as i32;
            let weight = 1024 * cut + 1;
            costs[i].push((j, weight));
            costs[j].push((i, weight));
        }
    }
    // Balance overlapping runs, then improve the whole assignment. A lane
    // can be reused immediately after its previous interval has finished.
    let mut order: Vec<_> = (0..groups.len()).collect();
    order.sort_by_key(|&i| {
        (
            groups[i].fixed == 0,
            -costs[i].iter().map(|p| p.1).sum::<i32>(),
        )
    });
    for _ in 0..16 {
        let mut changed = false;
        for &i in &order {
            let delta: i32 = costs[i].iter().map(|&(j, c)| groups[j].sign * c).sum();
            let sign = if groups[i].fixed != 0 {
                groups[i].fixed
            } else if delta == 0 && groups[i].sign != 0 {
                groups[i].sign
            } else if delta > 0 {
                -1
            } else {
                1
            };
            changed |= sign != groups[i].sign;
            groups[i].sign = sign;
        }
        if !changed {
            break;
        }
    }
    let mut crossings = 0;
    for (i, adjacent) in costs.iter().enumerate() {
        let sign = groups[i].sign;
        crossings += adjacent
            .iter()
            .filter(|&&(j, _)| j < i && groups[j].sign == sign)
            .map(|&(_, cost)| (cost / 1024) as usize)
            .sum::<usize>();
    }
    number_lanes(groups, false);
    crossings
}

struct Destination {
    target: i32,
    last: i32,
    options: Vec<[Bundle; 2]>,
    pins: Vec<weave::Pin>,
    early: Option<i32>,
    query: weave::Grid,
    options_at: Vec<weave::PairIndex>,
}

impl Destination {
    fn best_pair(
        &self,
        top: bool,
        mut slot: impl FnMut(usize, &Bundle, usize) -> (usize, usize),
    ) -> (usize, &[Bundle; 2], [usize; 2]) {
        self.choose_pair(
            top,
            self.options.iter().map(|pair| pair[0].turn),
            |i, limit| {
                let left = slot(0, &self.options[i][0], limit);
                if left.0 >= limit {
                    return None;
                }
                let right = slot(1, &self.options[i][1], limit - left.0);
                Some((left.0 + right.0, [left.1, right.1]))
            },
        )
    }

    // Both the scalar and indexed searches keep the first minimum. A top
    // cap may replace an equal price only when preferred by this pass.
    fn choose_pair(
        &self,
        top: bool,
        turns: impl Iterator<Item = i32>,
        mut evaluate: impl FnMut(usize, usize) -> Option<(usize, [usize; 2])>,
    ) -> (usize, &[Bundle; 2], [usize; 2]) {
        let mut price = (usize::MAX, usize::MAX);
        let mut choice = (0, [0, 0]);
        for (i, turn) in turns.enumerate() {
            let extra = usize::from((1..BOTTOM).contains(&turn));
            let penalty = usize::from((turn < 0) != top);
            let limit = price
                .0
                .saturating_add(usize::from(penalty < price.1))
                .saturating_sub(extra);
            if limit == 0 {
                continue;
            }
            let Some((sum, slots)) = evaluate(i, limit) else {
                continue;
            };
            let cost = (sum + extra, penalty);
            if cost < price {
                price = cost;
                choice = (i, slots);
                if price == (0, 0) {
                    break;
                }
            }
        }
        (price.0, &self.options[choice.0], choice.1)
    }
}

// A destination may have one shared tail on each side. Enumerate every
// partition of up to five movable returns. Above that, split in row
// order at bounded quantiles to avoid exponential work in the editor.
fn destinations(rows: &[Row], links: &[Link], rank: &[i32]) -> Vec<Destination> {
    let stride = rank_stride(rows, links);
    let mut entries = BTreeMap::<i32, Vec<_>>::new();
    for (r, row) in rows.iter().enumerate() {
        for &(edge, exit) in &row.jumps {
            let (from, to, _) = links[edge];
            entries.entry(rank[to]).or_default().push((
                row.tap(rank, from, stride),
                row.fixed(exit),
                (r, edge, exit),
            ));
        }
    }
    entries
        .into_iter()
        .map(|(target, branches)| {
            let n = branches.iter().filter(|b| b.1 == 0).count();
            let splits = if n <= 5 { 1 << n } else { 2 * n.min(16) };
            let mut options = Vec::with_capacity(splits);
            for split in 0..splits {
                let mut pair = [-1, 1].map(|sign| Bundle {
                    target,
                    sign,
                    taps: vec![target],
                    ..Bundle::default()
                });
                let mut i = 0;
                for &(tap, fixed, member) in &branches {
                    let right = if fixed != 0 {
                        fixed > 0
                    } else {
                        let pick = if n <= 5 {
                            split & (1 << i) != 0
                        } else {
                            (i < (split / 2) * n / (splits / 2)) ^ (split % 2 != 0)
                        };
                        i += 1;
                        pick
                    };
                    let rail = &mut pair[usize::from(right)];
                    rail.members.push(member);
                    rail.taps.push(tap);
                }
                for rail in &mut pair {
                    rail.taps.sort_unstable();
                }
                options.push(pair);
            }
            Destination {
                target,
                last: branches.last().unwrap().0,
                options,
                pins: branches,
                early: None,
                query: Default::default(),
                options_at: Vec::new(),
            }
        })
        .collect()
}

// Try either end of a shared return on the opposite side. Earlier
// destinations take the lower top tracks so alternating pairs nest.
// Sample at most five internal gaps between the target and nearest source.
fn add_turns(entries: &mut [Destination], rows: &[Row], links: &[Link], rank: &[i32], late: bool) {
    let stride = rank_stride(rows, links);
    for d in entries {
        let mut extra = Vec::with_capacity(d.options.len() * 8);
        for pair in &d.options {
            for src in 0..2 {
                let Some(end) = pair[src].members.iter().map(|m| rank[rows[m.0].main]).min() else {
                    continue;
                };
                if end <= d.target {
                    continue;
                }
                let first = (end - d.target) / stride;
                // A direct rejection must start upwards. A correction may
                // join a shared rail farther down, even around the end if
                // the group has no direct rejections.
                let last = pair[src]
                    .members
                    .iter()
                    .filter(|m| rows[m.0].main == links[m.1].0)
                    .map(|m| rank[rows[m.0].main])
                    .min();
                let far = last.unwrap_or_else(|| {
                    pair[src]
                        .members
                        .iter()
                        .map(|m| rank[rows[m.0].main])
                        .max()
                        .unwrap()
                });
                let bottom = (late && last.is_none()).then_some(i32::MAX - d.target / stride);
                let size = if late {
                    (far - d.target) / stride
                } else {
                    first
                };
                let gaps = [(0, first), (first, size - first)]
                    .into_iter()
                    .flat_map(|(base, count)| {
                        (0..count.min(5))
                            .map(move |i| base + if count <= 5 { i } else { i * (count - 1) / 4 })
                    })
                    .map(|row| d.target + (row + 1) * stride - 1 - d.target / stride);
                for y in bottom
                    .into_iter()
                    .chain(std::iter::once(-1 - d.target))
                    .chain(gaps)
                {
                    // Insert the new turn into the already ordered taps.
                    // The departing side replaces its old destination tap.
                    let twin = [0, 1].map(|side| {
                        let b = &pair[side];
                        let taps = &b.taps[usize::from(side == src)..];
                        let split = taps.partition_point(|&t| t < y);
                        let mut points = Vec::with_capacity(taps.len() + 1);
                        points.extend_from_slice(&taps[..split]);
                        points.push(y);
                        points.extend_from_slice(&taps[split..]);
                        Bundle {
                            taps: points,
                            turn: y,
                            members: b.members.clone(),
                            target: b.target,
                            sign: b.sign,
                            ..Bundle::default()
                        }
                    });
                    extra.push(twin);
                }
            }
        }
        d.options.extend(extra);
    }
}

fn improve(
    groups: &mut Vec<Bundle>,
    initial: usize,
    rows: &[Row],
    links: &[Link],
    rank: &[i32],
    automatic: bool,
) {
    let mut entries = destinations(rows, links, rank);
    let mut score = initial;
    let mut best = None;
    // Seed the search with the old arrangement, then sweep by origin,
    // destination, and span in both directions. Retain only strict gains.
    // Long, interleaved returns get the two complementary seeds (target
    // and longest span first). The gap solver does the remaining work.
    let sparse = automatic
        && entries.len() > 6
        && entries
            .iter()
            .any(|d| d.last - d.target >= rank_stride(rows, links) * 6);
    for pass in 0..if automatic { 13 } else { 7 } {
        if sparse && !matches!(pass, 7 | 9) {
            continue;
        }
        if pass == 7 {
            add_turns(&mut entries, rows, links, rank, false);
            let stride = rank_stride(rows, links);
            for dest in &mut entries {
                dest.index_turns(stride);
            }
        }
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        match pass {
            0 => {
                for b in groups.iter() {
                    sides[usize::from(b.sign > 0)].push(b);
                }
            }
            1 | 8 => entries.sort_by_key(|d| d.last),
            2 | 7 => entries.sort_by_key(|d| d.target),
            3 | 9 => entries.sort_by_key(|d| -(d.last - d.target).abs()),
            4 | 10 => entries.sort_by_key(|d| -d.target),
            5 | 11 => entries.sort_by_key(|d| -d.last),
            _ => entries.sort_by_key(|d| (d.last - d.target).abs()),
        }
        let mut previous = usize::MAX;
        for it in 0..8 {
            for d in &entries {
                d.reinsert(&mut sides, pass == 7 && it == 0, pass >= 7);
            }
            let mut total = sides[0].iter().filter(|b| b.crosses_spine()).count();
            for list in &sides {
                for (i, outer) in list.iter().enumerate() {
                    total += list[..i]
                        .iter()
                        .map(|inner| outer.cuts(inner))
                        .sum::<usize>();
                }
            }
            // Remove equally good but unnecessary detours after seeding
            // the first nested layout, including its zero-crossing case.
            if pass == 7 && it == 0 {
                previous = total;
                continue;
            }
            if total < score {
                score = total;
                best = Some(sides.iter().flatten().copied().cloned().collect::<Vec<_>>());
            }
            if total == 0 || total >= previous {
                break;
            }
            previous = total;
        }
        if score == 0 {
            break;
        }
    }
    if let Some(mut better) = best {
        number_lanes(&mut better, true);
        *groups = better;
    }
}

// Equal crossing costs in both directions allow a rail to fill a gap
// below another without changing the chosen score.
fn number_lanes(groups: &mut [Bundle], compact: bool) {
    let mut occupied = vec![usize::MAX; groups.len() + 1];
    for i in 0..groups.len() {
        let b = &groups[i];
        let mut lane = 1;
        for c in &groups[..i] {
            if c.sign != b.sign || c.end() < b.start() || c.start() > b.end() {
                continue;
            }
            occupied[c.lane as usize] = i;
            if !compact || b.cuts(c) != c.cuts(b) {
                lane = lane.max(c.lane as usize + 1);
            }
        }
        while occupied[lane] == i {
            lane += 1;
        }
        groups[i].lane = lane as i32;
    }
}

#[derive(Clone)]
pub(super) struct Wire {
    pub points: Vec<Point>,
    pub label: Point,
    pub chain: Option<usize>,
    pub color: &'static str,
}

pub(super) fn wires(d: &Diagram, scene: &Scene, boxes: &[Bounds]) -> Vec<Option<Wire>> {
    match &scene.returns {
        Some(Routing::Network(network)) => network.clone(),
        Some(Routing::Spine(plan)) => spine_wires(d, &scene.links, boxes, plan),
        None => vec![],
    }
}

fn spine_wires(d: &Diagram, links: &[Link], boxes: &[Bounds], plan: &Plan) -> Vec<Option<Wire>> {
    let mut result: Vec<Option<Wire>> = (0..links.len()).map(|_| None).collect();
    // Leave a guard-sized gutter before the first through line on each side.
    let mut extent = [0; 2];
    for b in boxes {
        for (k, sign) in [-1, 1].into_iter().enumerate() {
            extent[k] = extent[k].max(sign * b.x + b.rx + 40);
        }
    }
    for (e, &(i, _, text)) in links.iter().enumerate() {
        if plan.lanes[e] != 0 && !text.is_empty() && d.nodes[i].kind != "decision" {
            let side = plan.lanes[e].signum();
            let x = &mut extent[usize::from(side > 0)];
            *x = (*x).max(side * boxes[i].x + boxes[i].rx + 156);
        }
    }
    // Several re-review loops can otherwise reserve outer gutters on both sides.
    let shared_gutter = plan
        .rows
        .iter()
        .filter(|r| r.retry.is_some())
        .nth(1)
        .is_some();
    for row in &plan.rows {
        if d.nodes[row.main].kind == "decision" {
            let b = boxes[row.main];
            for (k, sign) in [-1, 1].into_iter().enumerate() {
                extent[k] = extent[k].max(sign * b.x + b.rx + 210);
            }
        }
        if let Some(retry) = row.retry {
            let (i, j, text) = links[retry];
            let a = boxes[i];
            let b = boxes[j];
            let label = Label::new(&guard(text), 160).styled(&d.nodes[i], "arrow.");
            let label_width = label.w;
            // The return label must clear the approval stem and fit vertically.
            let clearance = if plan.refined {
                (label_width / 2 + 13).max(42)
            } else {
                (label_width / 2 + 28).max(57)
            };
            let inner = (shared_gutter || row.sign < 0)
                && b.x.abs() - b.rx >= clearance
                && a.x.abs() - a.rx >= clearance
                && a.y - a.ry - b.y - b.ry >= label.h + 8;
            let sign = if inner { -row.sign } else { row.sign };
            let start = a.x + sign * a.rx;
            let end = b.x + sign * b.rx;
            let x = if inner {
                sign * ((start * sign).max(end * sign) + if plan.refined { 6 } else { 18 })
            } else {
                sign * ((start * sign + label_width + 28).max(end * sign + 32))
            };
            let limit = &mut extent[usize::from(sign > 0)];
            *limit = (*limit).max(x * sign + PITCH);
            result[retry] = Some(Wire {
                points: vec![(start, a.y), (x, a.y), (x, b.y), (end, b.y)],
                label: if inner {
                    (x, (a.y - a.ry + b.y + b.ry) / 2)
                } else {
                    ((start + x) / 2, a.y)
                },
                chain: Some(retry),
                color: "#975027",
            });
        }
    }
    let mut used = vec![[false; 2]; d.nodes.len()];
    for (k, &(i, j, _)) in links.iter().enumerate() {
        if plan.chains[k].is_some() && d.nodes[i].kind == "decision" {
            let side = if plan.lanes[k] != 0 {
                plan.lanes[k]
            } else {
                boxes[j].x - boxes[i].x
            };
            used[i][usize::from(side > 0)] = true;
        }
    }
    let mut colors = BTreeMap::new();
    for row in &plan.rows {
        for &(k, exit) in &row.jumps {
            let (i, j, text) = links[k];
            let a = boxes[i];
            let b = boxes[j];
            let lane = plan.lanes[k];
            let sign = lane.signum();
            let rail_x = |l: i32| {
                l.signum()
                    * (extent[usize::from(l > 0)]
                        + PITCH * (l.abs() - i32::from(!plan.refined || shared_gutter)))
            };
            let rail = rail_x(lane);
            let turns = plan
                .bends
                .tracks
                .get(&k)
                .map(Vec::as_slice)
                .unwrap_or_default();
            let arrival = if turns.len() % 2 == 1 { -sign } else { sign };
            // A free side vertex accepts the wire directly. Otherwise
            // join the incoming stem, then end at the exact top vertex.
            let base = plan.bends.inner.get(&j).copied().unwrap_or(0);
            let top =
                base > 0 || d.nodes[j].kind == "decision" && used[j][usize::from(arrival > 0)];
            let (x, y) = if top {
                (
                    b.x,
                    b.y - b.ry - 22 - if base > 0 { base * PITCH + 16 } else { 0 },
                )
            } else {
                (b.x + arrival * b.rx, b.y)
            };
            let (mut points, label) = if exit == Exit::Down || row.retry.is_some() {
                let bottom = a.y + a.ry;
                let drop = Label::new(&guard(text), 160)
                    .styled(&d.nodes[i], "arrow.")
                    .h
                    + 34;
                // A three-way split can send the bottom exit back to the left.
                // Turn below that entire stack, clear of its incoming stem.
                let mut level = bottom + drop;
                if exit == Exit::Down
                    && let Some(&last) = row.sides[1].last()
                {
                    let tail = boxes[last];
                    let clearance = if d.nodes[last].kind == "end" { 66 } else { 22 };
                    level = level.max(tail.y + tail.ry + clearance);
                }
                (
                    vec![(a.x, bottom), (a.x, level), (rail, level)],
                    (a.x, bottom + drop / 2),
                )
            } else {
                let start = a.x + sign * a.rx;
                let guard_offset = if d.nodes[i].kind == "decision" {
                    if plan.refined {
                        Label::new(&guard(text), 160)
                            .styled(&d.nodes[i], "arrow.")
                            .w
                            / 2
                            + 10
                    } else {
                        86
                    }
                } else {
                    78
                };
                (
                    vec![(start, a.y), (rail, a.y)],
                    (
                        start + sign * guard_offset.min((rail - start).abs() / 2),
                        a.y,
                    ),
                )
            };
            let mut rail = rail;
            for &(other, before, offset) in turns {
                let next = boxes[before];
                let level = if offset < 0 {
                    next.y + next.ry - offset
                } else {
                    next.y - next.ry - offset
                };
                points.extend([(rail, level), (rail_x(other), level)]);
                rail = rail_x(other);
            }
            points.push((rail, y));
            points.push((x, y));
            if top {
                points.push((b.x, b.y - b.ry));
            }
            let color = [
                "#166687", "#975027", "#634aa6", "#10766a", "#a03f67", "#375fb1",
            ][(lane.unsigned_abs() as usize - 1) % 6];
            let chain = plan.chains[k].unwrap();
            result[k] = Some(Wire {
                points,
                label,
                chain: Some(chain),
                color,
            });
            colors.insert(chain, color);
        }
    }
    for (k, &(i, j, _)) in links.iter().enumerate() {
        let Some(chain) = plan.chains[k] else {
            let a = boxes[i];
            let b = boxes[j];
            let (start, end) = (a.y + a.ry, b.y - b.ry);
            if a.x == b.x && end > start {
                result[k] = Some(Wire {
                    points: vec![(a.x, start), (b.x, end)],
                    label: (a.x, start + 30.min((end - start) / 2)),
                    chain: None,
                    color: "#687f93",
                });
            }
            continue;
        };
        if result[k].is_some() {
            continue;
        }
        let a = boxes[i];
        let b = boxes[j];
        let (points, label) = if d.nodes[i].kind == "decision" && a.x != b.x {
            let start = a.x + (b.x - a.x).signum() * a.rx;
            (
                vec![(start, a.y), (b.x, a.y), (b.x, b.y - b.ry)],
                (
                    if plan.refined && !plan.secondary {
                        let need = Label::new(&guard(links[k].2), 160)
                            .styled(&d.nodes[i], "arrow.")
                            .w
                            / 2
                            + 12;
                        let distance = (b.x - start).abs();
                        start + (b.x - start).signum() * (distance / 2).max(need)
                    } else {
                        (start + b.x) / 2
                    },
                    a.y,
                ),
            )
        } else {
            let (start, end) = (a.y + a.ry, b.y - b.ry);
            let mid = (start + end) / 2;
            let mut path = vec![(a.x, start)];
            if a.x != b.x {
                path.extend([(a.x, mid), (b.x, mid)]);
            }
            path.push((b.x, end));
            (path, (a.x, mid))
        };
        result[k] = Some(Wire {
            points,
            label,
            chain: Some(chain),
            color: colors.get(&chain).copied().unwrap_or("#687f93"),
        });
    }
    if plan.refined {
        join_early(&mut result, links, &plan.lanes, extent);
    }
    result
}
// A feeder need not extend all the way to its tree's outermost rail.
// Turn early when it can meet a sibling in a clear inner strip. The
// upstream horizontal then crosses each intervening rail just once.
fn join_early(paths: &mut [Option<Wire>], links: &[Link], rails: &[i32], extent: [i32; 2]) {
    let mut lanes = Vec::new();
    let mut taps = Vec::new();
    let mut feeds = Vec::new();
    for (e, wire) in paths.iter().enumerate() {
        if rails[e] == 0 {
            continue;
        }
        let p = &wire.as_ref().unwrap().points;
        let i = usize::from(p[0].0 == p[1].0);
        let x = p[i + 1].0;
        if x.abs() > extent[usize::from(x > 0)] {
            feeds.push((e, i));
        }
        for v in p.windows(2) {
            let [(x, y), (u, z)] = [v[0], v[1]];
            if x == u {
                lanes.push((x, y.min(z), y.max(z)));
            } else {
                taps.push((y, x.min(u), x.max(u)));
            }
        }
    }
    // Once another branch follows a horizontal segment, keep its
    // owner in place. The original occupancy stays conservative.
    let mut fixed = vec![false; paths.len()];
    for (e, i) in feeds {
        if fixed[e] {
            continue;
        }
        let p = &paths[e].as_ref().unwrap().points;
        let (x, y) = p[i + 1];
        let sign = x.signum();
        let start = extent[usize::from(sign > 0)];
        let Some(inner) = lanes
            .iter()
            .filter_map(|&(u, lo, hi)| {
                (u * sign > 0 && u * sign < x.abs() && lo < y && y < hi).then_some(u.abs())
            })
            .min()
        else {
            continue;
        };
        let mut choice = None;
        let mut near = i32::MAX;
        for (k, wire) in paths.iter().enumerate() {
            if e == k || rails[k] == 0 || links[e].1 != links[k].1 {
                continue;
            }
            let other = &wire.as_ref().unwrap().points;
            if other.last() != p.last() {
                continue;
            }
            for (j, w) in other.windows(2).enumerate() {
                let [(u, z), (v, t)] = [w[0], w[1]];
                if z != t
                    || z == y
                    || u == x && z != p[i + 2].1
                    || !(p[i + 2].1.min(y)..=p[i + 2].1.max(y)).contains(&z)
                    || (y - z).abs() >= near
                    || u != x && v != x
                {
                    continue;
                }
                let lo = z.min(y);
                let hi = z.max(y);
                let mut d = inner - PITCH;
                while d >= start {
                    let a = sign * d;
                    if u.min(v) < a
                        && a < u.max(v)
                        && !lanes.iter().any(|&(r, l, h)| r == a && lo <= h && l <= hi)
                        && !taps
                            .iter()
                            .any(|&(row, l, h)| lo < row && row < hi && l <= a && a <= h)
                    {
                        // A sibling must lead in the same direction after the join.
                        if v == x && other.get(j + 2).is_none_or(|&(_, b)| b != p[i + 2].1) {
                            break;
                        }
                        // Sharing a busier horizontal can save a bridge
                        // yet cross more individual paths. Check the part
                        // between the earlier turn and the old vertical.
                        if v == x {
                            let count = |row| {
                                lanes
                                    .iter()
                                    .filter(|&&(r, l, h)| {
                                        a.min(x) < r && r < a.max(x) && l < row && row < h
                                    })
                                    .count()
                            };
                            if count(z) > count(y) {
                                break;
                            }
                        }
                        choice = Some((k, j, a, z));
                        near = (y - z).abs();
                        break;
                    }
                    d -= PITCH;
                }
            }
        }
        if let Some((k, j, a, z)) = choice {
            let mut points = p[..=i].to_vec();
            points.extend([(a, y), (a, z)]);
            points.extend_from_slice(&paths[k].as_ref().unwrap().points[j + 1..]);
            paths[e].as_mut().unwrap().points = points;
            lanes.push((a, z.min(y), z.max(y)));
            fixed[k] = true;
        }
    }
}

// Draw a dot only at a shared tail. A different destination always passes
// over the vertical wire with an insulated arc, never a junction.
pub(super) fn crossings(
    canvas: Option<&mut Canvas>,
    wires: &[Option<Wire>],
    links: &[Link],
) -> usize {
    // Index the horizontal segments once. Vertical segments only visit
    // rows in their span. A vertical ending on a shared horizontal leg
    // is a junction. Only strict interior intersections need bridges.
    let mut rows = Vec::with_capacity(wires.len());
    let mut joins = BTreeMap::<Point, usize>::new();
    let mut tails = BTreeMap::<(usize, Point), Vec<usize>>::new();
    let mut bridges = BTreeSet::new();
    for (i, a) in wires.iter().enumerate() {
        let Some(a) = a else { continue };
        for h in a.points.windows(2) {
            if h[0].1 == h[1].1 {
                rows.push((h[0].1, h[0].0, h[1].0, i));
            }
        }
        if canvas.is_none() || a.points.len() < 3 {
            continue;
        }
        // A common corner is symmetric, so compare each pair once. The
        // previous ordered scan painted the last horizontal wire's color.
        let end = *a.points.last().unwrap();
        let group = tails.entry((links[i].1, end)).or_default();
        for &j in group.iter() {
            let b = wires[j].as_ref().unwrap();
            for (u, v) in a.points.windows(2).rev().zip(b.points.windows(2).rev()) {
                if u[0] == v[0] {
                    continue;
                }
                if u[1] == end {
                    break;
                }
                if (u[0].1 == v[0].1 && (u[0].0 - u[1].0).signum() != (v[0].0 - v[1].0).signum())
                    || u[0].0 == v[0].0 && (u[0].1 - u[1].1).signum() != (v[0].1 - v[1].1).signum()
                {
                    joins.insert(u[1], i);
                }
                break;
            }
        }
        group.push(i);
    }
    rows.sort_unstable_by_key(|row| row.0);
    for (j, b) in wires.iter().enumerate() {
        let Some(b) = b else { continue };
        for v in b.points.windows(2) {
            if v[0].0 != v[1].0 || v[0].1 == v[1].1 {
                continue;
            }
            let x = v[0].0;
            let lo = v[0].1.min(v[1].1);
            let hi = v[0].1.max(v[1].1);
            let start = rows.partition_point(|row| row.0 < lo);
            for &(y, from, to, i) in &rows[start..] {
                if y > hi {
                    break;
                }
                if i == j {
                    continue;
                }
                if y == lo || y == hi {
                    if y == v[1].1
                        && from.min(to) < x
                        && x < from.max(to)
                        && canvas.is_some()
                        && links[i].1 == links[j].1
                        && wires[i].as_ref().unwrap().points.last() == b.points.last()
                    {
                        joins.insert((x, y), i.max(j));
                    }
                    continue;
                }
                if from.min(to) < x && x < from.max(to) {
                    // Count every horizontal wire, even at a shared site.
                    bridges.insert((x, y, i));
                } else if x == to
                    && canvas.is_some()
                    && links[i].1 == links[j].1
                    && wires[i].as_ref().unwrap().points.last() == b.points.last()
                {
                    let winner = joins.entry((x, y)).or_insert(i);
                    *winner = (*winner).max(i);
                }
            }
        }
    }
    let count = bridges.len();
    let Some(canvas) = canvas else { return count };
    // Size the bridge and its halo to the closest pair of tracks.
    let narrow = bridges
        .iter()
        .map(|b| b.0)
        .chain(joins.keys().map(|&(x, _)| x))
        .collect::<BTreeSet<_>>();
    let gap = narrow
        .iter()
        .zip(narrow.iter().skip(1))
        .map(|(&x, &y)| y - x)
        .min()
        .unwrap_or(16);
    let dot = if gap < 8 { 3 } else { 4 };
    for ((x, y), i) in joins {
        let color = wires[i].as_ref().unwrap().color;
        write!(canvas.body,r#"<circle data-flow-join="{x} {y}" cx="{x}" cy="{y}" r="{dot}" fill="{color}" pointer-events="none"/>"#).unwrap();
    }
    let mut previous = None;
    for (x, y, i) in bridges {
        if previous != Some((x, y)) {
            previous = Some((x, y));
            let color = wires[i].as_ref().unwrap().color;
            let (radius, halo) = match gap {
                ..10 => (3, 4),
                10..12 => (4, 4),
                12..16 => (5, 6),
                _ => (7, 6),
            };
            write!(canvas.body,r##"<g data-flow-bridge="{x} {y}" data-over="{i}" transform="translate({x} {y})" pointer-events="none"><path d="M-{radius} 0H{radius}" stroke="#fff" stroke-width="4"/><path d="M-{radius} 0Q0 -{} {radius} 0" fill="none" stroke="#fff" stroke-width="{}"/><path d="M-{radius} 0Q0 -{} {radius} 0" fill="none" stroke="{color}" stroke-width="2.2"/></g>"##,2*radius,halo,2*radius).unwrap();
        }
    }
    count
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn early_join_keeps_both_ports_and_stops_at_obstacles() {
        let make = |points| {
            Some(Wire {
                points,
                label: (0, 0),
                chain: None,
                color: "#012",
            })
        };
        let mut paths = vec![
            make(vec![(10, 100), (136, 100), (136, 0), (10, 0)]),
            make(vec![(10, 200), (136, 200), (136, 0), (10, 0)]),
            make(vec![(10, 240), (118, 240), (118, 50), (10, 50)]),
        ];
        let links = [(1, 0, ""), (2, 0, ""), (3, 4, "")];
        let mut distinct = paths.clone();
        join_early(
            &mut distinct,
            &[(1, 0, ""), (2, 5, ""), (3, 4, "")],
            &[3, 3, 2],
            [100; 2],
        );
        assert_eq!(
            distinct[1].as_ref().unwrap().points,
            paths[1].as_ref().unwrap().points
        );
        let mut blocked = paths.clone();
        blocked[2].as_mut().unwrap().points[2..].copy_from_slice(&[(118, 150), (10, 150)]);
        join_early(&mut blocked, &links, &[3, 3, 2], [100; 2]);
        assert_eq!(
            blocked[1].as_ref().unwrap().points,
            paths[1].as_ref().unwrap().points
        );
        assert_eq!(crossings(None, &paths, &links), 2);
        join_early(&mut paths, &links, &[3, 3, 2], [100; 2]);
        assert_eq!(
            paths[1].as_ref().unwrap().points,
            [
                (10, 200),
                (100, 200),
                (100, 100),
                (136, 100),
                (136, 0),
                (10, 0)
            ]
        );
        let mut canvas = Canvas::default();
        assert_eq!(crossings(Some(&mut canvas), &paths, &links), 2);
        assert_eq!(canvas.body.matches("data-flow-bridge=").count(), 1);
        assert!(canvas.body.contains(r#"data-flow-join="100 100""#));
    }

    #[test]
    fn progressive_render_and_renames_match_a_fresh_layout() {
        let mut source = String::from(
            "flow \"Review\" {\ndirection down\nstart s \"Start\"\ntask edit \"Edit\"\nend done \"Done\"\n",
        );
        for i in 0..10 {
            writeln!(source, "decision g{i} \"Review {i}\"").unwrap();
        }
        source.push_str("s -> edit\nedit -> g0\n");
        for i in 0..10 {
            let to = if i == 9 {
                "done".to_string()
            } else {
                format!("g{}", i + 1)
            };
            let back = if i < 3 {
                "edit".to_string()
            } else {
                format!("g{}", i - 3)
            };
            writeln!(
                source,
                "g{i} -> {to} when \"승인\"\ng{i} -> {back} when \"반려\""
            )
            .unwrap();
        }
        source.push_str("require done after g0\n}");
        let d = parse(&source).unwrap();
        let initial = render_preview(&d, false);
        assert!(initial.contains("Review 8"));
        LAST.with_borrow(|entry| assert!(entry.as_ref().unwrap().pending.is_some()));
        let finished = render(&d);
        LAST.with_borrow(|entry| assert!(entry.as_ref().unwrap().pending.is_none()));
        for text in [
            source.clone(),
            source.replace("Review 8", "Review B"),
            source.replace("Review 8", "A much longer department and workflow name"),
            source.replace("g8 -> g5", "g8 -> g2"),
            source.replace("반려", "수정 후 다시 제출"),
        ] {
            let d = parse(&text).unwrap();
            let reused = render(&d);
            LAST.take();
            assert_eq!(reused, render(&d));
        }
        LAST.take();
        assert_eq!(finished, render(&d));
    }
}
