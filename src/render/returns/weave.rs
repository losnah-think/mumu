//! Reroute a shared return through several free gaps along the approval spine.
//! Each intervening segment can use a different depth on its side of the spine.
use super::*;

// Vertical rank, forced side (zero is free), and original row, edge and exit.
pub(super) type Pin = (i32, i32, (usize, usize, Exit));

// Count one physical intersection per crossing of two rails, including
// every internal change of side. Both outside caps miss the spine.
fn cost(rails: &[Bundle]) -> usize {
    let mut total = 0;
    for (i, b) in rails.iter().enumerate() {
        total += b.spine_cost();
        for a in &rails[..i] {
            if a.sign == b.sign {
                total += b.cuts(a);
            }
        }
    }
    total
}

mod slots;
pub(super) use slots::Grid;
use slots::Index;

// One scratch area per layout. A new query overwrites every populated
// entry, including when the next destination spans fewer rows.
#[derive(Default)]
struct Sweep {
    ys: Vec<i32>,
    ends: Vec<usize>,
    active: Vec<[u64; 2]>,
    bound: Vec<[usize; 2]>,
    states: Vec<[(usize, usize, usize); 2]>,
}
fn indexes<'a>(
    grid: &'a Grid,
    sides: &[Vec<&Bundle>; 2],
    [a, b]: &'a mut [Vec<slots::Slice>; 2],
) -> [Index<'a>; 2] {
    [
        Index::new(grid, &sides[0], a),
        Index::new(grid, &sides[1], b),
    ]
}
impl Destination {
    // In the seed only direct returns, one turn and the top cap are offered.
    pub(super) fn index_turns(&mut self, stride: i32) {
        let mut pts = vec![-1 - self.target, self.target];
        pts.extend(self.pins.iter().map(|p| p.0));
        pts.extend(
            self.options
                .iter()
                .map(|pair| pair[0].turn)
                .filter(|&t| t > 0 && t < BOTTOM),
        );
        pts.sort_unstable();
        pts.dedup();
        self.query = Grid::new(pts, stride);
    }
    pub(super) fn reinsert<'a>(&'a self, sides: &mut [Vec<&'a Bundle>; 2], top: bool, turns: bool) {
        for list in sides.iter_mut() {
            list.retain(|b| b.target != self.target);
        }
        let (_, pair, positions) = if turns {
            let mut buffers = Default::default();
            let look = indexes(&self.query, sides, &mut buffers);
            self.best_pair(top, |side, b, limit| {
                look[side].pair(b, &sides[side], limit)
            })
        } else {
            self.best_pair(top, |side, b, _| b.best_slot(&sides[side]))
        };
        for i in 0..2 {
            if !pair[i].members.is_empty() || pair[i].turn != 0 {
                sides[i].insert(positions[i], &pair[i]);
            }
        }
    }

    fn route(
        &self,
        rails: &mut Vec<Bundle>,
        stride: i32,
        pass: usize,
        slices: &mut [Vec<slots::Slice>; 2],
        scratch: &mut Sweep,
    ) {
        rails.retain(|b| b.target != self.target);
        let left = rails.partition_point(|b| b.sign < 0);
        let sides: [Vec<_>; 2] = [&rails[..left], &rails[left..]].map(|rs| rs.iter().collect());
        let look = indexes(&self.query, &sides, slices);
        let (cost, pair, positions) = self.best_pair(false, |side, b, limit| {
            look[side].pair(b, &sides[side], limit)
        });

        // Sometimes take a tie to expose different options for neighbouring routes.
        let limit = cost + usize::from(pass % 4 < 2);
        let mut insert = if limit > 1 {
            self.switches::<false>(&sides, stride, (pass, &[], 1), limit, Some(&look), scratch)
        } else {
            vec![]
        };
        if insert.is_empty() {
            for (b, slot) in pair.iter().zip(positions) {
                if b.turn != 0 || !b.members.is_empty() {
                    insert.push((b.clone(), slot));
                }
            }
        }
        Self::insert(rails, left, insert);
    }

    fn insert(rails: &mut Vec<Bundle>, left: usize, mut insert: Vec<(Bundle, usize)>) {
        // All negatives precede the positives. Segments on the same side have
        // disjoint spans and can be inserted from the outside in.
        insert.sort_by_key(|(b, slot)| std::cmp::Reverse((b.sign, *slot)));
        for (b, slot) in insert {
            rails.insert(if b.sign < 0 { slot } else { left + slot }, b);
        }
    }

