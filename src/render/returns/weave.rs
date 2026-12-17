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
            if b.turn >= BOTTOM {
                b.best_slot(&sides[side])
            } else {
                look[side].pair(b, &sides[side], limit)
            }
        });

        // Sometimes take a tie to expose different options for neighbouring routes.
        let limit = cost + usize::from(pass % 4 < 2);
        let mut insert = if limit > 1 {
            self.switches(&sides, stride, pass, limit, Some(&look), scratch)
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

    // Let a return slip just before or after another turn in a shared gap.
    fn polish(&self, rails: &mut Vec<Bundle>, stride: i32) {
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        let mut limit = 0;
        for (i, b) in rails.iter().enumerate() {
            if b.target != self.target {
                sides[usize::from(b.sign > 0)].push(b);
                continue;
            }
            limit += b.spine_cost();
            for (j, a) in rails.iter().enumerate() {
                if a.sign == b.sign && (a.target != b.target || j < i) {
                    limit += if j < i { b.cuts(a) } else { a.cuts(b) };
                }
            }
        }
        if limit == 0 {
            return;
        }
        let insert = self.switches(&sides, stride, 0, limit, None, &mut Sweep::default());
        if insert.is_empty() {
            return;
        }
        let left = sides[0].len();
        rails.retain(|b| b.target != self.target);
        Self::insert(rails, left, insert);
    }

    fn switches(
        &self,
        sides: &[Vec<&Bundle>; 2],
        stride: i32,
        pass: usize,
        limit: usize,
        lookup: Option<&[Index; 2]>,
        scratch: &mut Sweep,
    ) -> Vec<(Bundle, usize)> {
        // Sample different gaps on successive passes in very large drawings.
        let span = (self.last - self.target) / stride;
        let samples = span.min(if lookup.is_none() {
            24
        } else if pass % 4 == 3 {
            56
        } else {
            23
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
                ys.extend(
                    [v - 1, v + 1]
                        .into_iter()
                        .filter(|y| y % stride >= 3 && *y < self.last),
                );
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
                if bound + usize::from(i > 0) >= limit {
                    continue;
                }
                let (cuts, slot) = idx[side].best(ends[i], ends[root], &scan, rs);
                states[i][1 - side] = (cuts + usize::from(i > 0), root, slot);
            }
        }
        for i in 0..end {
            if (0..2).all(|k| states[i][k].0 + bound_tail[i][k] >= limit) {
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
                    let prev = states[i][side].0 + usize::from(j < end);
                    let bound = (active[i][side] ^ active[j][side]).count_ones() as usize;
                    if prev + bound >= states[j][1 - side].0
                        || forced == (2 >> side)
                        || prev + bound + bound_tail[j][1 - side] >= limit
                    {
                        continue;
                    }
                    let (cuts, slot) = idx[side].best(ends[i], ends[j], &scan, rs);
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
    // With just one crossing only a planar layout can improve the seed.
    let passes = passes.min(if price == 1 {
        8
    } else if price < 6 {
        52
    } else if price < 16 {
        113
    } else {
        160
    });
    let stride = links.len().max(plan.rows.len()) as i32 + 4;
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
        let y = 4 + dest.target / stride;
        let mut pts = vec![-1 - dest.target, dest.target];
        pts.extend(dest.pins.iter().map(|pin| pin.0));
        for row in 0..(dest.last / stride) {
            pts.push((row + 1) * stride - 1 - dest.target / stride);
            if y < spare && row >= dest.target / stride {
                pts.push(row * stride + y);
            }
        }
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
    // Save only a bounded set of tied or improving routes. Compare their
    // merged paths before paying for placement, guards and axis packing.
    let mut pool: Vec<(usize, Vec<Bundle>)> = vec![];
    let mut scratch = Sweep::default();
    let mut buffers = Default::default();
    let mut current = vec![];
    let mut seed = 17u32;
    for pass in 0..passes {
        if pass.is_multiple_of(4) {
            current.clone_from(&best);
        }
        for i in 0..order.len() {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            order.swap(i, seed as usize % (1 + i));
        }
        if pass > 0 && pass.is_multiple_of(2) {
            let take = order.len() * ((pass / 2) % 4 + 1) / 10;
            current.retain(|b| !order[..take].iter().any(|d| d.target == b.target));
        }
        // Mirror a rotating subset before reinsertion to escape local minima.
        // Every destination is reinserted with its port constraints below.
        if pass.is_multiple_of(8) {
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

        let total = cost(&current);
        if total <= price && total > 2 {
            let take = if initial < 16 { 2 } else { 4 };
            if pool.len() == take {
                pool.remove(0);
            }
            pool.push((total, current.clone()));
        }
        if total < price {
            price = total;
            best.clone_from(&current);
            if price == 0 {
                break;
            }
        }
    }
    // Independent local optima respond differently to moving a merge.
    pool.insert(0, (price, best.clone()));
    let mut winner = (initial, usize::MAX);
    for (mut value, mut candidate) in pool {
        if value > winner.0 + 3 {
            continue;
        }
        for round in 0..2 {
            if value == 0 {
                break;
            }
            if round == 0 {
                order.sort_by_key(|d| -d.target);
            } else {
                order.reverse();
            }
            graft(&order, &mut candidate, stride);
            for dest in &order {
                dest.polish(&mut candidate, stride);
            }
            value = cost(&candidate);
        }
        if value <= winner.0 + 1 {
            for dest in &order {
                reduce_pairs(dest, &mut candidate, stride);
            }
            value = cost(&candidate);
            if value <= winner.0 {
                let pairs = pair_count(&candidate);
                if (value, pairs) < winner {
                    winner = (value, pairs);
                    best = candidate;
                }
            }
        }
    }
    for d in order.iter().rev() {
        reduce_pairs(d, &mut best, stride);
    }
    order.sort_by_key(|d| d.target);
    for d in &order {
        reduce_pairs(d, &mut best, stride);
    }
    price = cost(&best);
    if price <= initial {
        number_lanes(&mut best, true);
        pack_rails(&mut best);
        (plan.lanes, plan.bends) = tracks(&best, &mut plan.rows, links);
        let mut candidate = boxes.to_vec();
        plan.place(d, links, &mut candidate, spacing);
        let mut paths = spine_wires(d, links, &candidate, plan);
        compact::pack_with_margin(d, links, &mut candidate, &mut paths, 2);
        let (w, h) = size(d, links, &candidate, &paths);
        if w <= budget.0 && h <= budget.1 {
            boxes.copy_from_slice(&candidate);
            *wires = paths;
            return;
        }
    }
    compact::pack_with_margin(d, links, boxes, wires, 2);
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
            if fixed != 0 || y % stride == 1 {
                continue;
            }
            let mut rest = local.clone();
            rest[source].members.retain(|m| m.1 != member.1);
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
                built.sort_by_key(|(b, slot)| std::cmp::Reverse((b.sign, *slot)));
                if built.iter().enumerate().any(|(i, (a, _))| {
                    built[..i]
                        .iter()
                        .any(|(b, _)| b.sign == a.sign && b.cuts(a) > 0)
                }) {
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
        n += if let Some(branch) = rails.iter().find(|a| {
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
fn pair_count(rails: &[Bundle]) -> usize {
    let mut count = 0;
    for (i, b) in rails.iter().enumerate() {
        if b.spine_cost() != 0 {
            count += traffic(rails, b, b.turn);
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
fn pressure(rails: &[Bundle], target: i32) -> (usize, usize) {
    let mut cost = (0, 0);
    for (i, b) in rails.iter().enumerate() {
        if b.target != target {
            continue;
        }
        if b.spine_cost() > 0 {
            cost.0 += 1;
            cost.1 += traffic(rails, b, b.turn);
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
fn reduce_pairs(d: &Destination, rails: &mut Vec<Bundle>, stride: i32) {
    let mut best = pressure(rails, d.target);
    let limit = best.0 + 1;
    if best.0 == 0 {
        return;
    }
    let mut sides: [Vec<&Bundle>; 2] = Default::default();
    for a in rails.iter().filter(|b| b.target != d.target) {
        sides[usize::from(a.sign > 0)].push(a);
    }
    let mut chosen = vec![];
    let mut check = |insert: Vec<(Bundle, usize)>| {
        if insert.is_empty() {
            return;
        }
        let mut score = (0, 0);
        let tree: Vec<_> = insert.iter().map(|p| p.0.clone()).collect();
        for (b, slot) in &insert {
            if b.spine_cost() > 0 {
                score.0 += 1;
                score.1 += traffic(&tree, b, b.turn);
            }
            for (i, a) in sides[usize::from(b.sign > 0)].iter().enumerate() {
                if b.end() <= a.start() || a.end() <= b.start() {
                    continue;
                }
                if i < *slot {
                    score.0 += b.cuts(a);
                    score.1 += trace(&tree, b, rails, a);
                } else {
                    score.0 += a.cuts(b);
                    score.1 += trace(rails, a, &tree, b);
                }
                if score >= best {
                    return;
                }
            }
        }
        if score < best {
            chosen = insert;
            best = score;
        }
    };

    check(d.switches(&sides, stride, 0, limit, None, &mut Sweep::default()));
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
            let (cuts, slot) = if turn >= BOTTOM {
                b.best_slot(&sides[k])
            } else {
                idx[k].pair(b, &sides[k], limit - total)
            };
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
        assert_eq!(pair_count(&rails), 3 + 1 + 2);
        assert_eq!(pressure(&rails, 20), (2, 4));
    }
}
