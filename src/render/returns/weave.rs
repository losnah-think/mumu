//! Reroute a shared return through several free gaps along the approval spine.
//! Each intervening segment can use a different depth on its side of the spine.
use super::*;
use std::borrow::Borrow;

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
    scan: Bundle,
    // Reuse the removed rails' buffers. Cap the pool even if many
    // successive sweeps replace a long detour with a short one.
    spare: Vec<Bundle>,
    ys: Vec<i32>,
    ends: Vec<usize>,
    active: Vec<[u64; 2]>,
    bound: Vec<[usize; 2]>,
    states: Vec<[(usize, usize, usize); 2]>,
}
impl Sweep {
    fn copy_rail(&mut self, b: &Bundle) -> Bundle {
        let Some(mut saved) = self.spare.pop() else {
            return b.clone();
        };
        saved.members.clone_from(&b.members);
        saved.taps.clone_from(&b.taps);
        Bundle {
            taps: saved.taps,
            members: saved.members,
            ..*b
        }
    }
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
// Only grid coordinates are cached. Repricing still uses the live rails.
// Each grid holds distinct nonnegative i32 ranks and one negative cap.
pub(super) struct PairIndex {
    endpoints: [[u32; 3]; 2],
    turn: i32,
}
impl PairIndex {
    #[inline]
    fn bound(&self, side: usize, index: &Index) -> usize {
        let [a, b, c] = self.endpoints[side];
        let l = index.active(a as usize);
        let r = index.active(b as usize);
        let m = index.active(c as usize);
        ((l ^ r) | (l ^ m)).count_ones() as usize
    }
}
impl Destination {
    fn index_pairs(&mut self) {
        self.options_at = self
            .options
            .iter()
            .map(|pair| PairIndex {
                turn: pair[0].turn,
                endpoints: pair.each_ref().map(|b| {
                    if b.turn == 0 && b.members.is_empty() {
                        [0; 3]
                    } else {
                        [
                            self.query.at(b.start()) as u32,
                            self.query.at(b.end()) as u32,
                            self.query.at(b.taps[1]) as u32,
                        ]
                    }
                }),
            })
            .collect();
    }
    #[inline]
    fn best_indexed(
        &self,
        top: bool,
        look: &[Index; 2],
        sides: &[Vec<&Bundle>; 2],
    ) -> (usize, &[Bundle; 2], [usize; 2]) {
        if !(look[0].valid && look[1].valid) {
            return self.best_pair(top, |side, b, limit| {
                look[side].pair(b, &sides[side], limit)
            });
        }
        self.choose_pair(
            top,
            self.options_at.iter().map(|key| key.turn),
            |p, limit| {
                let key = &self.options_at[p];
                // Each side contributes at least one crossing per rail separating
                // its endpoints or its first intermediate feeder. Only price the
                // full pair if these two lower bounds fit the remaining budget.
                let bound = |side: usize| key.bound(side, &look[side]);
                let left = bound(0);
                if left >= limit {
                    return None;
                }
                let right = bound(1);
                if left + right >= limit {
                    return None;
                }
                let exact = |side: usize| {
                    let [a, b, _] = key.endpoints[side];
                    if a == b {
                        return (0, 0);
                    }
                    look[side].best(a as usize, b as usize, &self.options[p][side], &sides[side])
                };
                let l = exact(0);
                if l.0 + right >= limit {
                    return None;
                }
                let r = exact(1);
                Some((l.0 + r.0, [l.1, r.1]))
            },
        )
    }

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
        self.index_pairs();
    }
    pub(super) fn reinsert<'a>(&'a self, sides: &mut [Vec<&'a Bundle>; 2], top: bool, turns: bool) {
        for list in sides.iter_mut() {
            list.retain(|b| b.target != self.target);
        }
        let (_, pair, positions) = if turns {
            let mut buffers = Default::default();
            let look = indexes(&self.query, sides, &mut buffers);
            self.best_indexed(top, &look, sides)
        } else {
            self.best_pair(top, |side, b, _| b.best_slot(&sides[side]))
        };
        for i in 0..2 {
            if !pair[i].members.is_empty() || pair[i].turn != 0 {
                sides[i].insert(positions[i], &pair[i]);
            }
        }
    }