    fn switches<const WEIGHTED: bool>(
        &self,
        sides: &[Vec<&Bundle>; 2],
        stride: i32,
        (pass, rails, scale): (usize, &[Bundle], usize),
        limit: usize,
        lookup: Option<&[Index; 2]>,
        scratch: &mut Sweep,
    ) -> Vec<(Bundle, usize)> {
        // Sample different gaps on successive passes in very large drawings.
        let span = (self.last - self.target) / stride;
        let samples = span.min(if lookup.is_none() {
            24
        } else if pass % 4 == 3 {
            29
        } else {
            16
        });
        // A return may approach its destination from above. Try a cap over
        // the start and gaps before the destination, then move monotonically
        // toward the last source so the route cannot cross itself.
        let ys = &mut scratch.ys;
        ys.clear();
        ys.push(-1 - self.target);
        let count = self.target / stride;
        let prefix = count.min(if lookup.is_none() { 9 } else { 5 });
        for i in 0..prefix {
            let gap = if count == prefix {
                i
            } else {
                (i * count + pass as i32 % prefix) / prefix
            };
            ys.push((gap + 1) * stride - 1 - count);
        }
        let mut root = ys.len();
        ys.push(self.target);
        for i in 0..samples {
            let row = if span == samples {
                i
            } else {
                (i * (span - 1) + pass as i32 % (samples - 1)) / (samples - 1)
            };
            ys.push(self.target + (row + 1) * stride - 1 - self.target / stride);
        }
        // Incoming returns can join the vertical approval above the gate.
        // Sample both sides of that junction, but never turn across this
        // return's own incoming stem. The final sweep tries both orders.
        let step = 1 + count;
        let taken = ys.len();
        for a in root + 1..taken {
            let t = ys[a] / stride * stride + step;
            if t <= self.target + stride / 2 {
                continue;
            }
            if lookup.is_none() || pass % 4 == 3 {
                ys.push(t);
            } else if pass % 4 == 1 {
                ys[a] = t;
            }
        }
        if ys.len() != taken {
            ys.sort_unstable();
        }
        // Also try the opposite ordering where several routes change
        // sides in one gap. Reserve disjoint ranks for the two orders.
        if lookup.is_none() {
            // In the final sweeps we keep other destinations fixed.
            // Adjacent free ranks allow a turn on either side of a busy
            // track without sharing its horizontal segment.
            let busy: BTreeSet<_> = sides
                .iter()
                .flatten()
                .map(|b| b.turn)
                .filter(|&v| v > 0 && v < self.last)
                .collect();
            if busy.len() > 128 {
                return vec![];
            }
            for &v in &busy {
                ys.extend([v - 1, v + 1].into_iter().filter(|y| {
                    y % stride >= 1
                        && (y % stride < stride / 2 || y % stride > stride / 2 + 2)
                        && *y < self.last
                }));
            }
            ys.sort_unstable();
            ys.dedup();
            ys.retain(|y| !busy.contains(y));
            root = ys.partition_point(|&y| y < self.target);
        } else if let Some(extra) = self.early {
            for rail in sides.iter().flatten() {
                if self.target < rail.turn && rail.turn < self.last {
                    let early = (rail.turn / stride) * stride + extra;
                    if early > self.target && early < self.last {
                        ys.push(early);
                    }
                }
            }
            ys.sort_unstable();
            ys.dedup();
        }
        ys.push(self.last);
        let end = ys.len() - 1;
        // A rail separating the endpoints costs at least one crossing
        // regardless of insertion depth. Use a subset for very busy sides.
        let grid;
        let local;
        let mut buffers;
        let idx = if let Some(idx) = lookup {
            idx
        } else {
            let mut pts = ys.clone();
            pts.extend(self.pins.iter().map(|p| p.0));
            pts.sort_unstable();
            pts.dedup();
            grid = Grid::new(pts, stride);
            buffers = Default::default();
            local = indexes(&grid, sides, &mut buffers);
            &local
        };
        let ends = &mut scratch.ends;
        let active = &mut scratch.active;
        ends.clear();
        active.clear();
        for &y in ys.iter() {
            let i = idx[0].ys.at(y);
            ends.push(i);
            active.push([idx[0].active(i), idx[1].active(i)]);
        }
        // Bound the rest of the route backwards. Count unavoidable cuts
        // and spine changes, ignoring insertion depth and forced exits.
        // Never prune a path that could still improve the incumbent.
        // In the final sweep prefer crossings carrying fewer individual
        // paths. A spine turn carries every feeder farther down the tree.
        // The caller verifies both exact counts on the reconstructed paths.
        let scale = if WEIGHTED { scale } else { 1 };
        let limit = limit * scale;
        let weight = |scan: &Bundle, rs: &[&Bundle], slot: usize| {
            if !WEIGHTED {
                return 0;
            }
            let mut value = 0;
            let tail = |y| self.pins.len() - self.pins.partition_point(|p| p.0 < y);
            for (k, b) in rs.iter().enumerate() {
                if b.end() <= scan.start() || scan.end() <= b.start() {
                    continue;
                }
                if k < slot {
                    for &y in &scan.taps {
                        if b.start() < y && y < b.end() {
                            value += traffic(rails, b, y)
                                * if y == scan.start() || y == scan.end() {
                                    tail(y)
                                } else {
                                    1
                                };
                        }
                    }
                } else {
                    for &y in &b.taps {
                        if scan.start() < y && y < scan.end() {
                            value += tail(y) * traffic(rails, b, y);
                        }
                    }
                }
            }
            value
        };
        let flow: Vec<_> = if WEIGHTED {
            ys.iter().map(|&y| stem(rails, y, stride)).collect()
        } else {
            vec![]
        };
        let initial_limit = limit;
        let mut limit = limit;
        let bound_tail = &mut scratch.bound;
        bound_tail.clear();
        bound_tail.resize(ys.len(), [0usize; 2]);
        for i in (root + 1..end).rev() {
            let mut best = [0, 1].map(|k| (active[i][k] ^ active[end][k]).count_ones() as usize);
            for j in i + 1..end {
                if best[0] <= 1 && best[1] <= 1 {
                    break;
                }
                let [a, b] = bound_tail[j];
                let [l, r] = active[j];
                best[0] = best[0].min(1 + b + (active[i][0] ^ l).count_ones() as usize);
                best[1] = best[1].min(1 + a + (active[i][1] ^ r).count_ones() as usize);
            }
            bound_tail[i] = best;
        }
        // Cheapest path to a gap on each outgoing side, predecessor and slot.
        let states = &mut scratch.states;
        states.clear();
        states.resize(ys.len(), [(limit, 0, 0); 2]);
        states[root] = [(0, 0, 0); 2];
        let mut scan = Bundle {
            turn: 1,
            ..Bundle::default()
        };
        for i in 0..root {
            scan.taps.clear();
            scan.taps.extend([ys[i], self.target]);
            for (side, rs) in sides.iter().enumerate() {
                let bound = (active[i][side] ^ active[root][side]).count_ones() as usize;
                if (bound + usize::from(i > 0)) * scale >= limit {
                    continue;
                }
                let (cuts, slot) = idx[side].best(ends[i], ends[root], &scan, rs);
                states[i][1 - side] = (
                    cuts * scale
                        + weight(&scan, rs, slot)
                        + usize::from(i > 0)
                            * (scale
                                + if WEIGHTED {
                                    self.pins.len() * flow[i]
                                } else {
                                    0
                                }),
                    root,
                    slot,
                );
            }
        }
        for i in 0..end {
            if (0..2).all(|k| states[i][k].0 + bound_tail[i][k] * scale >= limit) {
                continue;
            }
            scan.taps.clear();
            scan.taps.push(ys[i]);
            let mut k = self.pins.partition_point(|p| p.0 <= ys[i]);
            let mut forced = 0;
            for j in i.max(root) + 1..=end {
                while k < self.pins.len() && self.pins[k].0 <= ys[j] {
                    let (y, side, _) = self.pins[k];
                    if side != 0 {
                        forced |= 1 << usize::from(side > 0);
                    }
                    if y < ys[j] {
                        scan.taps.push(y);
                    }
                    k += 1;
                }
                if forced == 3 {
                    break;
                }
                scan.taps.push(ys[j]);
                for (side, rs) in sides.iter().enumerate() {
                    let prev = states[i][side].0
                        + usize::from(j < end)
                            * (scale
                                + if WEIGHTED {
                                    (self.pins.len() - k) * flow[j]
                                } else {
                                    0
                                });
                    let bound = (active[i][side] ^ active[j][side]).count_ones() as usize * scale;
                    if prev + bound >= states[j][1 - side].0
                        || forced == (2 >> side)
                        || prev + bound + bound_tail[j][1 - side] * scale >= limit
                    {
                        continue;
                    }
                    let (cuts, slot) = idx[side].best(ends[i], ends[j], &scan, rs);
                    if prev + cuts * scale >= states[j][1 - side].0 {
                        continue;
                    }
                    let cuts = cuts * scale + if cuts > 0 { weight(&scan, rs, slot) } else { 0 };
                    if prev + cuts < states[j][1 - side].0 {
                        states[j][1 - side] = (prev + cuts, i, slot);
                        if j == end {
                            // Keep a tie available for the preferred final side.
                            limit = limit.min(prev + cuts + usize::from(side == 0));
                        }
                    }
                }
                scan.taps.pop();
            }
        }
        let mut side = usize::from(states[end][1].0 < states[end][0].0);
        if states[end][side].0 >= initial_limit {
            return vec![];
        }
        let mut j = end;
        let mut insert = vec![];
        while j > root {
            let (_, i, slot) = states[j][side];
            side = 1 - side;
            let mut b = Bundle {
                target: self.target,
                turn: if i == root { 0 } else { ys[i] },
                sign: 2 * side as i32 - 1,
                ..Bundle::default()
            };
            b.taps.push(ys[i]);
            for &(y, _, member) in &self.pins {
                if ys[i] < y && y <= ys[j] {
                    b.taps.push(y);
                    b.members.push(member);
                }
            }
            if j < end {
                b.taps.push(ys[j]);
            }
            insert.push((b, slot));
            j = i;
        }
        if j < root {
            let (_, _, slot) = states[j][side];
            let b = Bundle {
                target: self.target,
                sign: 1 - 2 * side as i32,
                taps: vec![ys[j], self.target],
                ..Bundle::default()
            };
            insert.push((b, slot));
        }
        insert
    }
}

