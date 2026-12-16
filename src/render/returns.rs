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
    fn tap(&self, rank: &[i32], from: usize) -> i32 {
        rank[self.main] + if from == self.main { 1 } else { 2 }
    }
}

pub(super) enum Routing {
    Spine(Plan),
    Network(Vec<Option<Wire>>),
}

pub(super) fn layout(
    d: &Diagram,
    links: &[Link],
    boxes: &mut [Bounds],
    spacing: &[i32],
) -> Option<Routing> {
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
        if let Some(mut wires) = lanes::plan(d, links, &mut candidate, limit) {
            boxes.copy_from_slice(&candidate);
            compact::pack(d, links, boxes, &mut wires);
            return Some(Routing::Network(wires));
        }
    }
    let mut plan = spine?;
    if movable && plan.rows.len() > 3 {
        let mut wires = spine_wires(d, links, boxes, &plan);
        compact::pack(d, links, boxes, &mut wires);
        if !plan.secondary && wires.iter().all(Option::is_some) {
            weave::refine(&mut plan, d, links, boxes, spacing, &mut wires);
        }
        return Some(Routing::Network(wires));
    }
    Some(Routing::Spine(plan))
}

pub(super) struct Plan {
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
                compact::pack(d, links, &mut packed, &mut wires);
                if distance(&packed) < distance(boxes) {
                    boxes.copy_from_slice(&packed);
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
                y += count * PITCH + 24;
            }
            let b = &mut boxes[i];
            b.x = 0;
            b.y = y + b.ry;
            let top = b.y + b.ry;
            let mut advance = top + spacing[i].max(38) + 36;
            if d.nodes[i].kind == "end" {
                advance = advance.max(top + 90);
            }
            for (side, sign) in row.sides.iter().zip([row.sign, -1]) {
                let mut offset = top + 22;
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
#[derive(Default)]
struct Bends {
    gaps: BTreeMap<usize, i32>,
    // For each route that changes sides: the destination rail, the node
    // below the horizontal leg and the distance above its top.
    tracks: BTreeMap<usize, Vec<(i32, usize, i32)>>,
}

#[derive(Default, Clone)]
struct Bundle {
    // A virtual coordinate orders entries to a diamond before its exit,
    // then the corrections on that row. No pixel or text-width guesses.
    target: i32,
    // Zero stays on one side. Negative ranks go above the start, positive
    // ranks cross the spine in a reserved gap between consecutive rows.
    turn: i32,
    taps: Vec<i32>,
    members: Vec<(usize, usize, Exit)>,
    fixed: i32,
    sign: i32,
    lane: i32,
}

impl Bundle {
    fn start(&self) -> i32 {
        self.taps[0]
    }
    fn end(&self) -> i32 {
        self.taps[self.taps.len() - 1]
    }

    // Only the outer rail's horizontal legs cut across the inner rail.
    fn cuts(&self, inner: &Self) -> usize {
        self.taps
            .iter()
            .filter(|&&t| inner.start() < t && t < inner.end())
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
    let stride = links.len().max(rows.len()) as i32 + 4;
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
            bundle.taps.push(row.tap(&rank, from));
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
    let stride = links.len().max(rows.len()) as i32 + 4;
    let mut bends = Bends::default();
    let mut tracks: Vec<_> = best
        .iter()
        .filter(|b| b.turn != 0 && !b.taps.contains(&b.target))
        .collect();
    tracks.sort_by_key(|b| b.turn);
    let mut caps = 0;
    let mut heights = BTreeMap::new();
    for b in tracks.iter().rev() {
        let pos = b.turn;
        let next = best
            .iter()
            .find(|a| a.target == b.target && a.sign != b.sign && a.taps.contains(&pos))
            .unwrap();
        let lane = next.sign * next.lane;
        let (node, offset) = if pos < 0 {
            // Clear the start marker above the first box.
            caps += 1;
            (rows[0].main, 48 + caps * PITCH)
        } else {
            let node = rows[(pos / stride + 1) as usize].main;
            let count = bends.gaps.entry(node).or_default();
            *count += 1;
            (node, 24 + *count * PITCH)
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
}

impl Destination {
    fn reinsert<'a>(&'a self, sides: &mut [Vec<&'a Bundle>; 2], top: bool) {
        for list in sides.iter_mut() {
            list.retain(|b| b.target != self.target);
        }
        let (_, pair, positions) = self.best_pair(top, |side, b, _| b.best_slot(&sides[side]));
        for i in 0..2 {
            if !pair[i].members.is_empty() || pair[i].turn != 0 {
                sides[i].insert(positions[i], &pair[i]);
            }
        }
    }
    fn best_pair(
        &self,
        top: bool,
        mut slot: impl FnMut(usize, &Bundle, usize) -> (usize, usize),
    ) -> (usize, &[Bundle; 2], [usize; 2]) {
        let mut price = (usize::MAX, usize::MAX);
        let mut choice = (&self.options[0], [0, 0]);
        for pair in &self.options {
            // A track between two rows crosses the approval spine once.
            let extra = usize::from(pair[0].turn > 0);
            if extra >= price.0 && !top {
                continue;
            }
            let limit = price.0.saturating_add(1) - extra;
            let left = slot(0, &pair[0], limit);
            if left.0 + extra > price.0 {
                continue;
            }
            let right = slot(1, &pair[1], limit - left.0);
            let cost = (
                left.0 + right.0 + extra,
                usize::from((pair[0].turn < 0) != top),
            );
            if cost < price {
                price = cost;
                choice = (pair, [left.1, right.1]);
                if price == (0, 0) {
                    break;
                }
            }
        }
        (price.0, choice.0, choice.1)
    }
}

// A destination may have one shared tail on each side. Enumerate every
// partition of up to five movable returns. Above that, split in row
// order at bounded quantiles to avoid exponential work in the editor.
fn destinations(rows: &[Row], links: &[Link], rank: &[i32]) -> Vec<Destination> {
    let mut entries = BTreeMap::<i32, Vec<_>>::new();
    for (r, row) in rows.iter().enumerate() {
        for &(edge, exit) in &row.jumps {
            let (from, to, _) = links[edge];
            entries.entry(rank[to]).or_default().push((
                row.tap(rank, from),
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
            }
        })
        .collect()
}

// Try either end of a shared return on the opposite side. Earlier
// destinations take the lower top tracks so alternating pairs nest.
// Sample at most five internal gaps between the target and nearest source.
fn add_turns(entries: &mut [Destination], rows: &[Row], links: &[Link], rank: &[i32]) {
    let stride = links.len().max(rows.len()) as i32 + 4;
    for d in entries {
        let mut extra = vec![];
        for pair in &d.options {
            for src in 0..2 {
                let Some(end) = pair[src].members.iter().map(|m| rank[rows[m.0].main]).min() else {
                    continue;
                };
                if end <= d.target {
                    continue;
                }
                let size = (end - d.target) / stride;
                let gaps = (0..size.min(5)).map(|i| {
                    let row = if size <= 5 { i } else { i * (size - 1) / 4 };
                    d.target + (row + 1) * stride - 1 - d.target / stride
                });
                for y in std::iter::once(-1 - d.target).chain(gaps) {
                    let mut twin = pair.clone();
                    twin[src].taps.retain(|&t| t != d.target);
                    for rail in &mut twin {
                        rail.taps.push(y);
                        rail.taps.sort_unstable();
                        rail.turn = y;
                    }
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
    for pass in 0..if automatic { 13 } else { 7 } {
        if pass == 7 {
            add_turns(&mut entries, rows, links, rank);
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
                d.reinsert(&mut sides, pass == 7 && it == 0);
            }
            let mut total = sides[0].iter().filter(|b| b.turn > 0).count();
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
            let sign = row.sign;
            let start = a.x + sign * a.rx;
            let end = b.x + sign * b.rx;
            let label_width = Label::new(&guard(text), 160)
                .styled(&d.nodes[i], "arrow.")
                .w;
            let x = sign * ((start * sign + label_width + 28).max(end * sign + 32));
            let limit = &mut extent[usize::from(sign > 0)];
            *limit = (*limit).max(x * sign + PITCH);
            result[retry] = Some(Wire {
                points: vec![(start, a.y), (x, a.y), (x, b.y), (end, b.y)],
                label: ((start + x) / 2, a.y),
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
            let rail_x = |l: i32| l.signum() * (extent[usize::from(l > 0)] + PITCH * (l.abs() - 1));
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
            let top = d.nodes[j].kind == "decision" && used[j][usize::from(arrival > 0)];
            let (x, y) = if top {
                (b.x, b.y - b.ry - 22)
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
                    86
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
                let level = next.y - next.ry - offset;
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
                ((start + b.x) / 2, a.y),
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
    result
}

// Draw a dot only at a shared tail. A different destination always passes
// over the vertical wire with an insulated arc, never a junction.
pub(super) fn crossings(
    canvas: Option<&mut Canvas>,
    wires: &[Option<Wire>],
    links: &[Link],
) -> usize {
    let mut joins = BTreeMap::new();
    let mut bridges = BTreeSet::new();
    for (i, a) in wires.iter().enumerate() {
        let Some(a) = a else {
            continue;
        };
        for (j, b) in wires.iter().enumerate() {
            let Some(b) = b else {
                continue;
            };
            if i == j {
                continue;
            }
            if links[i].1 == links[j].1 && a.points.last() == b.points.last() {
                // Two branches entering a horizontal tail from opposite
                // directions meet at the same corner, not a strict crossing.
                for (u, v) in a.points.windows(2).rev().zip(b.points.windows(2).rev()) {
                    if u[0] == v[0] {
                        continue;
                    }
                    if u[1] == *a.points.last().unwrap() {
                        break;
                    }
                    if (u[0].1 == v[0].1
                        && (u[0].0 - u[1].0).signum() != (v[0].0 - v[1].0).signum())
                        || u[0].0 == v[0].0
                            && (u[0].1 - u[1].1).signum() != (v[0].1 - v[1].1).signum()
                    {
                        joins.insert(u[1], a.color);
                    }
                    break;
                }
            }
            for h in a.points.windows(2).filter(|h| h[0].1 == h[1].1) {
                let y = h[0].1;
                for v in b.points.windows(2).filter(|v| v[0].0 == v[1].0) {
                    let x = v[0].0;
                    if !(v[0].1.min(v[1].1) < y && y < v[0].1.max(v[1].1)) {
                        continue;
                    }
                    if h[1].0 == x && links[i].1 == links[j].1 && a.points.last() == b.points.last()
                    {
                        joins.insert((x, y), a.color);
                    } else if h[0].0.min(h[1].0) < x && x < h[0].0.max(h[1].0) {
                        bridges.insert((x, y, i, a.color));
                    }
                }
            }
        }
    }
    let count = bridges.len();
    let Some(canvas) = canvas else { return count };
    for ((x, y), color) in joins {
        write!(canvas.body,r#"<circle data-flow-join="{x} {y}" cx="{x}" cy="{y}" r="4" fill="{color}" pointer-events="none"/>"#).unwrap();
    }
    let mut seen = BTreeSet::new();
    for (x, y, i, color) in bridges {
        if seen.insert((x, y)) {
            write!(canvas.body,r##"<g data-flow-bridge="{x} {y}" data-over="{i}" transform="translate({x} {y})" pointer-events="none"><path d="M-7 0H7" stroke="#fff" stroke-width="4"/><path d="M-7 0Q0 -14 7 0" fill="none" stroke="#fff" stroke-width="6"/><path d="M-7 0Q0 -14 7 0" fill="none" stroke="{color}" stroke-width="2.2"/></g>"##).unwrap();
        }
    }
    count
}
