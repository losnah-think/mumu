//! Price all possible insertion depths against a fixed, ordered side.
//! A bit represents a rail. A column of four bits holds its tap count.
//! For larger inputs or coincident taps, use the exact scalar scan.
use super::Bundle;

// Bit-sliced counts: each bit position is a rail, in slot order.
#[derive(Default, Clone, Copy)]
struct Counts([u64; 4]);
impl Counts {
    #[inline(always)]
    fn add(&mut self, mut carry: u64) {
        for plane in &mut self.0 {
            let old = *plane;
            *plane ^= carry;
            carry &= old;
        }
    }
    #[inline(always)]
    fn sub(mut self, rhs: Self) -> Self {
        let mut borrow = 0;
        for (a, b) in self.0.iter_mut().zip(rhs.0) {
            let diff = *a ^ b;
            let next = (!*a & b) | (!diff & borrow);
            *a = diff ^ borrow;
            borrow = next;
        }
        self
    }
    #[inline(always)]
    fn min_slot(self, outside: Self) -> (usize, usize) {
        // Crossing this slot adds self, removes outside.
        let mut earlier = 0u64;
        let mut differ = 0u64;
        for (a, b) in self.0.into_iter().zip(outside.0) {
            earlier = (earlier & !(a ^ b)) | (a & !b);
            differ |= a ^ b;
        }
        // A minimum is at slot zero or directly after the last improving
        // move before a worsening one. Skip neutral and monotone runs.
        let mut best = (usize::MAX, 0);
        let mut beneficial = differ & !earlier;
        loop {
            let slot = (64 - beneficial.leading_zeros()) as usize;
            let before = if slot == 64 {
                !0u64
            } else {
                (1u64 << slot) - 1
            };
            let mut total = 0usize;
            for (i, (a, b)) in self.0.into_iter().zip(outside.0).enumerate() {
                total += (((a & before) | (b & !before)).count_ones() as usize) << i;
            }
            if total <= best.0 {
                best = (total, slot);
            }
            let worse = earlier & before;
            if worse == 0 {
                break;
            }
            let stop = 63 - worse.leading_zeros();
            beneficial &= (1u64 << stop) - 1;
        }
        best
    }
}
#[derive(Default, Copy, Clone)]
pub(super) struct Slice {
    active: u64,
    count: Counts,
}

