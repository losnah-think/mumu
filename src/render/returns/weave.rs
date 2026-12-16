//! Reroute a shared return through several free gaps along the approval spine.
//! Each intervening segment can use a different depth on its side of the spine.
use super::*;

// Vertical rank, forced side (zero is free), and original row, edge and exit.
pub(super) type Pin = (i32, i32, (usize, usize, Exit));

// Count one physical intersection per crossing of two rails, including
// every internal change of side. Caps above the start miss the spine.
fn cost(rails: &[Bundle]) -> usize {
    let mut total = 0;
    for (i, b) in rails.iter().enumerate() {
        total += usize::from(b.turn > 0 && !b.taps.contains(&b.target));
        for a in &rails[..i] {
            if a.sign == b.sign {
                total += b.cuts(a);
            }
        }
    }
    total
}

impl Destination {
    fn route(&self, rails: &mut Vec<Bundle>, stride: i32, pass: usize) {
        rails.retain(|b| b.target != self.target);
        let mut sides: [Vec<&Bundle>; 2] = Default::default();
        for b in rails.iter() {
            sides[usize::from(b.sign > 0)].push(b);
        }
        let left = sides[0].len();
        let (cost, pair, positions) = self.best_pair(&sides, false);
        // Sometimes take a tie to expose different options for neighbouring routes.
        let limit = cost + usize::from(pass.is_multiple_of(4));
        let mut insert = if limit > 1 {
            self.switches(&sides, stride, pass, limit)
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
        // All negatives precede the positives. Segments on the same side have
        // disjoint spans and can be inserted from the outside in.
        insert.sort_by_key(|(b, slot)| std::cmp::Reverse((b.sign, *slot)));
        for (b, slot) in insert {
            rails.insert(if b.sign < 0 { slot } else { left + slot }, b);
        }
    }

    fn switches(
        &self,
        sides: &[Vec<&Bundle>; 2],
        stride: i32,
        pass: usize,
        limit: usize,
    ) -> Vec<(Bundle, usize)> {
        // Sample different gaps on successive passes in very large drawings.
        let span = (self.last - self.target) / stride;
        let samples = span.min(if pass % 4 == 3 { 56 } else { 23 });
        // A return may approach its destination from above. Try a cap over
        // the start and gaps before the destination, then move monotonically
        // toward the last source so the route cannot cross itself.
        let mut ys = vec![-1 - self.target];
        let count = self.target / stride;
        let prefix = count.min(5);
        for i in 0..prefix {
            let gap = if count == prefix {
                i
            } else {
                (i * count + pass as i32 % prefix) / prefix
            };
            ys.push((gap + 1) * stride - 1 - count);
        }
        let root = ys.len();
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
        if let Some(extra) = self.early {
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
        let mut active = vec![[0u128; 2]; ys.len() + 1];
        for (side, list) in sides.iter().enumerate() {
            for (k, b) in list.iter().take(128).enumerate() {
                let from = ys.partition_point(|&y| y <= b.start());
                let to = ys.partition_point(|&y| y < b.end());
                active[from][side] ^= 1 << k;
                active[to][side] ^= 1 << k;
            }
        }
        for i in 1..ys.len() {
            for side in 0..2 {
                active[i][side] ^= active[i - 1][side];
            }
        }
        // Cheapest path to a gap on each outgoing side, predecessor and slot.
        let mut states = vec![[(limit, 0, 0); 2]; ys.len()];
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
                let (cuts, slot) = scan.best_slot(rs);
                states[i][1 - side] = (cuts + usize::from(i > 0), root, slot);
            }
        }
        for i in 0..end {
            if states[i].iter().all(|v| v.0 >= limit) {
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
                    if prev + bound >= states[j][1 - side].0 || forced == (2 >> side) {
                        continue;
                    }
                    let (cuts, slot) = scan.best_slot(rs);
                    if prev + cuts < states[j][1 - side].0 {
                        states[j][1 - side] = (prev + cuts, i, slot);
                    }
                }
                scan.taps.pop();
            }
        }
        let mut side = usize::from(states[end][1].0 < states[end][0].0);
        if states[end][side].0 >= limit {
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

fn size(d: &Diagram, links: &[Link], boxes: &[Bounds], wires: &[Option<Wire>]) -> Point {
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
    let passes = (2_500_000 / n / n).min(224);
    if passes == 0 {
        return;
    }
    let mut best = std::mem::take(&mut plan.rails);
    let mut price = cost(&best);
    if price == 0 {
        return;
    }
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
        if y < spare {
            dest.early = Some(y);
        }
    }
    best.sort_by_key(|b| b.sign);
    add_turns(&mut order, &plan.rows, links, &rank);
    let budget = size(d, links, boxes, wires);
    let mut accepted = price;
    let mut current = vec![];
    // Deterministic block removal lets adjacent returns trade sides together.
    // Restart from the best layout and vary both block size and traversal.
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
            dest.route(&mut current, stride, pass);
        }
        let total = cost(&current);
        if total < price {
            price = total;
            best.clone_from(&current);
        }
        if total >= accepted {
            continue;
        }
        number_lanes(&mut current, true);
        (plan.lanes, plan.bends) = tracks(&current, &mut plan.rows, links);
        let mut candidate = boxes.to_vec();
        plan.place(d, links, &mut candidate, spacing);
        let mut paths = spine_wires(d, links, &candidate, plan);
        for margin in [10, 8] {
            compact::pack_with_margin(d, links, &mut candidate, &mut paths, margin);
            let (w, h) = size(d, links, &candidate, &paths);
            if w <= budget.0 && h <= budget.1 {
                accepted = total;
                boxes.copy_from_slice(&candidate);
                *wires = paths;
                break;
            }
        }
        if accepted == 0 {
            break;
        }
    }
}