pub(super) fn size(d: &Diagram, links: &[Link], boxes: &[Bounds], wires: &[Option<Wire>]) -> Point {
    let mut canvas = Canvas::default();
    for (i, (node, b)) in d.nodes.iter().zip(boxes).enumerate() {
        canvas.include(b.x, b.y, b.rx, b.ry);
        match node.kind.as_str() {
            "start" => canvas.include(b.x, b.y - b.ry - 48, 0, 0),
            "end" if !links.iter().any(|&(src, _, _)| src == i) => {
                canvas.include(b.x, b.y + b.ry + 48, 0, 0)
            }
            _ => (),
        }
    }
    for (&(i, _, text), wire) in links.iter().zip(wires.iter().flatten()) {
        for &(x, y) in &wire.points {
            canvas.include(x, y, 0, 0);
        }
        if !text.is_empty() {
            let node = &d.nodes[i];
            let label = if node.kind == "decision" {
                Label::new(&guard(text), 160)
            } else {
                Label::new(text, edge_width(d.kind))
            }
            .styled(node, "arrow.");
            canvas.include(wire.label.0, wire.label.1, label.w / 2 + 5, label.h / 2 + 1);
        }
    }
    let (l, t, r, b) = canvas.extent.unwrap();
    (r - l, b - t)
}

