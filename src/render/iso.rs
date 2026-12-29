//! 2.5D view. Layout, routing and hit boxes stay on the flat plane and only the
//! finished drawing is projected, so both views share every coordinate.
use super::*;

/// The flat plane as seen in the isometric view.
pub(super) const PLANE: &str = "matrix(.866 .5 -.866 .5 0 0)";
/// Undo the plane so that an illustration stands upright on it.
const UPRIGHT: &str = "matrix(.57735 -.57735 1 1 0 0) scale(1.1)";
/// Space kept for an illustration on a card.
pub(super) const ICON: i32 = 64;

type Point = (f64, f64);

pub(super) fn project(x: i32, y: i32) -> Point {
    let (x, y) = (f64::from(x), f64::from(y));
    ((x - y) * 0.866, (x + y) * 0.5)
}

/// Height of the slab in pixels. The face and the walls together stay inside
/// the flat bounds, so arrowheads on any side remain visible.
pub(super) fn lift(node: &Node) -> i32 {
    match node.kind.as_str() {
        _ if node.icon().is_some() => 10,
        "database" | "cache" | "storage" | "nas" => 20,
        "document" | "data" | "io" => 8,
        _ => 12,
    }
}

pub(super) fn icon(out: &mut String, name: &str, b: Bounds, iso: bool) {
    let (x, y, stand) = if iso {
        // Far enough back to clear the text, near enough to leave the labels and
        // arrows that arrive at the top and left edges uncovered.
        (38 - b.rx, 52 - b.ry, UPRIGHT)
    } else {
        (0, ICON - 14 - b.ry, "scale(.82)")
    };
    write!(
        out,
        r##"<use href="#flow-icon-{name}" transform="translate({x} {y}) {stand}"/>"##
    )
    .unwrap();
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let rest = tag.split_once(&format!(" {name}="))?.1;
    let quote = rest.chars().next()?;
    rest[1..].split_once(quote).map(|(value, _)| value)
}

fn arc(out: &mut Vec<Point>, (x, y): Point, (rx, ry): Point, from: f64, turn: f64, steps: i32) {
    for i in 0..=steps {
        let angle = from + turn * f64::from(i) / f64::from(steps);
        out.push((x + rx * angle.cos(), y + ry * angle.sin()));
    }
}

// Clockwise outline of the first shape. The renderer emits every tag read here.
fn outline(tag: &str) -> Option<Vec<Point>> {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};
    let number = |name: &str| attr(tag, name).and_then(|v| v.parse::<f64>().ok());
    let mut points = Vec::new();
    if tag.starts_with("<rect ") {
        let (x, y) = (number("x")?, number("y")?);
        let (w, h) = (number("width")?, number("height")?);
        let r = number("rx").unwrap_or(0.).min(w / 2.).min(h / 2.);
        for (cx, cy, from) in [
            (x + r, y + r, PI),
            (x + w - r, y + r, -FRAC_PI_2),
            (x + w - r, y + h - r, 0.),
            (x + r, y + h - r, FRAC_PI_2),
        ] {
            arc(&mut points, (cx, cy), (r, r), from, FRAC_PI_2, 6);
        }
    } else if tag.starts_with("<circle ") || tag.starts_with("<ellipse ") {
        let radius = number("r");
        let radii = (radius.or(number("rx"))?, radius.or(number("ry"))?);
        arc(
            &mut points,
            (number("cx")?, number("cy")?),
            radii,
            -FRAC_PI_2,
            TAU,
            32,
        );
    } else {
        let path = attr(tag, "d")?;
        let mut control = (0., 0.);
        let mut commands = path
            .char_indices()
            .filter(|(_, c)| c.is_ascii_alphabetic())
            .peekable();
        while let Some((i, command)) = commands.next() {
            let end = commands.peek().map_or(path.len(), |(i, _)| *i);
            let values: Vec<f64> = path[i + 1..end]
                .split_whitespace()
                .map(str::parse)
                .collect::<Result<_, _>>()
                .ok()?;
            let last = points.last().copied().unwrap_or_default();
            match (command, values.as_slice()) {
                ('M' | 'L', pairs) => {
                    points.extend(pairs.as_chunks().0.iter().map(|&[x, y]| (x, y)))
                }
                ('H', &[x]) => points.push((x, last.1)),
                ('V', &[y]) => points.push((last.0, y)),
                // Only the wavy edge of a document uses relative curves.
                ('q', &[_, _, x, y]) | ('t', &[x, y]) => {
                    control = match values.as_slice() {
                        &[cx, cy, ..] if command == 'q' => (cx, cy),
                        _ => (x - control.0, y - control.1),
                    };
                    for step in 1..=6 {
                        let t = f64::from(step) / 6.;
                        let at = |from: f64, by: f64, to: f64| {
                            from + 2. * t * (1. - t) * by + t * t * to
                        };
                        points.push((at(last.0, control.0, x), at(last.1, control.1, y)));
                    }
                }
                ('Z', []) => break,
                _ => return None,
            }
        }
    }
    (points.len() > 2).then_some(points)
}

