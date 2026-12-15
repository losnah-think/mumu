use super::*;
use std::collections::{HashMap, VecDeque};

#[derive(Default)]
struct Node {
    label: String,
    outgoing: Vec<(usize, f64)>,
    parents: usize,
    input: f64,
    output: f64,
    depth: usize,
    x: f64,
    y: f64,
}
fn csv(s: &str) -> Result<Vec<String>, String> {
    let mut values = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"')
            }
            '"' => quoted = !quoted,
            ',' if !quoted => {
                values.push(field.trim().to_string());
                field.clear()
            }
            _ => field.push(ch),
        }
    }
    values.push(field.trim().to_string());
    if quoted || values.len() != 3 || values.iter().any(String::is_empty) {
        return Err(BAD.into());
    }
    Ok(values)
}
pub(super) fn sankey(mut c: Chart, lines: Vec<&str>) -> Render {
    let mut nodes: Vec<Node> = vec![];
    let mut index = HashMap::new();
    for s in lines {
        let row = csv(s)?;
        let mut id = |key: &str| {
            *index.entry(key.to_string()).or_insert_with(|| {
                nodes.push(Node {
                    label: key.into(),
                    ..Node::default()
                });
                nodes.len() - 1
            })
        };
        let (a, b, v) = (id(&row[0]), id(&row[1]), number(&row[2])?);
        if v <= 0. {
            return Err(BAD.into());
        }
        nodes[a].outgoing.push((b, v));
        nodes[a].output += v;
        nodes[b].input += v;
        nodes[b].parents += 1;
    }
    let mut queue = nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| (n.parents == 0).then_some(i))
        .collect::<VecDeque<_>>();
    let mut layers: Vec<Vec<usize>> = vec![];
    while let Some(i) = queue.pop_front() {
        let depth = nodes[i].depth;
        if layers.len() == depth {
            layers.push(vec![])
        }
        layers[depth].push(i);
        for j in 0..nodes[i].outgoing.len() {
            let to = nodes[i].outgoing[j].0;
            nodes[to].parents -= 1;
            nodes[to].depth = nodes[to].depth.max(depth + 1);
            if nodes[to].parents == 0 {
                queue.push_back(to)
            }
        }
    }
    if nodes.iter().any(|n| n.parents != 0) {
        return Err("Sankey에는 순환 연결을 사용할 수 없습니다.".into());
    }
    let height = layers.iter().map(Vec::len).max().ok_or(BAD)? as f64 * 58. + 300.;
    let mut scale = f64::INFINITY;
    for layer in &layers {
        let total = layer
            .iter()
            .map(|&i| nodes[i].input.max(nodes[i].output))
            .sum::<f64>();
        scale = scale.min((height - 36. * layer.len() as f64) / total);
    }
    if !scale.is_finite() {
        return Err(BAD.into());
    }
    let mut x = 36.;
    for layer in layers {
        let mut y = 66.;
        let mut gap = 315_f64;
        for i in layer {
            let n = &mut nodes[i];
            n.x = x;
            n.y = y;
            gap = gap.max(width(&n.label) + 52.);
            y += n.input.max(n.output) * scale + 36.;
        }
        x += gap;
    }
    let mut incoming = vec![0.; nodes.len()];
    for (i, n) in nodes.iter().enumerate() {
        let mut sy = n.y;
        for &(to, value) in &n.outgoing {
            let b = &nodes[to];
            let h = value * scale;
            let middle = (n.x + b.x) / 2.;
            let y = sy + h / 2.;
            let ty = b.y + incoming[to] + h / 2.;
            write!(c.svg,r#"<path d="M{} {y:.3} C{middle} {y:.3} {middle} {ty:.3} {} {ty:.3}" stroke="{}" stroke-width="{h:.3}" stroke-opacity=".35" fill="none"><title>{value}</title></path>"#,n.x+15.,b.x,color(i)).unwrap();
            incoming[to] += h;
            sy += h;
        }
    }
    for (i, n) in nodes.iter().enumerate() {
        c.rect(n.x, n.y, 15., n.input.max(n.output) * scale, color(i));
        c.text(n.x + width(&n.label) / 2., n.y - 7., &n.label);
    }
    c.finish(x, height + 84.)
}

#[derive(Default)]
struct Tile<'a> {
    label: &'a str,
    value: f64,
    children: Vec<usize>,
    indent: usize,
}
pub(super) fn treemap(mut c: Chart, lines: Vec<&str>) -> Render {
    let mut tiles = vec![Tile::default()];
    let mut stack = vec![0];
    for line in lines {
        let mut s = line.trim();
        let indent = line.len() - s.len() + 1;
        if s.starts_with("classDef ") {
            c.skip("classDef");
            continue;
        }
        if let Some((head, _)) = s.split_once(":::") {
            c.skip("class");
            s = head
        }
        let (label, rest) = s
            .strip_prefix('"')
            .and_then(|text| text.split_once('"'))
            .ok_or(BAD)?;
        if label.is_empty() {
            return Err(BAD.into());
        }
        let value = if rest.trim().is_empty() {
            0.
        } else {
            let v = number(rest.trim().strip_prefix(':').ok_or(BAD)?)?;
            if v <= 0. {
                return Err(BAD.into());
            }
            v
        };
        while tiles[*stack.last().unwrap()].indent >= indent {
            stack.pop();
        }
        let parent = *stack.last().unwrap();
        let idx = tiles.len();
        tiles[parent].children.push(idx);
        tiles.push(Tile {
            label,
            indent,
            value,
            children: vec![],
        });
        if value == 0. {
            stack.push(idx)
        }
    }
    for i in (0..tiles.len()).rev() {
        if tiles[i].value == 0. {
            tiles[i].value = tiles[i]
                .children
                .iter()
                .map(|&child| tiles[child].value)
                .sum();
            if tiles[i].value == 0. {
                return Err(BAD.into());
            }
        }
    }
    let mut pending = vec![(0, 18., 48., 840., 502.)];
    while let Some((parent, x, y, w, h)) = pending.pop() {
        let mut pos = 0.;
        for &idx in &tiles[parent].children {
            let t = &tiles[idx];
            let ratio = t.value / tiles[parent].value;
            let (a, b, width, height) = if w >= h {
                (x + pos * w, y, w * ratio, h)
            } else {
                (x, y + pos * h, w, h * ratio)
            };
            let paint = color(idx);
            c.rect(a, b, (width - 3.).max(0.), (height - 3.).max(0.), paint);
            c.svg.push_str("<g fill=\"white\">");
            if width > super::width(t.label) && height > 23. {
                c.text(a + width / 2., b + 19., t.label);
                if t.children.is_empty() && height > 55. {
                    c.text(a + width / 2., b + 43., &t.value.to_string())
                }
            } else {
                c.skip("작은 영역의 레이블 생략");
                write!(c.svg, "<title>{} · {}</title>", escape(t.label), t.value).unwrap();
            }
            c.svg.push_str("</g>");
            if !t.children.is_empty() && width > 16. && height > 40. {
                pending.push((idx, a + 6., b + 26., width - 12., height - 32.))
            }
            pos += ratio;
        }
    }
    c.finish(876., 570.)
}