pub(super) fn refine(
    plan: &mut Plan,
    d: &Diagram,
    links: &[Link],
    boxes: &mut [Bounds],
    spacing: &[i32],
    wires: &mut Vec<Option<Wire>>,
) {
    // Bound work in the interactive editor as the number of rows grows.
    // Each sweep compares pairs of rails. Never discard the original drawing.
    let n = plan.rows.len();
    let passes = 2_500_000 / n / n;
    if passes == 0 {
        return;
    }
    let mut best = std::mem::take(&mut plan.rails);
    let mut price = cost(&best);
    if price == 0 {
        return;
    }
    // The two builds use identical routing and geometry, differing only
    // in the maximum number of full sweeps before branch refinement.
    const SWEEPS: usize = if cfg!(feature = "fast-approvals") {
        9
    } else {
        36
    };
    let passes = passes.min(if price == 1 { 8 } else { SWEEPS });
    let stride = rank_stride(&plan.rows, links);
    let mut rank = vec![0; d.nodes.len()];
    for (i, row) in plan.rows.iter().enumerate() {
        rank[row.main] = stride * i as i32;
    }
    // The dynamic program follows backward returns on a single spine.
    if !plan.rows.windows(2).all(|pair| {
        links
            .iter()
            .any(|&(i, j, _)| i == pair[0].main && j == pair[1].main)
    }) || plan.rows.iter().any(|row| {
        row.jumps
            .iter()
            .any(|&(k, e)| e == Exit::Down || rank[links[k].1] >= rank[row.main])
    }) {
        return;
    }
    let mut order = destinations(&plan.rows, links, &rank);
    let spare = stride - (plan.rows.len() as i32);
    for dest in &mut order {
        dest.pins.sort_by_key(|p| p.0);
        dest.last = dest.pins.last().unwrap().0;
        let y = stride / 2 + 4 + dest.target / stride;
        let mut pts = vec![-1 - dest.target, dest.target];
        pts.extend(dest.pins.iter().map(|pin| pin.0));
        for row in 0..(dest.last / stride) {
            pts.push((row + 1) * stride - 1 - dest.target / stride);
            if y < spare && row >= dest.target / stride {
                pts.push(row * stride + y);
                pts.push(row * stride + 1 + dest.target / stride);
            }
        }
        pts.push(i32::MAX - dest.target / stride);
        pts.sort_unstable();
        pts.dedup();
        dest.query = Grid::new(pts, stride);
        if y < spare {
            dest.early = Some(y);
        }
    }
    best.sort_by_key(|b| b.sign);
    add_turns(&mut order, &plan.rows, links, &rank, true);
    let budget = size(d, links, boxes, wires);
    let initial = price;
    let mut scratch = Sweep::default();
    let mut buffers = Default::default();
    let mut best_pairs = usize::MAX;
    // Restart a rotating subset of trees in a deterministic order. In
    // particular, do not reproduce the same ordering on every long span.
    let mut seed = 17u32;
    let mut current = best.clone();
    for pass in 0..passes {
        if pass % 4 == 0 {
            current.clone_from(&best);
        }
        for i in 0..order.len() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            order.swap(i, seed as usize % (i + 1));
        }
        if pass > 0 && pass % 2 == 0 {
            let take = order.len() * (pass / 2 % 4 + 1) / 10;
            current.retain(|b| !order[..take].iter().any(|d| d.target == b.target));
        }
        if pass % 8 == 0 {
            for b in &mut current {
                if (b.target / stride + pass as i32 / 4) % 5 == 0 {
                    b.sign *= -1;
                }
            }
            current.sort_by_key(|b| b.sign);
        }
        for dest in &order {
            dest.route(&mut current, stride, pass, &mut buffers, &mut scratch);
        }
        if pass % 4 == 1 {
            graft(&order, &mut current, stride);
        }
        let new = cost(&current);
        // Keep near ties only. A visible bridge costs eight path pairs:
        // avoid moving a crossing onto a heavily used common stem.
        const SITE_WEIGHT: usize = 8;
        if new <= price + price / SITE_WEIGHT + 1 && new <= initial {
            let pairs = pair_count(&current, stride);
            if new * SITE_WEIGHT + pairs < (price * SITE_WEIGHT).saturating_add(best_pairs) {
                best.clone_from(&current);
                price = new;
                best_pairs = pairs;
            }
        }
        if price == 0 {
            break;
        }
    }
    order.reverse();
    for d in &order {
        reduce_pairs(d, &mut best, stride, None);
    }
    rebranch(&order, &mut best, stride);
    order.reverse();
    rebranch(&order, &mut best, stride);
    // A congested branch may spend one saved site only if this removes
    // more than five individual crossings. Charge each move immediately.
    let mut saved = initial.saturating_sub(cost(&best));
    for d in &order {
        reduce_pairs(d, &mut best, stride, Some(&mut saved));
    }
    price = cost(&best);
    if price <= initial {
        number_lanes(&mut best, true);
        pack_rails(&mut best);
        (plan.lanes, plan.bends) = tracks(&best, &mut plan.rows, links);
        plan.refined = true;
        let mut candidate = boxes.to_vec();
        plan.place(d, links, &mut candidate, spacing);
        let mut paths = spine_wires(d, links, &candidate, plan);
        compact::pack_with_margin(d, links, &mut candidate, &mut paths, 1);
        let (w, h) = size(d, links, &candidate, &paths);
        if w <= budget.0 && h <= budget.1 {
            boxes.copy_from_slice(&candidate);
            *wires = paths;
            return;
        }
    }
    compact::pack_with_margin(d, links, boxes, wires, 1);
}