#[derive(Default)]
pub(in super::super) struct Grid {
    pts: Vec<i32>,
    rows: Vec<([i32; 4], usize)>,
    stride: i32,
    regular: usize,
}
impl Grid {
    pub(super) fn new(pts: Vec<i32>, stride: i32) -> Self {
        // Each row normally contains at most two pins and two turns.
        // All ranks below zero sit above the spine. Extra turns in a
        // busy gap are handled by the short overflow scan in at().
        let mut k = pts.partition_point(|&v| v < 0);
        // Caps below the last row have a virtual rank near i32::MAX.
        // Never expand that rank into a dense table of empty rows.
        let regular = pts.partition_point(|&v| v < super::BOTTOM);
        let end = pts[..regular].last().copied().unwrap_or(-stride);
        let n = (end / stride + 1).max(0) as usize;
        let mut rows = Vec::with_capacity(n);
        for row in 0..n as i32 {
            let mut local = [i32::MAX; 4];
            let base = k;
            while k < pts.len() && pts[k] / stride == row {
                if k - base < local.len() {
                    local[k - base] = pts[k];
                }
                k += 1;
            }
            rows.push((local, base));
        }
        Self {
            pts,
            rows,
            stride,
            regular,
        }
    }
    #[inline(always)]
    pub(super) fn at(&self, y: i32) -> usize {
        if y >= super::BOTTOM {
            return self.regular + self.pts[self.regular..].partition_point(|&v| v < y);
        }
        if y < 0 {
            return self.pts.partition_point(|&v| v < y);
        }
        if let Some(&([a, b, c, d], k)) = self.rows.get((y / self.stride) as usize) {
            let mut pos = k
                + usize::from(a < y)
                + usize::from(b < y)
                + usize::from(c < y)
                + usize::from(d < y);
            if d < y {
                while pos < self.pts.len() && self.pts[pos] < y {
                    pos += 1;
                }
            }
            pos
        } else {
            self.regular
        }
    }
}
pub(super) struct Index<'a> {
    points: &'a mut [Slice],
    pub(super) ys: &'a Grid,
    pub(super) valid: bool,
}
impl<'a> Index<'a> {
    pub(super) fn new(ys: &'a Grid, rs: &[&Bundle], scratch: &'a mut Vec<Slice>) -> Self {
        scratch.clear();
        scratch.resize(ys.pts.len() + 1, Slice::default());
        let points = scratch.as_mut_slice();
        let mut valid = rs.len() <= 64;
        for (k, b) in rs.iter().take(64).enumerate() {
            let bit = 1u64 << k;
            if let [start, end] = b.taps[..] {
                let (i, j) = (ys.at(start), ys.at(end));
                let same = ys.pts.get(i) == Some(&start);
                valid &= !same && ys.pts.get(j) != Some(&end);
                points[i + usize::from(same)].active ^= bit;
                points[j].active ^= bit;
                points[i].count.0[0] ^= bit;
                points[j].count.0[0] ^= bit;
                points[j].count.0[1] ^= bit;
                continue;
            }
            valid &= b.taps.len() <= 15;
            for (i, &v) in b.taps.iter().enumerate() {
                let j = ys.at(v);
                let equal = ys.pts.get(j) == Some(&v);
                valid &= !equal;
                if i == 0 || i + 1 == b.taps.len() {
                    points[j + usize::from(equal && i == 0)].active ^= bit;
                }
                // Increment i to i+1 by flipping the low bit and all carries.
                // Prefix XOR below reconstructs counts at each query point.
                let p = &mut points[j];
                p.count.0[0] ^= bit;
                if i & 1 == 1 {
                    p.count.0[1] ^= bit;
                }
                if i & 3 == 3 {
                    p.count.0[2] ^= bit;
                }
                if i & 7 == 7 {
                    p.count.0[3] ^= bit;
                }
            }
        }
        let mut prev = Slice::default();
        for p in &mut *points {
            p.active ^= prev.active;
            for (a, b) in p.count.0.iter_mut().zip(prev.count.0) {
                *a ^= b;
            }
            prev = *p;
        }
        Self { points, ys, valid }
    }
    // Select only rails that contribute a weighted intersection. Below
    // the insertion point we cross at a new tap, above it at an old tap.
    pub(super) fn crossings(&self, a: usize, b: usize, scan: &Bundle, slot: usize) -> u64 {
        let before = if slot == 64 { !0 } else { (1u64 << slot) - 1 };
        let start = self.points[a];
        let end = self.points[b];
        let mut inner = start.active | end.active;
        for &y in &scan.taps[1..scan.taps.len() - 1] {
            inner |= self.active(self.ys.at(y));
        }
        let mut outer = 0;
        for (x, y) in start.count.0.into_iter().zip(end.count.0) {
            outer |= x ^ y;
        }
        inner & before | outer & !before
    }
    pub(super) fn active(&self, i: usize) -> u64 {
        self.points[i].active
    }

