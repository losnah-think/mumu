//! Remove unoccupied strips after routing. A monotone coordinate map keeps
//! every turn, crossing and endpoint in order. Protected intervals translate
//! as rigid units so shapes, text, arrowheads and diagonal exits keep their size.
use super::{Bounds, Diagram, Label, edge_width, guard, returns::Wire};

#[derive(Default)]
struct Axis {
    bands: Vec<(i32, i32)>,
}

impl Axis {
    fn keep(&mut self, p: i32, radius: i32) {
        self.bands.push((p - radius, p + radius));
    }
    // Replace intervals by breakpoints and cumulative shifts.
    fn pack(&mut self) {
        self.bands.sort_unstable();
        let mut end = None;
        let mut shift = 0;
        let mut size = 0;
        for i in 0..self.bands.len() {
            let (lo, hi) = self.bands[i];
            if let Some(prev) = end
                && lo > prev
            {
                shift += lo - prev;
                self.bands[size] = (lo, shift);
                size += 1;
            }
            end = Some(hi.max(end.unwrap_or(hi)));
        }
        self.bands.truncate(size);
    }
    fn at(&self, p: i32) -> i32 {
        let i = self.bands.partition_point(|&(x, _)| x <= p);
        if i == 0 { p } else { p - self.bands[i - 1].1 }
    }
}

pub(super) fn pack(
    d: &Diagram,
    links: &[(usize, usize, &str)],
    boxes: &mut [Bounds],
    wires: &mut [Option<Wire>],
) {
    pack_with_margin(d, links, boxes, wires, 10);
}

// Keep the full clearance on the side facing the boxes. Dense outer
// rails with a three-pixel bridge need seven pixels between centres.
pub(super) fn pack_with_margin(
    d: &Diagram,
    links: &[(usize, usize, &str)],
    boxes: &mut [Bounds],
    wires: &mut [Option<Wire>],
    margin: i32,
) {
    if wires.iter().any(Option::is_none)
        || d.nodes.first().is_some_and(|node| {
            node.properties.contains_key("ink.rankGap")
                || node.properties.contains_key("ink.nodeGap")
        })
    {
        return;
    }
    let wire = if margin == 1 {
        5
    } else if margin == 2 {
        7
    } else {
        margin.max(8)
    };
    let label_pad = if margin <= 2 {
        11
    } else if margin < 8 {
        8
    } else {
        10
    };
    let (mut x, mut y) = (Axis::default(), Axis::default());
    for (node, b) in d.nodes.iter().zip(boxes.iter()) {
        x.keep(
            b.x,
            b.rx + if margin == 1 { 6 } else { (margin + 2).max(5) },
        );
        y.keep(
            b.y,
            b.ry + if margin == 1 {
                2
            } else if margin == 2 {
                7
            } else {
                margin.max(4) + 4
            },
        );
        match node.kind.as_str() {
            "start" => y.keep(b.y - b.ry - 32, 28),
            "end" => y.keep(b.y + b.ry + 32, 28),
            _ => (),
        }
    }
    for (&(i, _, text), w) in links.iter().zip(wires.iter().flatten()) {
        for &(px, py) in &w.points {
            if margin == 1 && px != 0 {
                if px > 0 {
                    x.bands.push((px - 4, px + 3));
                } else {
                    x.bands.push((px - 3, px + 4));
                }
            } else {
                x.keep(
                    px,
                    if margin == 1 {
                        4
                    } else if margin == 2 {
                        5
                    } else {
                        wire
                    },
                );
            }
            y.keep(py, wire);
        }
        for s in w.points.windows(2) {
            let [(a, b), (c, e)] = [s[0], s[1]];
            // A bridge over the central stem needs two more pixels
            // above the horizontal stroke to clear the approval guard.
            if margin == 1 && b == e && a.min(c) < 0 && a.max(c) > 0 {
                y.keep(b - 1, 6);
            }
            if a != c && b != e {
                x.keep((a + c) / 2, (a - c).abs() / 2 + 1);
                y.keep((b + e) / 2, (b - e).abs() / 2 + 1);
            }
        }
        if !text.is_empty() {
            let node = &d.nodes[i];
            let label = if node.kind == "decision" {
                Label::new(&guard(text), 160)
            } else {
                Label::new(text, edge_width(d.kind))
            }
            .styled(node, "arrow.");
            x.keep(w.label.0, label.w / 2 + label_pad);
            // A guard on the inner leg of a retry already sits between
            // two protected boxes. Do not reserve the same padding twice.
            let inside = margin == 1
                && w.points.len() == 4
                && w.points[1].0 == w.label.0
                && w.points[2].0 == w.label.0
                && w.points[1].1 > w.points[2].1;
            y.keep(w.label.1, label.h / 2 + if inside { 0 } else { 5 });
        }
    }
    x.pack();
    y.pack();
    for b in boxes {
        b.x = x.at(b.x);
        b.y = y.at(b.y);
    }
    for (w, &(_, _, text)) in wires.iter_mut().zip(links) {
        let Some(w) = w else { continue };
        for p in &mut w.points {
            *p = (x.at(p.0), y.at(p.1));
        }
        if !text.is_empty() {
            w.label = (x.at(w.label.0), y.at(w.label.1));
        }
    }
}