// Equal-cost overlaps can use either lane order. Number from both
// ends and choose the narrower result independently on each side.
fn pack_rails(groups: &mut [Bundle]) {
    let mut reversed: Vec<_> = groups.iter().rev().cloned().collect();
    number_lanes(&mut reversed, true);
    for sign in [-1, 1] {
        let width = |bs: &[Bundle]| {
            bs.iter()
                .filter(|b| b.sign == sign)
                .map(|b| b.lane)
                .max()
                .unwrap_or(0)
        };
        let new = width(&reversed);
        if new >= width(groups) {
            continue;
        }
        for (b, r) in groups.iter_mut().zip(reversed.iter().rev()) {
            if b.sign == sign {
                b.lane = new - r.lane + 1;
            }
        }
    }
}

fn detach(local: &[Bundle], source: usize, y: i32, edge: usize) -> Vec<Bundle> {
    let target = local[source].target;
    let mut rest = local.to_vec();
    rest[source].members.retain(|m| m.1 != edge);
    rest[source].taps.retain(|t| *t != y);
    while let Some(k) = rest.iter().position(|b| b.taps.len() == 1) {
        let drop = rest.remove(k);
        let tap = drop.taps[0];
        if tap != target {
            let b = rest
                .iter_mut()
                .find(|r| r.sign != drop.sign && r.taps.contains(&tap))
                .unwrap();
            b.taps.retain(|t| *t != tap);
        }
    }

    rest
}

// Rails are inserted from the outside in. Branches of one tree must
// meet at a tap and may never cut through one another.
fn planar(insert: &mut [(Bundle, usize)]) -> bool {
    insert.sort_by_key(|(b, slot)| std::cmp::Reverse((b.sign, *slot)));
    insert.iter().enumerate().all(|(i, (a, _))| {
        insert[..i]
            .iter()
            .all(|(b, _)| b.sign != a.sign || b.cuts(a) == 0)
    })
}

// Move one flexible correction to a different branch of its own tree.
// Remove orphaned turns first. Never merge different destinations or
// reverse the first turn of a rejection coming straight from a gate.
fn graft(order: &[Destination], rails: &mut Vec<Bundle>, stride: i32) {
    for entry in order {
        if !(2..=16).contains(&entry.pins.len()) {
            continue;
        }
        let target = entry.target;
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        let mut local = vec![];
        let mut old = 0;
        for (i, b) in rails.iter().enumerate() {
            if b.target != target {
                sides[usize::from(b.sign > 0)].push(b);
                continue;
            }
            local.push(b.clone());
            old += b.spine_cost();
            for (j, a) in rails.iter().enumerate() {
                if a.sign == b.sign && (a.target != target || j < i) {
                    old += if j < i { b.cuts(a) } else { a.cuts(b) };
                }
            }
        }
        if old == 0 {
            continue;
        }
        let mut picked = Vec::new();
        for &(y, fixed, member) in &entry.pins {
            let source = local
                .iter()
                .position(|b| b.members.contains(&member))
                .unwrap();
            let from = &local[source];
            let sign = -from.sign;
            if fixed != 0 || y % stride == stride / 2 + 1 {
                continue;
            }
            let mut rest = detach(&local, source, y, member.1);
            let free_root = !rest
                .iter()
                .any(|b| b.sign == sign && b.taps.contains(&target));
            if free_root {
                rest.push(Bundle {
                    target,
                    taps: vec![target],
                    sign,
                    ..Default::default()
                });
            }
            for sel in 0..rest.len() {
                if rest[sel].sign != sign {
                    continue;
                }
                let mut list = rest.clone();
                list[sel].taps.push(y);
                list[sel].members.push(member);
                list[sel].taps.sort_unstable();
                if free_root && sel + 1 != list.len() {
                    list.pop();
                }
                let mut price = 0;
                let mut built = vec![];
                for b in list {
                    let idx = usize::from(b.sign > 0);
                    let (c, slot) = b.best_slot(&sides[idx]);
                    price += c + b.spine_cost();
                    if price >= old {
                        break;
                    }
                    built.push((b, slot));
                }
                if price >= old {
                    continue;
                }
                if !planar(&mut built) {
                    continue;
                }
                picked = built;
                old = price;
            }
        }
        if !picked.is_empty() {
            let left = sides[0].len();
            rails.retain(|b| b.target != target);
            Destination::insert(rails, left, picked);
        }
    }
}

