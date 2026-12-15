//! Place side annotations against the actual target bounds. Notes are outside
//! the process graph and never add a synthetic dependency to its topology.
use super::*;

fn field<'a>(node: &'a Node, name: &str) -> &'a str {
    node.properties.get(name).map_or("", String::as_str)
}
fn anchor(n: &Node, d: &Diagram, boxes: &[Bounds]) -> Option<Bounds> {
    let target = field(n, "uml.note.target");
    let resolve = |name: &str| d.nodes.iter().position(|n| n.id == name).map(|i| boxes[i]);
    if field(n, "uml.note.side") == "link" {
        let e = d.edges.get(target.parse::<usize>().ok()?)?;
        let (a, b) = (resolve(&e.from)?, resolve(&e.to)?);
        return Some(Bounds {
            x: (a.x + b.x) / 2,
            y: (a.y + b.y) / 2,
            rx: 0,
            ry: 0,
        });
    }
    resolve(target)
}
fn extent(d: &Diagram, boxes: &[Bounds]) -> Bounds {
    let mut rect = Canvas::default();
    for (n, &b) in d.nodes.iter().zip(boxes) {
        if !n.properties.contains_key("uml.note.side") {
            rect.include(b.x, b.y, b.rx, b.ry);
        }
    }
    let (l, t, r, b) = rect.extent.unwrap_or((0, 0, 50, 50));
    Bounds {
        x: (l + r) / 2,
        y: (t + b) / 2,
        rx: (r - l) / 2,
        ry: (b - t) / 2,
    }
}

pub(super) fn place(d: &Diagram, boxes: &mut [Bounds]) {
    if !d
        .nodes
        .iter()
        .any(|n| n.properties.contains_key("uml.note.side"))
    {
        return;
    }
    let outer = extent(d, boxes);
    let mut left = outer.y - outer.ry;
    let mut right = left;
    let mut top = left - 20;
    let mut bottom = outer.y + outer.ry + 20;
    for (i, n) in d.nodes.iter().enumerate() {
        let mut b = boxes[i];
        let side = field(n, "uml.note.side");
        if side.is_empty() || side == "floating" {
            continue;
        }
        let reference = anchor(n, d, boxes).unwrap_or(outer);
        let aligned_x = match field(n, "ink.align") {
            "left" => reference.x - reference.rx + b.rx,
            "right" => reference.x + reference.rx - b.rx,
            _ => reference.x,
        };
        let margin = style::metric(n, "ink.margin").unwrap_or(0);
        match side {
            "left" => {
                b.x = outer.x - outer.rx - b.rx - 56;
                b.y = reference.y.max(left + b.ry);
                left = b.y + b.ry + 16;
            }
            "right" | "link" => {
                b.x = outer.x + outer.rx + b.rx + 56;
                b.y = reference.y.max(right + b.ry);
                right = b.y + b.ry + 16;
            }
            "header" | "top" | "mainframe" => {
                b.x = aligned_x;
                b.y = top - b.ry - margin;
                top = b.y - b.ry - 18;
            }
            _ => {
                b.x = aligned_x;
                b.y = bottom + b.ry + margin;
                bottom = b.y + b.ry + 18;
            }
        }
        boxes[i] = b;
    }
}

pub(super) fn leaders(canvas: &mut Canvas, d: &Diagram, boxes: &[Bounds]) {
    for (i, n) in d.nodes.iter().enumerate() {
        let Some(a) = n
            .properties
            .get("uml.note.target")
            .and_then(|_| anchor(n, d, boxes))
        else {
            continue;
        };
        let b = boxes[i];
        let (x, y, tx, ty) = match field(n, "uml.note.side") {
            "left" => (a.x - a.rx, a.y, b.x + b.rx, b.y),
            "right" | "link" => (a.x + a.rx, a.y, b.x - b.rx, b.y),
            "top" => (a.x, a.y - a.ry, b.x, b.y + b.ry),
            _ => (a.x, a.y + a.ry, b.x, b.y - b.ry),
        };
        write!(canvas.body,r##"<path class="note-anchor" d="M{x} {y}L{tx} {ty}" fill="none" stroke="#98814f" stroke-dasharray="4 4"/>"##).unwrap();
    }
}