    #[inline]
    pub(super) fn pair(&self, b: &Bundle, rs: &[&Bundle], limit: usize) -> (usize, usize) {
        if b.turn == 0 && b.members.is_empty() {
            return (0, 0);
        }
        let start = self.ys.at(b.start());
        let end = self.ys.at(b.end());
        let bound = (self.points[start].active ^ self.points[end].active).count_ones() as usize;
        if bound >= limit && self.valid {
            return (limit, 0);
        }
        // Every rail separating even one feeder from the other two
        // must be crossed at least once, regardless of depth.
        if self.valid && b.taps.len() > 2 {
            let mid = self.points[self.ys.at(b.taps[1])].active;
            let l = self.points[start].active;
            let r = self.points[end].active;
            if ((l ^ mid) | (mid ^ r)).count_ones() as usize >= limit {
                return (limit, 0);
            }
        }
        self.best(start, end, b, rs)
    }
    #[inline(always)]
    pub(super) fn best(&self, a: usize, b: usize, scan: &Bundle, rs: &[&Bundle]) -> (usize, usize) {
        if !self.valid || scan.taps.len() > 15 {
            return scan.best_slot(rs);
        }
        let left = self.points[a];
        let right = self.points[b];
        // The candidate crosses each rail once per candidate tap in its
        // span. In the opposite order count existing taps in the new span.
        let mut inside = Counts([left.active ^ right.active, left.active & right.active, 0, 0]);
        for y in &scan.taps[1..scan.taps.len() - 1] {
            inside.add(self.points[self.ys.at(*y)].active);
        }
        let ret = inside.min_slot(right.count.sub(left.count));
        debug_assert_eq!(ret, scan.best_slot(rs));
        ret
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rail(taps: Vec<i32>) -> Bundle {
        Bundle {
            taps,
            turn: 1,
            ..Bundle::default()
        }
    }

    #[test]
    fn cached_slots_match_the_scalar_scan_including_ties_and_overflow() {
        let grid = Grid::new(
            std::iter::once(-7).chain((0..40).map(|i| 2 * i)).collect(),
            16,
        );
        for y in -10..100 {
            assert_eq!(grid.at(y), grid.pts.partition_point(|&v| v < y));
        }
        let mut rails = vec![];
        for i in 0..=65 {
            let refs: Vec<_> = rails.iter().collect();
            let mut buf = vec![];
            let index = Index::new(&grid, &refs, &mut buf);
            assert_eq!(index.valid, i <= 64);
            for k in 0..20 {
                let scan = rail((k..k + 2 + k).map(|v| 2 * v).collect());
                let (cost, slot) = scan.best_slot(&refs);
                assert_eq!(index.pair(&scan, &refs, cost + 1), (cost, slot));
                assert_eq!(index.pair(&scan, &refs, cost).0, cost);
            }
            let mut taps: Vec<_> = (0..2 + i % 14)
                .map(|j| 1 + 2 * ((i * 7 + j * 11) % 40))
                .collect();
            taps.sort_unstable();
            rails.push(rail(taps));
        }
    }

    #[test]
    fn shared_coordinates_and_large_tap_counts_fall_back_without_truncation() {
        let grid = Grid::new(vec![-1, 0, 4, 10, 30], 16);
        let scan = rail(vec![0, 10, 30]);
        for other in [
            rail(vec![4, 13]),
            rail((0..16).map(|i| 2 * i + 1).collect()),
        ] {
            let refs = [&other];
            let mut buf = vec![];
            let index = Index::new(&grid, &refs, &mut buf);
            assert!(!index.valid);
            assert_eq!(index.pair(&scan, &refs, usize::MAX), scan.best_slot(&refs));
        }
    }

    #[test]
    fn exterior_caps_are_ordered_without_allocating_phantom_rows() {
        use super::super::BOTTOM;
        let grid = Grid::new(vec![-28, -6, -5, 4, 26, BOTTOM + 9, i32::MAX - 1], 16);
        assert_eq!(grid.rows.len(), 2);
        for y in [
            -29,
            -28,
            -16,
            -6,
            -5,
            -4,
            0,
            4,
            12,
            26,
            31,
            32,
            55,
            BOTTOM,
            BOTTOM + 9,
            BOTTOM + 10,
            i32::MAX,
        ] {
            assert_eq!(grid.at(y), grid.pts.partition_point(|&v| v < y));
        }
        let a = rail(vec![7, 25, i32::MAX]);
        let b = rail(vec![1, 23, BOTTOM + 8]);
        let side = [&a, &b];
        let mut buf = vec![];
        let index = Index::new(&grid, &side, &mut buf);
        assert!(index.valid);
        for taps in [vec![4, 26, BOTTOM + 9], vec![-5, 4, 26, i32::MAX - 1]] {
            let line = rail(taps);
            let expected = line.best_slot(&side);
            for limit in 0..=expected.0 + 1 {
                let found = index.pair(&line, &side, limit);
                assert_eq!(found.0.min(limit), expected.0.min(limit));
                if found.0 < limit {
                    assert_eq!(found, expected);
                }
            }
        }
    }
}