fn trace(out: &mut String, points: impl Iterator<Item = Point>) {
    for (i, (x, y)) in points.enumerate() {
        write!(out, "{}{x:.1} {y:.1}", if i == 0 { 'M' } else { 'L' }).unwrap();
    }
    out.push('Z');
}

/// Turn a finished flat node into a slab: walls first, then the raised face.
pub(super) fn raise(out: &mut String, markup: &str, lift: i32) {
    let Some(((head, body), end)) = markup
        .find("<g data-flow-box=")
        .and_then(|at| {
            markup[at..]
                .find("</title>")
                .map(|i| at + i + "</title>".len())
        })
        .map(|at| markup.split_at(at))
        .and_then(|(head, body)| Some(((head, body.strip_suffix("</g>")?), "</g>")))
    else {
        out.push_str(markup);
        return;
    };
    out.push_str(head);
    let half = f64::from(lift) / 2.;
    let face = body
        .split_inclusive('>')
        .find(|tag| attr(tag, "fill").is_some_and(|fill| fill != "none"));
    if let Some(tag) = face
        && let Some(points) = outline(tag)
    {
        let mut runs: Vec<(i32, Vec<Point>)> = Vec::new();
        for (i, &a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            // Outward normal of a clockwise edge. The viewer sees +x and +y.
            let (nx, ny) = (b.1 - a.1, a.0 - b.0);
            let length = nx.hypot(ny);
            if length < 0.01 || nx + ny < 0.01 * length {
                continue;
            }
            // Light comes from the left, so walls darken towards +x.
            let tone = (nx / length * 4.).round().max(0.) as i32;
            match runs.last_mut() {
                Some((t, run)) if *t == tone && run.last() == Some(&a) => run.push(b),
                _ => runs.push((tone, vec![a, b])),
            }
        }
        // The colours keep the quoting of the face: theme swaps and explicit
        // palettes then treat the walls the same way.
        let quote = if tag.contains(" fill='") { '\'' } else { '"' };
        let (fill, stroke) = (
            attr(tag, "fill").unwrap(),
            attr(tag, "stroke").unwrap_or("none"),
        );
        let wall = |out: &mut String, run: &[Point]| {
            let (near, far) = (run.iter(), run.iter().rev());
            trace(
                out,
                near.map(|&(x, y)| (x + half, y + half))
                    .chain(far.map(|&(x, y)| (x - half, y - half))),
            );
        };
        // One outlined body, then a borderless tone for each direction.
        let mut body: Vec<Point> = Vec::new();
        for (_, run) in &runs {
            let joined = body.last() == run.first();
            body.extend(&run[usize::from(joined)..]);
        }
        out.push_str("<path d=\"");
        wall(out, &body);
        write!(
            out,
            "\" fill={quote}{fill}{quote} stroke={quote}{stroke}{quote} stroke-width=\"1.6\"/>"
        )
        .unwrap();
        for (tone, run) in &runs {
            out.push_str("<path d=\"");
            wall(out, run);
            let dark = 0.1 + f64::from(*tone) * 0.06;
            write!(out, r##"" fill="#0b1f3a" fill-opacity="{dark:.2}"/>"##).unwrap();
        }
    }
    write!(
        out,
        r#"<g class="face" transform="translate(-{half} -{half})">{body}</g>{end}"#
    )
    .unwrap();
}