    #[inline]
    fn route(
        &self,
        rails: &mut Vec<Bundle>,
        stride: i32,
        pass: usize,
        slices: &mut [Vec<slots::Slice>; 2],
        scratch: &mut Sweep,
    ) {
        let capacity = rails.len();
        rails.retain_mut(|b| {
            if b.target != self.target {
                return true;
            }
            if scratch.spare.len() < capacity {
                scratch.spare.push(std::mem::take(b));
            }
            false
        });
        let left = rails.partition_point(|b| b.sign < 0);
        let sides: [Vec<_>; 2] = [&rails[..left], &rails[left..]].map(|rs| rs.iter().collect());
        let look = indexes(&self.query, &sides, slices);
        let (cost, pair, positions) = self.best_indexed(false, &look, &sides);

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
                    insert.push((scratch.copy_rail(b), slot));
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
        // Classify both sides of the incoming stem while selecting a row.
        // They are already ordered, so only occupied gaps need merging.
        let both = lookup.is_none() || pass % 4 == 3;
        let early = pass % 4 == 1;
        for i in 0..samples {
            let row = if span == samples {
                i
            } else {
                (i * (span - 1) + pass as i32 % (samples - 1)) / (samples - 1)
            };
            let y = self.target + row * stride;
            if row > 0 && (both || early) {
                ys.push(y + 1 + count);
            }
            if row == 0 || both || !early {
                ys.push(y + stride - 1 - count);
            }
        }
        // Also try the opposite ordering where several routes change
        // sides in one gap. Reserve disjoint ranks for the two orders.
        if lookup.is_none() {
            // In the final sweeps we keep other destinations fixed.
            // Adjacent free ranks allow a turn on either side of a busy
            // track without sharing its horizontal segment.
            let mut busy: Vec<_> = sides
                .iter()
                .flatten()
                .map(|b| b.turn)
                .filter(|&v| v > 0 && v < self.last)
                .collect();
            busy.sort_unstable();
            busy.dedup();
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
            let mut next = 0;
            ys.retain(|y| {
                while next < busy.len() && busy[next] < *y {
                    next += 1;
                }
                busy.get(next) != Some(y)
            });
            root = ys.partition_point(|&y| y < self.target);
        } else if let Some(extra) = self.early {
            let before = ys.len();
            for rail in sides.iter().flatten() {
                if self.target < rail.turn && rail.turn < self.last {
                    let early = (rail.turn / stride) * stride + extra;
                    if early > self.target && early < self.last {
                        ys.push(early);
                    }
                }
            }
            if ys.len() != before {
                ys.sort_unstable();
                ys.dedup();
            }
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
        let weight = |scan: &Bundle, side: usize, slot: usize, a: usize, b: usize| {
            if !WEIGHTED {
                return 0;
            }
            let mut value = 0;
            let tail = |y| self.pins.len() - self.pins.partition_point(|p| p.0 < y);
            let rs = &sides[side];
            let mut add = |k: usize, b: &Bundle| {
                if b.end() <= scan.start() || scan.end() <= b.start() {
                    return;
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
            };
            if idx[side].valid {
                let mut bits = idx[side].crossings(a, b, scan, slot);
                while bits != 0 {
                    let k = bits.trailing_zeros() as usize;
                    add(k, rs[k]);
                    bits &= bits - 1;
                }
            } else {
                for (k, b) in rs.iter().enumerate() {
                    add(k, b);
                }
            }
            value
        };
        let flow: Vec<_> = if WEIGHTED {
            // Several candidate turns can cross the same stem.
            // Count the attached feeders once per row.
            let mut stems = vec![1usize; (self.last / stride) as usize + 1];
            for b in rails {
                if let Some(n) = stems.get_mut((b.target / stride) as usize) {
                    *n += b.members.len();
                }
            }
            ys.iter()
                .map(|&y| {
                    if y <= 0 || y >= BOTTOM || y % stride >= stride / 2 {
                        1
                    } else {
                        stems[(y / stride) as usize]
                    }
                })
                .collect()
        } else {
            vec![]
        };
        let initial_limit = limit;
        let mut limit = limit;
        let bound_tail = &mut scratch.bound;
        bound_tail.clear();
        bound_tail.resize(ys.len(), [0usize; 2]);
        // These bounds count sites before the optional pair weights.
        // A larger value could overflow when rescaled in WebAssembly.
        let impossible = initial_limit / scale;
        let last_fixed = self.pins.last().unwrap().1;
        let mut first = self.pins.len();
        for i in (0..end).rev() {
            while first > 0 && self.pins[first - 1].0 > ys[i] {
                first -= 1;
            }
            let from = active[i];
            // A lone final feeder needs no intermediate-mask bookkeeping.
            // Only its own side may take the final leg.
            if first + 1 == self.pins.len() {
                let mut best = [0, 1].map(|k| {
                    if last_fixed != 0 && usize::from(last_fixed > 0) != k {
                        impossible
                    } else {
                        (from[k] ^ active[end][k]).count_ones() as usize
                    }
                });
                let begin = i.max(root) + 1;
                for (&[a, b], &[l, r]) in bound_tail[begin..end].iter().zip(&active[begin..end]) {
                    if best[0] <= 1 && best[1] <= 1 {
                        break;
                    }
                    best[0] = best[0].min(1 + b + (from[0] ^ l).count_ones() as usize);
                    best[1] = best[1].min(1 + a + (from[1] ^ r).count_ones() as usize);
                }
                bound_tail[i] = best;
                continue;
            }
            let mut best = [impossible; 2];
            let mut need = [0u64; 2];
            // Between consecutive feeders the forced side and the set
            // of unavoidable crossings stay fixed. Visit each gap once.
            let mut extra = [0usize; 2];
            let mut j = i.max(root) + 1;
            for &(y, side, _) in &self.pins[first..] {
                let start = j;
                while j < end && ys[j] < y {
                    j += 1;
                }
                for (&[a, b], &[l, r]) in bound_tail[start..j].iter().zip(&active[start..j]) {
                    best[0] = best[0]
                        .min(1 + extra[0] + b + ((from[0] ^ l) | need[0]).count_ones() as usize);
                    best[1] = best[1]
                        .min(1 + extra[1] + a + ((from[1] ^ r) | need[1]).count_ones() as usize);
                }
                if side != 0 {
                    extra[usize::from(side < 0)] = impossible;
                    if extra[0] != 0 && extra[1] != 0 {
                        break;
                    }
                }
                if y < ys[end] {
                    let at = idx[0].ys.at(y);
                    for k in 0..2 {
                        if idx[k].valid {
                            need[k] |= from[k] ^ idx[k].active(at);
                        }
                    }
                }
            }
            for k in 0..2 {
                best[k] = best[k]
                    .min(extra[k] + ((from[k] ^ active[end][k]) | need[k]).count_ones() as usize);
            }
            bound_tail[i] = best;
        }
        // Cheapest path to a gap on each outgoing side, predecessor and slot.
        let states = &mut scratch.states;
        states.clear();
        states.resize(ys.len(), [(limit, 0, 0); 2]);
        states[root] = [(0, 0, 0); 2];
        let scan = &mut scratch.scan;
        scan.turn = 1;
        for i in 0..root {
            scan.taps.clear();
            scan.taps.extend([ys[i], self.target]);
            for (side, rs) in sides.iter().enumerate() {
                let bound = (active[i][side] ^ active[root][side]).count_ones() as usize;
                if (bound + usize::from(i > 0) + bound_tail[i][1 - side]) * scale >= limit {
                    continue;
                }
                let (cuts, slot) = idx[side].best(ends[i], ends[root], scan, rs);
                states[i][1 - side] = (
                    cuts * scale
                        + weight(scan, side, slot, ends[i], ends[root])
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
            // Reuse the moving endpoint. Only a new feeder extends this slice.
            scan.taps.extend([ys[i], ys[i]]);
            let mut k = self.pins.partition_point(|p| p.0 <= ys[i]);
            let mut forced = 0;
            let from = states[i];
            let masks = active[i];
            let start = ends[i];
            // A rail separating the first endpoint from an intermediate
            // feeder must be crossed even if both endpoints lie outside.
            // Count each such rail once, together with the endpoint bound.
            let mut required = [0u64; 2];
            let begin = i.max(root) + 1;
            for (relative, (((&to, &tail), &finish), next)) in active[begin..]
                .iter()
                .zip(&bound_tail[begin..])
                .zip(&ends[begin..])
                .zip(&mut states[begin..])
                .enumerate()
            {
                let j = begin + relative;

                while k < self.pins.len() && self.pins[k].0 <= ys[j] {
                    let (y, side, _) = self.pins[k];
                    if side != 0 {
                        forced |= 1 << usize::from(side > 0);
                    }
                    if y < ys[j] {
                        *scan.taps.last_mut().unwrap() = y;
                        scan.taps.push(y);
                        let at = idx[0].ys.at(y);
                        for side in 0..2 {
                            if idx[side].valid {
                                required[side] |= masks[side] ^ idx[side].active(at);
                            }
                        }
                    }
                    k += 1;
                }
                if forced == 3 {
                    break;
                }
                *scan.taps.last_mut().unwrap() = ys[j];
                for (side, rs) in sides.iter().enumerate() {
                    let prev = from[side].0
                        + usize::from(j < end)
                            * (scale
                                + if WEIGHTED {
                                    (self.pins.len() - k) * flow[j]
                                } else {
                                    0
                                });
                    let bound =
                        ((masks[side] ^ to[side]) | required[side]).count_ones() as usize * scale;
                    if prev + bound >= next[1 - side].0
                        || forced == (2 >> side)
                        || prev + bound + tail[1 - side] * scale >= limit
                    {
                        continue;
                    }
                    let (cuts, slot) = idx[side].best(start, finish, scan, rs);
                    if prev + cuts * scale >= next[1 - side].0 {
                        continue;
                    }
                    let cuts = cuts * scale
                        + if cuts > 0 {
                            weight(scan, side, slot, start, finish)
                        } else {
                            0
                        };
                    if prev + cuts < next[1 - side].0 {
                        next[1 - side] = (prev + cuts, i, slot);
                        if j == end {
                            // Keep a tie available for the preferred final side.
                            limit = limit.min(prev + cuts + usize::from(side == 0));
                        }
                    }
                }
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
                fixed: 0,
                lane: 0,
                ..scratch.spare.pop().unwrap_or_default()
            };
            b.taps.clear();
            b.members.clear();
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
    // Both native and web builds use the same budget. Refine whole
    // junctions after placing the individual correction branches.
    const SWEEPS: usize = 36;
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
    for d in &mut order {
        d.index_pairs();
    }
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
        reduce_pairs::<false>(d, &mut best, stride, None, &mut Allowance::default());
    }
    rebranch::<false>(&order, &mut best, stride, &mut Allowance::default());
    order.reverse();
    rebranch::<false>(&order, &mut best, stride, &mut Allowance::default());
    // A congested branch may spend one saved site only if this removes
    // more than five individual crossings. Charge each move immediately.
    let mut saved = initial.saturating_sub(cost(&best));
    for d in &order {
        reduce_pairs::<false>(
            d,
            &mut best,
            stride,
            Some(&mut saved),
            &mut Allowance::default(),
        );
    }
    // Freeze the pair and centre counts of the first feasible plan.
    // Later moves may reuse reductions, never borrow from future moves.
    let mut allowance = Allowance::default();
    for _ in 0..2 {
        let prior = cost(&best);
        if prior == 0 {
            break;
        }
        order.reverse();
        slide(&order, &mut best, stride, &mut allowance);
        for d in &order {
            reduce_pairs::<true>(d, &mut best, stride, None, &mut allowance);
        }
        rebranch::<true>(&order, &mut best, stride, &mut allowance);
        if prior == cost(&best) {
            break;
        }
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
fn planar<T: Borrow<Bundle>>(insert: &mut [(T, usize)]) -> bool {
    insert.sort_by_key(|(b, slot)| std::cmp::Reverse((b.borrow().sign, *slot)));
    insert.iter().enumerate().all(|(i, (a, _))| {
        insert[..i]
            .iter()
            .all(|(b, _)| b.borrow().sign != a.borrow().sign || b.borrow().cuts(a.borrow()) == 0)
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

fn add_turn(rail: &mut Bundle, y: i32) {
    rail.taps.insert(rail.taps.partition_point(|&t| t < y), y);
    if rail.turn == 0 && rail.members.is_empty() {
        rail.turn = y;
    }
}

// A previously shared return can still trap a feeder behind another
// branch. Detach one feeder at a time, try every surviving parent and
// each free gap, and compare complete trees before committing the move.
// A direct rejection starts upwards. Holds retain their original side.
fn rebranch<const BOUNDED: bool>(
    order: &[Destination],
    rails: &mut Vec<Bundle>,
    stride: i32,
    allowance: &mut Allowance,
) {
    let mut scratch = Default::default();
    let mut ends = vec![];
    let last_row = if BOUNDED {
        order.iter().map(|d| d.last / stride).max().unwrap_or(0)
    } else {
        0
    };
    for entry in order {
        if !(if BOUNDED { 1 } else { 2 }..=96).contains(&entry.pins.len()) {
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
        // Keep the turn limit fixed while trying alternatives for one target.
        let turn_budget = if BOUNDED {
            allowance.turns + local.iter().map(Bundle::spine_cost).sum::<usize>()
        } else {
            usize::MAX
        };
        let mut picked = Vec::new();
        let mut busy: Vec<_> = rails
            .iter()
            .filter_map(|b| (b.turn != 0).then_some(b.turn))
            .collect();
        busy.sort_unstable();
        busy.dedup();
        let used = |u: i32| busy.binary_search(&u).is_ok();
        let cap = -1 - target;
        let mut gaps = vec![];
        if !used(cap) {
            gaps.push(cap);
        }
        let mut pts = vec![cap, target];
        pts.extend(entry.pins.iter().map(|p| p.0));
        for b in &local {
            pts.extend(b.taps.iter().copied().filter(|&y| BOUNDED || y < BOTTOM));
        }
        for row in 0..entry.last / stride {
            let mut u = (row + 1) * stride - 1 - target / stride;
            while u % stride > stride / 2 + 4 && used(u) {
                u -= 1;
            }
            if u % stride > stride / 2 + 3 {
                gaps.push(u);
                pts.push(u);
            }
        }
        if BOUNDED {
            for row in 0..=last_row {
                let rank = row * stride + 1 + target / stride;
                if row * stride != target {
                    gaps.push(rank);
                }
                if row >= entry.last / stride {
                    let rank = (row + 1) * stride - 1 - target / stride;
                    gaps.push(rank);
                }
            }
            gaps.push(i32::MAX - target / stride);
            for &turn in &busy {
                for rank in [turn.saturating_sub(1), turn.saturating_add(1)] {
                    if rank != 0
                        && (!(0..BOTTOM).contains(&rank)
                            || rank % stride != 0
                                && (rank % stride > stride / 2 + 2
                                    || rank % stride < stride / 2
                                        && rank / stride != target / stride))
                    {
                        gaps.push(rank);
                    }
                }
            }
            gaps.sort_unstable();
            gaps.dedup();
            let mut next = 0;
            gaps.retain(|u| {
                while next < busy.len() && busy[next] < *u {
                    next += 1;
                }
                busy.get(next) != Some(u)
            });
            pts.extend_from_slice(&gaps);
        }
        pts.sort_unstable();
        pts.dedup();

        let grid = Grid::new(pts, stride);
        let idxs = indexes(&grid, &sides, &mut scratch);
        let mut caps = vec![];
        let gaps: Vec<_> = gaps
            .iter()
            .map(|&u| {
                let at = grid.at(u);
                let before = [idxs[0].active(at), idxs[1].active(at)];
                let row = (u, at, before, usize::from((1..BOTTOM).contains(&u)));
                if BOUNDED && row.3 == 0 {
                    caps.push(row);
                }
                row
            })
            .collect();
        let estimate = |b: &Bundle, limit: usize| {
            let k = usize::from(b.sign > 0);
            if !BOUNDED && b.end() >= BOTTOM {
                b.best_slot(&sides[k])
            } else {
                idxs[k].pair(b, &sides[k], limit)
            }
        };
        // The trial rails are cloned only when a candidate can compete.
        let mut child = Bundle {
            target,
            taps: vec![0, 0],
            members: Vec::with_capacity(1),
            ..Default::default()
        };
        let mut parent = Bundle {
            target,
            ..Default::default()
        };
        for &(y, fixed, member) in &entry.pins {
            child.members.clear();
            child.members.push(member);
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
            let turns = if BOUNDED {
                rest.iter().map(Bundle::spine_cost).sum::<usize>()
            } else {
                0
            };
            if turns > turn_budget {
                continue;
            }
            // Adding a tap can only extend the parent or add another
            // crossing. Price each surviving branch once, before considering
            // any parent, and reserve that lower bound while pricing a child.
            let slots: Vec<_> = rest
                .iter()
                .map(|b| {
                    let (cost, k) = estimate(b, usize::MAX);
                    (cost + b.spine_cost(), k)
                })
                .collect();
            let minimum: usize = slots.iter().map(|p| p.0).sum();
            if minimum > old {
                continue;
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
                    let base = minimum - slots.get(idx).map_or(0, |p| p.0);
                    let unchanged = || {
                        let mut out = Vec::with_capacity(rest.len() + 2);
                        for (j, (b, &(_, slot))) in rest.iter().zip(&slots).enumerate() {
                            if j != idx {
                                out.push((b, slot));
                            }
                        }
                        out
                    };
                    child.sign = sign;
                    let original = &rest[idx];
                    let base = base + original.spine_cost();
                    if base > old {
                        continue;
                    }
                    parent.sign = original.sign;
                    parent.fixed = original.fixed;
                    parent.lane = original.lane;
                    parent.members.clone_from(&original.members);
                    let root = if original.taps.contains(&target) {
                        target
                    } else {
                        original.turn
                    };
                    if (fixed == 0 || fixed == original.sign)
                        && (y % stride != stride / 2 + 1 || root < y)
                    {
                        parent.turn = original.turn;
                        parent.taps.clone_from(&original.taps);
                        let pos = parent.taps.partition_point(|&v| v < y);
                        parent.taps.insert(pos, y);
                        parent.members.push(member);
                        let (extra, k) = estimate(&parent, old + 1 - base);
                        if base + extra <= old {
                            let mut built = unchanged();
                            built.push((&parent, k));
                            consider::<BOUNDED>(
                                stride,
                                rails,
                                &sides,
                                built,
                                &mut picked,
                                (&mut old, &mut second),
                                allowance,
                            );
                        }
                        parent.members.pop();
                    }
                    // Both ends are on the same side. A detour on the
                    // other side can avoid a whole stack of crossing rails.
                    // Price the two ends separately. Only connect compatible
                    // gaps whose combined lower bound can still win.
                    if BOUNDED && (fixed == 0 || fixed == original.sign) && old >= minimum {
                        ends.clear();
                        let side = usize::from(original.sign > 0);
                        let outer = &idxs[side];
                        let bridge = &idxs[1 - side];
                        let root_mask = outer.active(grid.at(original.start()));
                        let source_mask = outer.active(grid.at(y));
                        let candidates = if turns == turn_budget || minimum >= old {
                            &caps
                        } else {
                            &gaps
                        };
                        for &(v, vi, masks, plus) in candidates {
                            if outer.valid
                                && original.end() < BOTTOM
                                && base + plus + (root_mask ^ masks[side]).count_ones() as usize
                                    > old
                            {
                                continue;
                            }
                            if minimum + plus > old
                                || base + plus > old
                                || turns + plus > turn_budget
                            {
                                continue;
                            }
                            parent.taps.clone_from(&original.taps);
                            parent.turn = original.turn;
                            add_turn(&mut parent, v);
                            let (q, k) = estimate(&parent, old + 1 - base - plus);
                            if base + plus + q <= old {
                                ends.push((base + plus + q, v, k, vi, masks[1 - side], plus));
                            }
                        }
                        ends.sort_by_key(|e| e.0);
                        let mut mid = Bundle {
                            target,
                            sign,
                            turn: 1,
                            taps: vec![0, 0],
                            ..Default::default()
                        };
                        let mut bottom = child.clone();
                        bottom.sign = original.sign;
                        for &(u, ui, masks, price) in candidates {
                            if ends.is_empty() {
                                break;
                            }
                            if y % stride == stride / 2 + 1 && u > y {
                                break;
                            }
                            if outer.valid
                                && minimum
                                    + price
                                    + (source_mask ^ masks[side]).count_ones() as usize
                                    > old
                            {
                                continue;
                            }
                            if minimum + price > old {
                                continue;
                            }
                            bottom.turn = u;
                            bottom.taps[0] = y.min(u);
                            bottom.taps[1] = y.max(u);
                            let (q, bx) = estimate(&bottom, old + 1 - price - minimum);
                            if q + price + minimum > old {
                                continue;
                            }
                            for &(p, v, k, vi, mask, plus) in &ends {
                                let part = price + q + p;
                                if part > old {
                                    break;
                                }
                                if u == v
                                    || turns + plus + price > turn_budget
                                    || bridge.valid
                                        && part + (mask ^ masks[1 - side]).count_ones() as usize
                                            > old
                                {
                                    continue;
                                }
                                mid.taps[0] = u.min(v);
                                mid.taps[1] = u.max(v);
                                mid.turn = v;
                                let (r, j) =
                                    bridge.best(ui.min(vi), ui.max(vi), &mid, &sides[1 - side]);
                                if r + part > old {
                                    continue;
                                }
                                let mut built = unchanged();
                                parent.turn = original.turn;
                                parent.taps.clone_from(&original.taps);
                                add_turn(&mut parent, v);
                                built.push((&parent, k));
                                built.push((&mid, j));
                                built.push((&bottom, bx));
                                consider::<true>(
                                    stride,
                                    rails,
                                    &sides,
                                    built,
                                    &mut picked,
                                    (&mut old, &mut second),
                                    allowance,
                                );
                            }
                        }
                    }
                    if fixed != 0 && fixed != sign {
                        continue;
                    }
                    // Interior turns spend one site and one spine crossing.
                    // When either quota is exhausted, only caps remain.
                    let candidates = if BOUNDED && (turns == turn_budget || minimum >= old) {
                        &caps
                    } else {
                        &gaps
                    };
                    // Different endpoint masks force a cut at any depth.
                    // Both bounds are valid before copying the trial taps.
                    let side = usize::from(sign > 0);
                    let own = &idxs[side];
                    let y_at = grid.at(y);
                    let source_mask = own.active(y_at);
                    let other = &idxs[1 - side];
                    let parent_mask = other.active(grid.at(original.start()));
                    for &(u, at, masks, spine) in candidates {
                        if y % stride == stride / 2 + 1 && u > y {
                            break;
                        }
                        let subtotal = base + spine;
                        let floor = minimum + spine;
                        if floor > old {
                            if BOUNDED {
                                continue;
                            }
                            break;
                        }
                        if own.valid {
                            let cut = (source_mask ^ masks[side]).count_ones() as usize;
                            if floor + cut > old {
                                continue;
                            }
                            if other.valid
                                && original.end() < BOTTOM
                                && subtotal
                                    + cut
                                    + (parent_mask ^ masks[1 - side]).count_ones() as usize
                                    > old
                            {
                                continue;
                            }
                        }
                        child.taps[0] = y.min(u);
                        child.taps[1] = y.max(u);
                        child.turn = u;
                        let (c, slot) = own.best(at.min(y_at), at.max(y_at), &child, &sides[side]);
                        let part = subtotal + c;
                        if floor + c > old {
                            continue;
                        }
                        parent.taps.clone_from(&original.taps);
                        parent.turn = original.turn;
                        add_turn(&mut parent, u);
                        let (delta, k) = estimate(&parent, old + 1 - part);
                        if part + delta > old {
                            continue;
                        }
                        let mut built = unchanged();
                        built.push((&parent, k));
                        built.push((&child, slot));
                        consider::<BOUNDED>(
                            stride,
                            rails,
                            &sides,
                            built,
                            &mut picked,
                            (&mut old, &mut second),
                            allowance,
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

// Shift a junction together with every feeder below it. None of the other
// destinations, taps or branch connections may move during the search.
fn slide(order: &[Destination], rails: &mut Vec<Bundle>, stride: i32, allowance: &mut Allowance) {
    let mut scratch = Default::default();
    let last_row = order.iter().map(|d| d.last / stride).max().unwrap_or(0);
    for d in order {
        let target = d.target;
        if !rails.iter().any(|b| b.target == target && b.turn != 0) {
            continue;
        }
        let (mut price, mut pairs) = pressure(stride, rails, target);
        if price == 0 {
            continue;
        }
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        let mut local = vec![];
        let mut busy = vec![];
        for b in &*rails {
            if b.turn != 0 {
                busy.push(b.turn);
            }
            if b.target == target {
                local.push(b.clone());
            } else {
                sides[usize::from(b.sign > 0)].push(b);
            }
        }
        busy.sort_unstable();
        busy.dedup();
        let mut gaps = vec![-1 - target, i32::MAX - target / stride];
        for t in &busy {
            if *t > BOTTOM && *t < i32::MAX - 1 {
                gaps.extend([*t - 1, *t + 1]);
            }
            if *t < 0 && *t >= i32::MIN + 2 {
                gaps.extend([*t - 2, *t - 1]);
            }
            if (1..BOTTOM).contains(t) {
                gaps.extend([*t - 1, *t + 1].into_iter().filter(|u| {
                    u % stride > 0 && (u % stride < stride / 2 || u % stride > stride / 2 + 2)
                }));
            }
        }
        for row in 0..=last_row {
            gaps.push((row + 1) * stride - 1 - target / stride);
            gaps.push(row * stride + 1 + target / stride);
        }
        gaps.sort_unstable();
        gaps.dedup();
        gaps.retain(|u| {
            busy.binary_search(u).is_err() && (*u < target || *u > target + stride / 2)
        });
        let mut pts = gaps.clone();
        pts.extend(local.iter().flat_map(|b| b.taps.iter().copied()));
        pts.sort_unstable();
        pts.dedup();
        if pts[0] >= 0 {
            pts.insert(0, -1 - target);
        }
        let grid = Grid::new(pts, stride);
        let idx = indexes(&grid, &sides, &mut scratch);
        let mut chosen = vec![];
        for (i, b) in local.iter().enumerate() {
            if b.turn == 0 || b.taps.contains(&target) {
                continue;
            }
            let Some(j) = local
                .iter()
                .position(|a| a.sign != b.sign && a.taps.contains(&b.turn))
            else {
                continue;
            };
            let mut cached = vec![];
            let mut fixed = 0;
            for (k, a) in local.iter().enumerate() {
                if k == i || k == j {
                    continue;
                }
                let (q, p) = a.best_slot(&sides[usize::from(a.sign > 0)]);
                fixed += q + a.spine_cost();
                cached.push((a, p));
            }
            let mut left = b.clone();
            let mut right = local[j].clone();
            let limit = left
                .taps
                .iter()
                .filter(|&&t| t % stride == stride / 2 + 1)
                .min()
                .copied()
                .unwrap_or(i32::MAX);
            let side = usize::from(left.sign > 0);
            let mut old = left.turn;
            fixed += right.spine_cost();
            for &t in &gaps {
                if t > limit || fixed + usize::from((1..BOTTOM).contains(&t)) > price {
                    continue;
                }
                if right.turn == old {
                    right.turn = t;
                }
                left.turn = t;
                for a in [&mut left, &mut right] {
                    let pos = a.taps.iter().position(|u| *u == old).unwrap();
                    a.taps[pos] = t;
                    a.taps.sort_unstable();
                }
                old = t;
                let room = price + 1 - fixed - usize::from((1..BOTTOM).contains(&t));
                let (q, k) = idx[side].pair(&left, &sides[side], room);
                if q >= room {
                    continue;
                }
                let (r, m) = idx[1 - side].pair(&right, &sides[1 - side], room - q);
                if r + q >= room {
                    continue;
                }
                let mut built = Vec::with_capacity(cached.len() + 2);
                built.extend_from_slice(&cached);
                built.push((&left, k));
                built.push((&right, m));
                consider::<true>(
                    stride,
                    rails,
                    &sides,
                    built,
                    &mut chosen,
                    (&mut price, &mut pairs),
                    allowance,
                );
            }
        }
        if !chosen.is_empty() {
            let left = sides[0].len();
            rails.retain(|b| b.target != target);
            Destination::insert(rails, left, chosen);
        }
    }
}

// A single intersection can carry several separate paths. Count these
// independently of actual changes of side through the approval axis.
#[derive(Default)]
struct Allowance {
    pairs: usize,
    turns: usize,
}
impl Allowance {
    fn accept(
        &mut self,
        before: (usize, usize),
        after: (usize, usize),
        old_turns: usize,
        turns: usize,
    ) -> bool {
        // For tied site counts give a turn through the approval chain
        // the weight of three outside path pairs. Both limits still apply.
        let key = |(sites, pairs): (usize, usize), spine| (sites, pairs + 3 * spine, spine);
        if after.1 > before.1 + self.pairs
            || turns > old_turns + self.turns
            || key(after, turns) >= key(before, old_turns)
        {
            return false;
        }
        self.pairs += before.1;
        self.pairs -= after.1;
        self.turns += old_turns;
        self.turns -= turns;
        true
    }
}

fn consider<const BOUNDED: bool>(
    stride: i32,
    rails: &[Bundle],
    sides: &[Vec<&Bundle>; 2],
    mut built: Vec<(&Bundle, usize)>,
    picked: &mut Vec<(Bundle, usize)>,
    (old, second): (&mut usize, &mut usize),
    allowance: &mut Allowance,
) {
    if !planar(&mut built) {
        return;
    }
    let score = score_tree(
        stride,
        rails,
        sides,
        &built,
        (*old + usize::from(BOUNDED), *second),
    );
    if BOUNDED {
        if score.0 > *old || score.1 > *second + allowance.pairs {
            return;
        }
        let target = built[0].0.target;
        let prior = if picked.is_empty() {
            rails
                .iter()
                .filter(|b| b.target == target)
                .map(Bundle::spine_cost)
                .sum::<usize>()
        } else {
            picked.iter().map(|b| b.0.spine_cost()).sum()
        };
        let next = built.iter().map(|b| b.0.spine_cost()).sum::<usize>();
        // One tied placement may unblock the next destination. It
        // must fit within the existing spans and introduce no exterior cap.
        if score == (*old, *second) && prior == next && picked.is_empty() {
            let previous = rails.iter().filter(|b| b.target == target);
            if !previous.clone().all(|a| {
                built
                    .iter()
                    .any(|(b, _)| a.sign == b.sign && b.start() >= a.start() && b.end() <= a.end())
            }) || built.len() > previous.count()
                || built.iter().any(|(b, _)| !(0..BOTTOM).contains(&b.turn))
            {
                return;
            }
        } else if !allowance.accept((*old, *second), score, prior, next) {
            return;
        }
    }
    if BOUNDED || score < (*old, *second) {
        *picked = built.into_iter().map(|(b, k)| (b.clone(), k)).collect();
        (*old, *second) = score;
    }
}

// Score references to trial rails directly. Only the accepted tree
// needs to own its tap and feeder arrays.
trait Rail {
    fn rail(&self) -> &Bundle;
}
impl Rail for Bundle {
    fn rail(&self) -> &Bundle {
        self
    }
}
impl<T: Borrow<Bundle>> Rail for (T, usize) {
    fn rail(&self) -> &Bundle {
        self.0.borrow()
    }
}
fn score_tree<T: Borrow<Bundle>>(
    stride: i32,
    rails: &[Bundle],
    sides: &[Vec<&Bundle>; 2],
    built: &[(T, usize)],
    limit: (usize, usize),
) -> (usize, usize) {
    let mut score = (0, 0);
    for (b, slot) in built {
        let b = b.borrow();
        if b.spine_cost() > 0 {
            score.0 += 1;
            score.1 += traffic(built, b, b.turn) * stem(rails, b.turn, stride);
        }
        for (k, &a) in sides[usize::from(b.sign > 0)].iter().enumerate() {
            if a.start() >= b.end() || b.start() >= a.end() {
                continue;
            }
            if k < *slot {
                score.1 += trace(built, b, rails, a, &mut score.0);
            } else {
                score.1 += trace(rails, a, built, b, &mut score.0);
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
#[inline(always)]
fn traffic(rails: &[impl Rail], b: &Bundle, y: i32) -> usize {
    if b.members.len() == 1 && b.taps.len() == 2 && b.start() != b.end() {
        return usize::from(b.start() <= y && y <= b.end());
    }
    branch_traffic(rails, b, y)
}

fn branch_traffic(rails: &[impl Rail], b: &Bundle, y: i32) -> usize {
    let root = if b.taps.contains(&b.target) {
        b.target
    } else {
        b.turn
    };
    let mut n = 0;
    let on_tap = y != root && b.taps.contains(&y);
    for &t in &b.taps {
        if t == root || y < root.min(t) || y > root.max(t) || (t != y && on_tap) {
            continue;
        }
        n += if b.taps.len() == b.members.len() + 1 {
            1
        } else if let Some(branch) = rails.iter().map(Rail::rail).find(|a| {
            a.target == b.target && a.sign != b.sign && a.turn == t && !a.taps.contains(&a.target)
        }) {
            traffic(rails, branch, t)
        } else {
            1
        };
    }
    n
}
#[inline(always)]
fn trace(
    a: &[impl Rail],
    outer: &Bundle,
    b: &[impl Rail],
    inner: &Bundle,
    sites: &mut usize,
) -> usize {
    let low = inner.start();
    let high = inner.end();
    if outer.start() >= high || low >= outer.end() {
        return 0;
    }
    let mut total = 0;
    for &y in &outer.taps {
        if low < y && y < high {
            *sites += 1;
            total += traffic(a, outer, y) * traffic(b, inner, y);
        }
    }
    total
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
                count += trace(rails, b, rails, a, &mut 0);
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
            cost.1 += trace(rails, outer, rails, inner, &mut cost.0);
        }
    }
    cost
}
// With neighbours fixed, compare exact merges against the best multi-turn
// path, avoiding turns claimed during the preceding polishing sweep.
fn reduce_pairs<const BOUNDED: bool>(
    d: &Destination,
    rails: &mut Vec<Bundle>,
    stride: i32,
    savings: Option<&mut usize>,
    allowance: &mut Allowance,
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
    let mut prior = if BOUNDED {
        rails
            .iter()
            .filter(|b| b.target == d.target)
            .map(Bundle::spine_cost)
            .sum::<usize>()
    } else {
        0
    };
    let mut check = |insert: Vec<(Bundle, usize)>| {
        if insert.is_empty()
            || BOUNDED
                && insert
                    .iter()
                    .any(|(b, _)| b.turn < 0 && sides.iter().flatten().any(|a| a.turn == b.turn))
        {
            return;
        }
        let score = score_tree(
            stride,
            rails,
            &sides,
            &insert,
            if weighted && !BOUNDED {
                best
            } else {
                (limit, 0)
            },
        );
        if BOUNDED {
            if score.0 > best.0 || score.1 > best.1 + allowance.pairs {
                return;
            }
            let next = insert.iter().map(|b| b.0.spine_cost()).sum::<usize>();
            if allowance.accept(best, score, prior, next) {
                prior = next;
                chosen = insert;
                best = score;
            }
            return;
        }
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
    let occupied: Vec<_> = sides
        .iter()
        .flatten()
        .filter_map(|a| (a.turn != 0).then_some(a.turn))
        .collect();
    for (pair, key) in d.options.iter().zip(&d.options_at) {
        let turn = key.turn;
        if turn != 0 && occupied.contains(&turn) {
            continue;
        }
        let mut total = usize::from(pair[0].crosses_spine());
        if idx[0].valid && idx[1].valid && total < limit {
            let mut lower = total;
            for (k, index) in idx.iter().enumerate() {
                lower += key.bound(k, index);
            }
            if lower >= limit {
                continue;
            }
        }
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
    fn reused_rails_forget_old_feeders_and_turns() {
        let mut sweep = Sweep::default();
        sweep.spare.push(Bundle {
            sign: 1,
            lane: 9,
            fixed: 1,
            target: 10,
            turn: 20,
            taps: vec![10, 20, 30],
            members: vec![(2, 0, Exit::Right)],
        });
        let next = Bundle {
            target: 40,
            sign: -1,
            taps: vec![40, 50],
            ..Default::default()
        };
        let moved = sweep.copy_rail(&next);
        assert_eq!(
            (
                moved.target,
                moved.sign,
                moved.turn,
                moved.fixed,
                moved.lane
            ),
            (40, -1, 0, 0, 0)
        );
        assert!(moved.members.is_empty());
        assert_eq!(moved.taps, next.taps);
        assert!(sweep.spare.is_empty());
    }

    #[test]
    fn crossing_savings_cannot_be_spent_twice_or_borrowed() {
        let mut budget = Allowance::default();
        // Saving a visible site cannot by itself permit a busier stem.
        assert!(!budget.accept((3, 5), (2, 6), 1, 1));
        assert!(!budget.accept((3, 5), (2, 3), 1, 2));
        assert_eq!((budget.turns, budget.pairs), (0, 0));
        assert!(budget.accept((4, 9), (3, 6), 2, 1));
        assert_eq!((budget.turns, budget.pairs), (1, 3));
        assert!(budget.accept((3, 6), (2, 9), 1, 2));
        assert_eq!((budget.turns, budget.pairs), (0, 0));
        assert!(!budget.accept((3, 6), (2, 9), 1, 2));
    }

    #[test]
    fn equal_site_and_pair_counts_prefer_one_less_spine_crossing() {
        let mut budget = Allowance::default();
        assert!(budget.accept((2, 5), (2, 5), 2, 1));
        assert_eq!((budget.turns, budget.pairs), (1, 0));
        assert!(!budget.accept((2, 5), (2, 4), 1, 2));
        assert!(!budget.accept((2, 5), (2, 6), 1, 0));
    }

    #[test]
    fn shift_shared_turn_with_both_feeders_and_preserve_forced_exits() {
        let a = (4, 0, Exit::Left);
        let b = (5, 1, Exit::Left);
        let mut rails = vec![
            Bundle {
                target: 0,
                turn: 290,
                taps: vec![290, 451, 552],
                members: vec![a, b],
                sign: -1,
                ..Default::default()
            },
            Bundle {
                target: 0,
                turn: 290,
                taps: vec![0, 290],
                sign: 1,
                ..Default::default()
            },
        ];
        let d = Destination {
            target: 0,
            last: 552,
            options: vec![],
            pins: vec![(451, -1, a), (552, -1, b)],
            early: None,
            query: Grid::default(),
            options_at: vec![],
        };
        assert_eq!(cost(&rails), 1);
        slide(&[d], &mut rails, 100, &mut Allowance::default());
        assert_eq!(cost(&rails), 0);
        assert!(rails[0].members == [a, b]);
        assert_eq!(rails[0].sign, -1);
        assert!(rails[0].turn < 0);
        assert_eq!(rails[0].turn, rails[1].turn);
        assert!(rails[1].taps.contains(&0));
    }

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
            options_at: Vec::new(),
        };
        assert_eq!(cost(&rails), 1);
        rebranch::<false>(&[d], &mut rails, 10, &mut Allowance::default());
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
