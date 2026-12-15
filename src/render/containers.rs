//! Composite states and deployment boundaries own a nested coordinate system.
//! Measure child ranks first, then translate each subtree once from the root.
use super::*;
use std::collections::{BTreeMap, HashMap};

pub(super) fn place(d: &Diagram, boxes: &mut [Bounds], right: bool) -> bool {
    let root = d.nodes.len();
    let parents: HashMap<_, _> = d
        .nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| Some((n.properties.get("uml.container")?, i)))
        .collect();
    if parents.is_empty() || parents.len() != d.groups.len() {
        return false;
    }
    let mut children = vec![Vec::new(); root + 1];
    for (i, n) in d.nodes.iter().enumerate() {
        let parent = n
            .group
            .as_ref()
            .and_then(|s| parents.get(s))
            .copied()
            .unwrap_or(root);
        children[parent].push(i);
    }
    let mut order = vec![root];
    let mut cursor = 0;
    while cursor < order.len() {
        let i = order[cursor];
        order.extend_from_slice(&children[i]);
        cursor += 1;
    }
    if order.len() != root + 1 {
        return false;
    }
    let node_gap = style::gap(d, "ink.nodeGap", 52);
    let rank_gap = style::gap(d, "ink.rankGap", 70);
    for &idx in order.iter().rev() {
        if children[idx].is_empty() {
            continue;
        }
        let mut ranks: BTreeMap<i32, Vec<usize>> = BTreeMap::new();
        let mut ports = [Vec::new(), Vec::new()];
        for &child in &children[idx] {
            match uml::mark(&d.nodes[child]) {
                Some("port" | "portin") if idx != root => ports[0].push(child),
                Some("portout") if idx != root => ports[1].push(child),
                _ => ranks
                    .entry(if right {
                        boxes[child].x
                    } else {
                        boxes[child].y
                    })
                    .or_default()
                    .push(child),
            }
        }
        let mut width = 0;
        let mut height = 0;
        for rank in ranks.values() {
            let h = rank
                .iter()
                .map(|&i| boxes[i].oriented(right).ry * 2)
                .max()
                .unwrap_or(0);
            let w = rank
                .iter()
                .map(|&i| boxes[i].oriented(right).rx * 2 + 52)
                .sum::<i32>()
                - node_gap;
            let mut x = -w / 2;
            for &child in rank {
                let mut b = boxes[child].oriented(right);
                b.x = x + b.rx;
                b.y = height + h / 2;
                x += b.rx * 2 + node_gap;
                boxes[child] = b;
            }
            width = width.max(w);
            height += h + rank_gap;
        }
        height = (height - rank_gap).max(0);
        for rank in ranks.values() {
            for &child in rank {
                boxes[child].y -= height / 2;
                boxes[child] = boxes[child].oriented(right);
            }
        }
        if idx == root {
            continue;
        }
        if right {
            std::mem::swap(&mut width, &mut height);
        }
        let port_width = ports
            .iter()
            .flatten()
            .map(|&i| boxes[i].rx)
            .max()
            .unwrap_or(0);
        let port_height = ports
            .iter()
            .map(|side| side.iter().map(|&i| boxes[i].ry * 2 + 12).sum::<i32>())
            .max()
            .unwrap_or(0);
        let header = boxes[idx].ry * 2 + 6;
        let b = &mut boxes[idx];
        b.rx = (width / 2 + port_width + 30).max(b.rx + 12);
        b.ry = height.max(port_height) / 2 + header / 2 + 20;
        let wall = b.rx;
        for (side, list) in [-1, 1].into_iter().zip(ports) {
            let mut y = -port_height / 2;
            for child in list {
                let b = &mut boxes[child];
                b.x = side * wall;
                b.y = y + b.ry;
                y += b.ry * 2 + 12;
            }
        }
        for &child in &children[idx] {
            boxes[child].y += header / 2;
        }
    }
    for idx in order.into_iter().skip(1) {
        for &child in &children[idx] {
            boxes[child].x += boxes[idx].x;
            boxes[child].y += boxes[idx].y;
        }
    }
    true
}

pub(super) fn draw(canvas: &mut Canvas, d: &Diagram, scene: &Scene<'_>) {
    // Group declarations retain lexical nesting order even if an earlier link
    // created the reference node before the group was declared.
    for group in &d.groups {
        if let Some(i) = d
            .nodes
            .iter()
            .position(|n| n.properties.get("uml.container") == Some(&group.id))
        {
            let start = canvas.body.len();
            canvas.node(d, scene, i);
            if let Some(colors) = d.nodes[i].palette() {
                let body = style::outline(canvas.body.split_off(start), &d.nodes[i]);
                style::paint(&mut canvas.body, &body, colors);
            }
        }
    }
}