// A previously shared return can still trap a feeder behind another
// branch. Detach one feeder at a time, try every surviving parent and
// each free gap, and compare complete trees before committing the move.
// A direct rejection starts upwards. Holds retain their original side.
fn rebranch(order: &[Destination], rails: &mut Vec<Bundle>, stride: i32) {
    let mut scratch = Default::default();
    for entry in order {
        if !(2..=96).contains(&entry.pins.len()) {
            continue;
        }
        let target = entry.target;
        let (mut old, mut second) = pressure(stride, rails, target);
        if old == 0 {
            continue;
        }
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        let mut local = vec![];
        for b in &*rails {
            if b.target == target {
                local.push(b.clone());
            } else {
                sides[usize::from(b.sign > 0)].push(b);
            }
        }
        let mut picked = Vec::new();
        let used = |u: i32| rails.iter().any(|b| b.turn == u);
        let cap = -1 - target;
        let mut gaps = vec![];
        if !used(cap) {
            gaps.push(cap);
        }
        let mut pts = vec![cap, target];
        pts.extend(entry.pins.iter().map(|p| p.0));
        for b in &local {
            pts.extend(b.taps.iter().copied().filter(|&y| y < BOTTOM));
        }
        for row in 0..entry.last / stride {
            let mut u = (row + 1) * stride - 1 - target / stride;
            while u % stride > stride / 2 + 4 && used(u) {
                u -= 1;
            }
            if u % stride > stride / 2 + 3 && !used(u) {
                gaps.push(u);
                pts.push(u);
            }
        }
        pts.sort_unstable();
        pts.dedup();
        let grid = Grid::new(pts, stride);
        let idxs = indexes(&grid, &sides, &mut scratch);
        let estimate = |b: &Bundle, limit: usize| {
            let k = usize::from(b.sign > 0);
            if b.end() >= BOTTOM {
                b.best_slot(&sides[k])
            } else {
                idxs[k].pair(b, &sides[k], limit)
            }
        };
        for &(y, fixed, member) in &entry.pins {
            let source = local
                .iter()
                .position(|b| b.members.contains(&member))
                .unwrap();
            let mut rest = detach(&local, source, y, member.1);
            for b in &mut rest {
                // A root with only child taps still needs a real slot.
                if b.members.is_empty() && b.turn == 0 && b.taps.len() > 1 {
                    b.turn = *b.taps.iter().find(|&&y| y != target).unwrap();
                }
            }
            for sign in [-1, 1] {
                let free = !rest
                    .iter()
                    .any(|b| b.sign == -sign && b.taps.contains(&target));
                if free {
                    rest.push(Bundle {
                        target,
                        taps: vec![target],
                        sign: -sign,
                        ..Default::default()
                    });
                }
                for idx in 0..rest.len() {
                    if rest[idx].sign != -sign {
                        continue;
                    }
                    let mut cached = vec![];
                    let mut base = 0;
                    for (j, b) in rest.iter().enumerate() {
                        if j == idx || (free && j + 1 == rest.len()) {
                            continue;
                        }
                        let (q, k) = b.best_slot(&sides[usize::from(b.sign > 0)]);
                        base += q + b.spine_cost();
                        cached.push((b.clone(), k));
                    }
                    if base > old {
                        continue;
                    }
                    let mut child = Bundle {
                        target,
                        sign,
                        turn: 0,
                        taps: vec![0, y],
                        members: vec![member],
                        ..Default::default()
                    };
                    let mut parent = rest[idx].clone();
                    let base = base + parent.spine_cost();
                    if base > old {
                        continue;
                    }
                    let mut direct = parent.clone();
                    let root = if direct.taps.contains(&target) {
                        target
                    } else {
                        direct.turn
                    };
                    if (fixed == 0 || fixed == direct.sign)
                        && (y % stride != stride / 2 + 1 || root < y)
                    {
                        direct.taps.push(y);
                        direct.taps.sort_unstable();
                        direct.members.push(member);
                        let (extra, k) = estimate(&direct, old + 1 - base);
                        if base + extra <= old {
                            let mut built = cached.clone();
                            built.push((direct, k));
                            consider(
                                stride,
                                rails,
                                &sides,
                                built,
                                &mut picked,
                                &mut old,
                                &mut second,
                            );
                        }
                    }
                    if fixed != 0 && fixed != sign {
                        continue;
                    }
                    for &u in &gaps {
                        if y % stride == stride / 2 + 1 && u > y {
                            break;
                        }
                        let subtotal = base + usize::from(u > 0);
                        if subtotal > old {
                            break;
                        }
                        child.taps[0] = y.min(u);
                        child.taps[1] = y.max(u);
                        child.turn = u;
                        let (c, slot) = estimate(&child, old + 1 - subtotal);
                        let part = subtotal + c;
                        if part > old {
                            continue;
                        }
                        parent.taps.clone_from(&rest[idx].taps);
                        let pos = parent.taps.partition_point(|&v| v < u);
                        parent.taps.insert(pos, u);
                        if rest[idx].turn == 0 && parent.members.is_empty() {
                            parent.turn = u;
                        }
                        let (delta, k) = estimate(&parent, old + 1 - part);
                        if part + delta > old {
                            continue;
                        }
                        let mut built = cached.clone();
                        built.push((parent.clone(), k));
                        built.push((child.clone(), slot));
                        consider(
                            stride,
                            rails,
                            &sides,
                            built,
                            &mut picked,
                            &mut old,
                            &mut second,
                        );
                    }
                }
                if free {
                    rest.pop();
                }
            }
        }
        if !picked.is_empty() {
            let left = sides[0].len();
            rails.retain(|b| b.target != target);
            Destination::insert(rails, left, picked);
        }
    }
}

fn consider(
    stride: i32,
    rails: &[Bundle],
    sides: &[Vec<&Bundle>; 2],
    mut built: Vec<(Bundle, usize)>,
    picked: &mut Vec<(Bundle, usize)>,
    old: &mut usize,
    second: &mut usize,
) {
    if !planar(&mut built) {
        return;
    }
    let score = score_tree(stride, rails, sides, &built, (*old, *second));
    if score < (*old, *second) {
        *picked = built;
        (*old, *second) = score;
    }
}

