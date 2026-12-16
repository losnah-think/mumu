//! Dense approvals use the same real endpoints as the source graph. A correction
//! stays beside its gate. Only wires returning to the same node share a rail.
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

pub(super) struct Plan {
    rows: Vec<Row>,
    lanes: Vec<i32>,
    band: Option<Band>,
    chains: Vec<Option<usize>>,
}

impl Plan {
    pub(super) fn new(d: &Diagram, links: &[Link]) -> Option<Self> {
        if !activity::enabled(d) {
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
            let base = rows.len();
            let mut current = root;
            loop {
                seen[current] = true;
                rows.push(Row {
                    main: current,
                    sides: Default::default(),
                    jumps: vec![],
                    sign: 1,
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
        if rows.iter().map(|r| r.jumps.len()).sum::<usize>() < 5
            && rows.iter().flat_map(|r| &r.jumps).all(|&(k, _)| {
                let j = links[k].1;
                d.nodes[j].kind != "decision" && targets.insert(j)
            })
        {
            return None;
        }
        let (lanes, band) = allocate(&mut rows, links, d);
        Some(Self {
            rows,
            lanes,
            band,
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

    pub(super) fn place(&self, d: &Diagram, links: &[Link], boxes: &mut [Bounds], spacing: &[i32]) {
        let column = self.column(d, links, boxes);
        let mut y = 0;
        for row in &self.rows {
            let i = row.main;
            if let Some(band) = &self.band
                && band.before == i
            {
                y += band.tracks.len() as i32 * PITCH + 24;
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
struct Band {
    before: usize,
    // Edge -> (lane on the destination side, distance above the next gate)
    tracks: BTreeMap<usize, (i32, i32)>,
}

#[derive(Default, Clone)]
struct Bundle {
    // A virtual coordinate orders entries to a diamond before its exit,
    // then the corrections on that row. No pixel or text-width guesses.
    target: i32,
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
        if self.members.is_empty() {
            return (0, 0);
        }
        let mut cost: usize = rails.iter().map(|r| r.cuts(self)).sum();
        let mut best = (cost, 0);
        for (i, r) in rails.iter().enumerate() {
            cost = cost - r.cuts(self) + self.cuts(r);
            if cost < best.0 {
                best = (cost, i + 1);
            }
        }
        best
    }
}

fn allocate(rows: &mut [Row], links: &[Link], d: &Diagram) -> (Vec<i32>, Option<Band>) {
    let n = d.nodes.len();
    // Leave enough virtual positions between rows for one track per edge.
    let stride = links.len() as i32 + 4;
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
    let mut groups: Vec<_> = groups.into_values().collect();
    for b in &mut groups {
        b.taps.sort_unstable();
    }
    let mut best = groups.clone();
    let original = assign(&mut best);
    let score = if original > 0 {
        improve(&mut best, original, rows, links, &rank)
    } else {
        0
    };
    let mut band = None;
    // When many independent returns alternate, keeping every path on one
    // side forces a quadratic number of crossings. Try changing sides in
    // the busiest gap, in reverse destination order. Accept the alternative
    // only if its actual intersection cost (including the spine) is lower.
    if original >= 6 && score > 1 && d.nodes.iter().all(|n| n.pos.is_none()) {
        let can_split = |b: &Bundle, cut: i32| {
            b.fixed == 0
                && b.taps.len() == 2
                && b.start() < cut
                && cut <= b.end()
                && rank[links[b.members[0].1].1] == b.start()
        };
        let gap = rows
            .windows(2)
            .filter(|w| {
                links
                    .iter()
                    .any(|&(i, j, _)| i == w[0].main && j == w[1].main)
            })
            .map(|w| w[1].main)
            .max_by_key(|&i| groups.iter().filter(|g| can_split(g, rank[i])).count());
        if let Some(before) = gap {
            let cut = rank[before];
            let mut split = vec![];
            groups.sort_by_key(|b| b.start());
            for b in &mut groups {
                if !can_split(b, cut) {
                    continue;
                }
                let turn = cut - 1 - split.len() as i32;
                split.push(Bundle {
                    taps: vec![b.start(), turn],
                    members: b.members.clone(),
                    fixed: -1,
                    ..Bundle::default()
                });
                b.taps[0] = turn;
                b.fixed = 1;
            }
            let count = split.len();
            if count > 0 && count < score {
                // The destination half is the only forced left segment
                // of an otherwise rightward, single-return branch.
                groups.extend(split);
                if assign(&mut groups) + count < score {
                    let mut tracks = BTreeMap::new();
                    groups.retain(|b| {
                        if b.fixed == -1 && b.members.len() == 1 && b.members[0].2 == Exit::Right {
                            tracks.insert(b.members[0].1, (-b.lane, 24 + (cut - b.end()) * PITCH));
                            false
                        } else {
                            true
                        }
                    });
                    best = groups;
                    band = Some(Band { before, tracks });
                }
            }
        }
    }
    let mut lanes = vec![0; links.len()];
    for b in best {
        for (r, edge, exit) in b.members {
            lanes[edge] = b.sign * b.lane;
            if exit == Exit::Right {
                rows[r].sign = b.sign;
            }
        }
    }
    (lanes, band)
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
}

impl Destination {
    fn reinsert<'a>(&'a self, sides: &mut [Vec<&'a Bundle>; 2]) {
        for list in sides.iter_mut() {
            list.retain(|b| b.target != self.target);
        }
        let mut price = usize::MAX;
        let mut choice = (&self.options[0], [0, 0]);
        for pair in &self.options {
            let left = pair[0].best_slot(&sides[0]);
            let right = pair[1].best_slot(&sides[1]);
            if left.0 + right.0 < price {
                price = left.0 + right.0;
                choice = (pair, [left.1, right.1]);
                if price == 0 {
                    break;
                }
            }
        }
        let (pair, positions) = choice;
        for i in 0..2 {
            if !pair[i].members.is_empty() {
                sides[i].insert(positions[i], &pair[i]);
            }
        }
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
            }
        })
        .collect()
}

fn improve(
    groups: &mut Vec<Bundle>,
    initial: usize,
    rows: &[Row],
    links: &[Link],
    rank: &[i32],
) -> usize {
    let mut entries = destinations(rows, links, rank);
    let mut score = initial;
    let mut best = None;
    // Seed the search with the old arrangement, then sweep by origin,
    // destination, and span in both directions. Retain only strict gains.
    for pass in 0..7 {
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        match pass {
            0 => {
                for b in groups.iter() {
                    sides[usize::from(b.sign > 0)].push(b);
                }
            }
            1 => entries.sort_by_key(|d| d.last),
            2 => entries.sort_by_key(|d| d.target),
            3 => entries.sort_by_key(|d| -(d.last - d.target).abs()),
            4 => entries.sort_by_key(|d| -d.target),
            5 => entries.sort_by_key(|d| -d.last),
            _ => entries.sort_by_key(|d| (d.last - d.target).abs()),
        }
        let mut previous = usize::MAX;
        for _ in 0..8 {
            for d in &entries {
                d.reinsert(&mut sides);
            }
            let mut total = 0;
            for list in &sides {
                for (i, outer) in list.iter().enumerate() {
                    total += list[..i]
                        .iter()
                        .map(|inner| outer.cuts(inner))
                        .sum::<usize>();
                }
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
    score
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

pub(super) struct Wire {
    pub points: Vec<Point>,
    pub label: Point,
    pub chain: Option<usize>,
    pub color: &'static str,
}

pub(super) fn wires(d: &Diagram, scene: &Scene, boxes: &[Bounds]) -> Vec<Option<Wire>> {
    let links = &scene.links;
    let Some(plan) = &scene.returns else {
        return vec![];
    };
    let mut result: Vec<Option<Wire>> = (0..links.len()).map(|_| None).collect();
    // Leave a guard-sized gutter before the first through line on each side.
    let mut extent = [0; 2];
    for (i, b) in boxes.iter().enumerate() {
        for (k, sign) in [-1, 1].into_iter().enumerate() {
            let margin = if d.nodes[i].kind == "decision" {
                210
            } else {
                40
            };
            extent[k] = extent[k].max(sign * b.x + b.rx + margin);
        }
    }
    for (e, &(i, _, text)) in links.iter().enumerate() {
        if plan.lanes[e] != 0 && !text.is_empty() && d.nodes[i].kind != "decision" {
            let side = plan.lanes[e].signum();
            let x = &mut extent[usize::from(side > 0)];
            *x = (*x).max(side * boxes[i].x + boxes[i].rx + 156);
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
            let turn = plan.band.as_ref().and_then(|band| {
                let &(other, offset) = band.tracks.get(&k)?;
                let next = boxes[band.before];
                Some((rail_x(other), next.y - next.ry - offset))
            });
            let arrival = if turn.is_some() { -sign } else { sign };
            // A free side vertex accepts the wire directly. Otherwise
            // join the incoming stem, then end at the exact top vertex.
            let top = d.nodes[j].kind == "decision" && used[j][usize::from(arrival > 0)];
            let (x, y) = if top {
                (b.x, b.y - b.ry - 22)
            } else {
                (b.x + arrival * b.rx, b.y)
            };
            let (mut points, label) = if exit == Exit::Down {
                let bottom = a.y + a.ry;
                let drop = Label::new(&guard(text), 160)
                    .styled(&d.nodes[i], "arrow.")
                    .h
                    + 34;
                (
                    vec![(a.x, bottom), (a.x, bottom + drop), (rail, bottom + drop)],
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
            if let Some((other, level)) = turn {
                points.extend([(rail, level), (other, level), (other, y)]);
            } else {
                points.push((rail, y));
            }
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
        let (points, label) = if d.nodes[i].kind == "decision" {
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
pub(super) fn crossings(canvas: &mut Canvas, wires: &[Option<Wire>], links: &[Link]) {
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
    for ((x, y), color) in joins {
        write!(canvas.body,r#"<circle data-flow-join="{x} {y}" cx="{x}" cy="{y}" r="4" fill="{color}" pointer-events="none"/>"#).unwrap();
    }
    let mut seen = BTreeSet::new();
    for (x, y, i, color) in bridges {
        if seen.insert((x, y)) {
            write!(canvas.body,r##"<g data-flow-bridge="{x} {y}" data-over="{i}" transform="translate({x} {y})" pointer-events="none"><path d="M-7 0H7" stroke="#fff" stroke-width="4"/><path d="M-7 0Q0 -14 7 0" fill="none" stroke="#fff" stroke-width="6"/><path d="M-7 0Q0 -14 7 0" fill="none" stroke="{color}" stroke-width="2.2"/></g>"##).unwrap();
        }
    }
}