fn score_tree(
    stride: i32,
    rails: &[Bundle],
    sides: &[Vec<&Bundle>; 2],
    built: &[(Bundle, usize)],
    limit: (usize, usize),
) -> (usize, usize) {
    let tree: Vec<_> = built.iter().map(|p| p.0.clone()).collect();
    let mut score = (0, 0);
    for (b, slot) in built {
        if b.spine_cost() > 0 {
            score.0 += 1;
            score.1 += traffic(&tree, b, b.turn) * stem(rails, b.turn, stride);
        }
        for (k, &a) in sides[usize::from(b.sign > 0)].iter().enumerate() {
            if a.start() >= b.end() || b.start() >= a.end() {
                continue;
            }
            if k < *slot {
                score.0 += b.cuts(a);
                score.1 += trace(&tree, b, rails, a);
            } else {
                score.0 += a.cuts(b);
                score.1 += trace(rails, a, &tree, b);
            }
            if score >= limit {
                return limit;
            }
        }
    }
    score
}

// Count actual paths on a shared segment. The root tap carries the
// entire branch, an intermediate horizontal tap only its own feeders.
// Each child changes sides at its own unique turn on the way to the root.
fn traffic(rails: &[Bundle], b: &Bundle, y: i32) -> usize {
    let root = if b.taps.contains(&b.target) {
        b.target
    } else {
        b.turn
    };
    let mut n = 0;
    for &t in &b.taps {
        if t == root
            || y < root.min(t)
            || y > root.max(t)
            || (y != root && t != y && b.taps.contains(&y))
        {
            continue;
        }
        n += if b.taps.len() == b.members.len() + 1 {
            1
        } else if let Some(branch) = rails.iter().find(|a| {
            a.target == b.target && a.sign != b.sign && a.turn == t && !a.taps.contains(&a.target)
        }) {
            traffic(rails, branch, t)
        } else {
            1
        };
    }
    n
}
fn trace(a: &[Bundle], outer: &Bundle, b: &[Bundle], inner: &Bundle) -> usize {
    if outer.start() >= inner.end() || inner.start() >= outer.end() {
        return 0;
    }
    outer
        .taps
        .iter()
        .filter(|&&y| inner.start() < y && y < inner.end())
        .map(|&y| traffic(a, outer, y) * traffic(b, inner, y))
        .sum()
}
// Crossing a shared incoming stem also crosses every return already joined there.
fn stem(rails: &[Bundle], y: i32, stride: i32) -> usize {
    if y <= 0 || y >= BOTTOM || y % stride >= stride / 2 {
        return 1;
    }
    let dest = y / stride * stride;
    1 + rails
        .iter()
        .filter(|a| a.target == dest)
        .map(|a| a.members.len())
        .sum::<usize>()
}
fn pair_count(rails: &[Bundle], stride: i32) -> usize {
    let mut count = 0;
    for (i, b) in rails.iter().enumerate() {
        if b.spine_cost() != 0 {
            count += traffic(rails, b, b.turn) * stem(rails, b.turn, stride);
        }
        for a in &rails[..i] {
            if a.sign == b.sign && a.target != b.target {
                count += trace(rails, b, rails, a);
            }
        }
    }
    count
}

// Compare sites first, followed by the number of individual paths involved.
fn pressure(stride: i32, rails: &[Bundle], target: i32) -> (usize, usize) {
    let mut cost = (0, 0);
    for (i, b) in rails.iter().enumerate() {
        if b.target != target {
            continue;
        }
        if b.spine_cost() > 0 {
            cost.0 += 1;
            cost.1 += traffic(rails, b, b.turn) * stem(rails, b.turn, stride);
        }
        for (j, a) in rails.iter().enumerate() {
            if a.target == target || a.sign != b.sign {
                continue;
            }
            let (outer, inner) = if j < i { (b, a) } else { (a, b) };
            cost.0 += outer.cuts(inner);
            cost.1 += trace(rails, outer, rails, inner);
        }
    }
    cost
}
// With neighbours fixed, compare exact merges against the best multi-turn
// path, avoiding turns claimed during the preceding polishing sweep.
fn reduce_pairs(
    d: &Destination,
    rails: &mut Vec<Bundle>,
    stride: i32,
    savings: Option<&mut usize>,
) {
    const PAIR_PENALTY: usize = 5;
    let weighted = savings.is_none();
    let allow = savings.as_deref().is_some_and(|&n| n > 0);
    let mut best = pressure(stride, rails, d.target);
    let old = best.0;
    if !weighted && best.1 <= old + PAIR_PENALTY {
        return;
    }
    let limit = best.0 + 1 + usize::from(allow);
    if best.0 == 0 {
        return;
    }
    let mut sides: [Vec<&Bundle>; 2] = Default::default();
    for a in rails.iter().filter(|b| b.target != d.target) {
        sides[usize::from(a.sign > 0)].push(a);
    }
    let scale = if weighted { best.1 + 1 } else { PAIR_PENALTY };
    let weigh = best.1 > best.0 && scale <= 4096 && limit <= 4096;
    let mut chosen = vec![];
    let mut check = |insert: Vec<(Bundle, usize)>| {
        if insert.is_empty() {
            return;
        }
        let score = score_tree(
            stride,
            rails,
            &sides,
            &insert,
            if weighted { best } else { (limit, 0) },
        );
        if score.0 < limit
            && (score.0 * scale + score.1, score.0) < (best.0 * scale + best.1, best.0)
        {
            chosen = insert;
            best = score;
        }
    };

    if weigh {
        check(d.switches::<true>(
            &sides,
            stride,
            (0, rails, scale),
            limit,
            None,
            &mut Sweep::default(),
        ));
    } else {
        check(d.switches::<false>(
            &sides,
            stride,
            (0, &[], 1),
            limit,
            None,
            &mut Sweep::default(),
        ));
    }
    let mut buffers = Default::default();
    let idx = indexes(&d.query, &sides, &mut buffers);
    for pair in &d.options {
        let turn = pair[0].turn;
        if turn != 0 && sides.iter().flatten().any(|a| a.turn == turn) {
            continue;
        }
        let mut total = usize::from(pair[0].crosses_spine());
        let mut slots = [0; 2];
        for (k, b) in pair.iter().enumerate() {
            if total >= limit {
                break;
            }
            let (cuts, slot) = idx[k].pair(b, &sides[k], limit - total);
            total += cuts;
            slots[k] = slot;
        }
        if total < limit {
            check(
                pair.iter()
                    .cloned()
                    .zip(slots)
                    .filter(|(b, _)| b.turn != 0 || !b.members.is_empty())
                    .collect(),
            );
        }
    }
    if !chosen.is_empty() {
        if let Some(n) = savings {
            *n = (*n + old) - best.0;
        }
        let left = sides[0].len();
        rails.retain(|b| b.target != d.target);
        Destination::insert(rails, left, chosen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merged_taps_count_feeders_only_on_their_common_path() {
        let trunk = Bundle {
            target: 10,
            sign: 1,
            taps: vec![10, 30, 50],
            ..Default::default()
        };
        let branch = Bundle {
            target: 10,
            sign: -1,
            turn: 30,
            taps: vec![30, 60, 80],
            ..Default::default()
        };
        let outer = Bundle {
            target: 20,
            sign: 1,
            taps: vec![20, 40],
            ..Default::default()
        };
        let rails = [trunk, branch, outer];
        assert_eq!(traffic(&rails, &rails[0], 10), 3);
        assert_eq!(traffic(&rails, &rails[0], 30), 2);
        assert_eq!(traffic(&rails, &rails[0], 40), 1);
        // Two cuts on the trunk, plus the feeder crossing the spine.
        assert_eq!(cost(&rails), 3);
        assert_eq!(pair_count(&rails, 10), 3 + 1 + 2);
        assert_eq!(pressure(10, &rails, 20), (2, 4));
    }

    #[test]
    fn turns_cross_every_feeder_only_below_the_incoming_junction() {
        let r = Bundle {
            target: 100,
            taps: vec![100, 351, 452],
            members: vec![(3, 0, Exit::Right), (4, 1, Exit::Right)],
            ..Default::default()
        };
        let rails = [r];
        assert_eq!(stem(&rails, 97, 100), 1);
        assert_eq!(stem(&rails, 103, 100), 3);
        assert_eq!(stem(&rails, 195, 100), 1);
        assert_eq!(stem(&rails, -1, 100), 1);
        assert_eq!(stem(&rails, BOTTOM, 100), 1);
    }

    #[test]
    fn move_a_feeder_without_moving_the_forced_exit_or_target() {
        let free = (3, 1, Exit::Right);
        let fixed = (5, 2, Exit::Right);
        let mut rails = vec![
            Bundle {
                target: 10,
                sign: 1,
                taps: vec![10, 47],
                members: vec![(4, 0, Exit::Right)],
                ..Default::default()
            },
            Bundle {
                target: 0,
                sign: 1,
                taps: vec![0, 37, 57],
                members: vec![free, fixed],
                ..Default::default()
            },
        ];
        let d = Destination {
            target: 0,
            last: 57,
            pins: vec![(37, 0, free), (57, 1, fixed)],
            options: vec![],
            early: None,
            query: Grid::default(),
        };
        assert_eq!(cost(&rails), 1);
        rebranch(&[d], &mut rails, 10);
        assert_eq!((cost(&rails), pair_count(&rails, 10)), (0, 0));
        for (member, side) in [(free, -1), (fixed, 1)] {
            let b = rails.iter().find(|b| b.members.contains(&member)).unwrap();
            assert_eq!((b.target, b.sign), (0, side));
            // The feeder can take the outside cap. Follow its actual
            // shared tail all the way to the target, not just its ID.
            let mut cursor = b;
            for _ in 0..rails.len() {
                if cursor.taps.contains(&0) {
                    break;
                }
                cursor = rails
                    .iter()
                    .find(|a| {
                        a.target == 0 && a.sign != cursor.sign && a.taps.contains(&cursor.turn)
                    })
                    .unwrap();
            }
            assert!(cursor.taps.contains(&0));
        }
    }

    #[test]
    fn removing_the_last_feeder_prunes_its_turn_but_keeps_the_sibling() {
        let a = (3, 0, Exit::Right);
        let b = (6, 1, Exit::Right);
        let rails = [
            Bundle {
                target: 10,
                sign: 1,
                taps: vec![10, 25, 62],
                members: vec![b],
                ..Default::default()
            },
            Bundle {
                target: 10,
                sign: -1,
                taps: vec![25, 32],
                members: vec![a],
                turn: 25,
                ..Default::default()
            },
        ];
        let rest = detach(&rails, 1, 32, 0);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].taps, [10, 62]);
        assert!(rest[0].members == [b]);
    }
}
