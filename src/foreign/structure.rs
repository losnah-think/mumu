use super::*;

// Never copy arbitrary input to style properties. Only a normalized RGB
// palette may be consumed by the SVG writer.
pub(crate) fn color(text: &str) -> Option<String> {
    let code = text.trim().trim_start_matches('#');
    if !code.chars().all(|c| c.is_ascii_hexdigit()) {
        return Some(
            match code.to_ascii_lowercase().as_str() {
                "black" => "#000000",
                "white" => "#ffffff",
                "red" => "#ff0000",
                "green" => "#008000",
                "blue" => "#0000ff",
                "yellow" => "#ffff00",
                "orange" => "#ffa500",
                "pink" => "#ffc0cb",
                "hotpink" => "#ff69b4",
                "lightskyblue" => "#87cefa",
                "purple" => "#800080",
                "navy" => "#000080",
                "gray" | "grey" => "#808080",
                "silver" => "#c0c0c0",
                "cyan" => "#00ffff",
                "gold" => "#ffd700",
                "palegreen" => "#98fb98",
                "lightgreen" => "#90ee90",
                "lightblue" => "#add8e6",
                "skyblue" => "#87ceeb",
                "lightgray" | "lightgrey" => "#d3d3d3",
                "darkgreen" => "#006400",
                "darkblue" => "#00008b",
                "lightyellow" => "#ffffe0",
                "aliceblue" => "#f0f8ff",
                "salmon" => "#fa8072",
                "tomato" => "#ff6347",
                "wheat" => "#f5deb3",
                "antiquewhite" => "#faebd7",
                "whitesmoke" => "#f5f5f5",
                _ => return None,
            }
            .into(),
        );
    }
    match code.len() {
        3 => Some(format!(
            "#{}",
            code.chars().flat_map(|c| [c, c]).collect::<String>()
        )),
        6 => Some(format!("#{code}")),
        _ => None,
    }
}

pub(super) fn style(a: &mut Analysis<'_>, s: &str) -> bool {
    let Some((directive, rest)) = s.split_once(' ') else {
        return false;
    };
    if !matches!(directive, "class" | "classDef" | "style") {
        return false;
    }
    let Some((ids, params)) = rest.trim().split_once(' ') else {
        return false;
    };
    let mut colors = vec!["#ffffff".to_owned(), "#159581".into(), "#263e59".into()];
    if directive != "class" {
        let mut applied = false;
        for attr in params.replace("\\,", " ").split(',') {
            let Some((name, value)) = attr.trim().split_once(':') else {
                a.partial = true;
                continue;
            };
            let idx = match name.trim() {
                "fill" => 0,
                "stroke" => 1,
                "color" => 2,
                "stroke-width" => {
                    if let Ok(width @ 1..=20) = value.trim().trim_end_matches("px").parse::<u8>() {
                        colors.push(format!("w={width}"));
                        applied = true;
                    } else {
                        a.partial = true
                    }
                    continue;
                }
                "stroke-dasharray" => {
                    let vals: Vec<_> = value.split_whitespace().collect();
                    if !vals.is_empty()
                        && vals.len() <= 8
                        && vals.iter().all(|v| v.parse::<u8>().is_ok())
                    {
                        colors.push(format!("d={}", vals.join(",")));
                        applied = true;
                    } else {
                        a.partial = true
                    }
                    continue;
                }
                _ => {
                    a.partial = true;
                    continue;
                }
            };
            if let Some(value) = color(value) {
                colors[idx] = value;
                applied = true;
            } else {
                a.partial = true;
            }
        }
        if !applied {
            return true;
        }
    }
    for id in ids.split(',') {
        if !valid_id(id) {
            a.partial = true;
            continue;
        }
        if directive == "classDef" {
            a.styles.insert(id.into(), colors.join(" "));
            if id == "default" {
                for n in &mut a.d.nodes {
                    n.properties
                        .entry("flow.class".into())
                        .or_insert_with(|| "default".into());
                }
            }
        } else if let Some(&i) = a.indices.get(id) {
            let prop = &mut a.d.nodes[i].properties;
            if directive == "class" && valid_id(params.trim()) {
                prop.insert("flow.class".into(), params.trim().into());
            } else if directive == "style" {
                prop.insert("flow.style".into(), colors.join(" "));
            } else {
                a.partial = true;
            }
        } else {
            a.partial = true;
        }
    }
    true
}

pub(super) fn architecture<'a>(a: &mut Analysis<'a>, s: &'a str) {
    let (tag, rest) = s.split_once(' ').unwrap_or((s, ""));
    if matches!(tag, "group" | "service" | "junction") {
        let id = rest.trim().split(['(', '[', ' ']).next().unwrap_or("");
        if !valid_id(id) {
            a.partial = true;
            return;
        }
        let label = rest
            .split_once('[')
            .and_then(|(_, v)| v.split_once(']'))
            .map(|(v, _)| v);
        let icon = rest
            .split_once('(')
            .and_then(|(_, v)| v.split_once(')'))
            .map_or("", |(v, _)| v);
        if let Some(label) = label {
            a.slot(
                if tag == "group" { "group" } else { "node" },
                id,
                label,
                "[]\";",
            );
        }
        let parent = rest.rsplit_once(" in ").map(|(_, g)| g.trim());
        if tag == "group" {
            a.group(id, label.unwrap_or(id), "group");
            a.groups.clear();
            a.partial |= parent.is_some();
        } else {
            if let Some(g) = parent {
                if a.group_ids.contains(g) {
                    a.groups.push(g.into());
                } else {
                    a.partial = true;
                }
            }
            let ty = match icon {
                "disk" => "storage",
                "database" | "server" | "cloud" => icon,
                _ => "service",
            };
            a.node(id, ty, label);
            a.groups.clear();
        }
    } else if let Some((from, tail)) = s.split_once(':')
        && let Some((arrow, to)) = tail.rsplit_once(':')
    {
        let from = from.trim_end_matches("{group}");
        let to = to.trim().trim_end_matches("{group}");
        if !arrow.contains("--") {
            a.partial = true;
            return;
        }
        let kind = if arrow.contains(['<', '>']) {
            "normal"
        } else {
            "association"
        };
        if arrow.contains('<') {
            a.edge(to, from, kind, "");
        }
        if !arrow.contains('<') || arrow.contains('>') {
            a.edge(from, to, kind, "");
        }
        a.partial = true; // Port side constraints are not in the shared model.
    } else {
        a.partial = true;
    }
}

pub(super) fn requirement<'a>(a: &mut Analysis<'a>, s: &'a str, current: &mut Option<String>) {
    if s == "}" {
        a.partial |= current.take().is_none();
        return;
    }
    if let Some(id) = current {
        if let Some((key, value)) = s.split_once(':')
            && let Some(&i) = a.indices.get(id)
        {
            if key == "text" {
                a.slot("field", "요구사항", value, "\";");
            }
            a.d.nodes[i]
                .details
                .push(format!("{key}: {}", unquote(value)));
        } else {
            a.partial = true;
        }
        return;
    }
    if let Some(decl) = s.strip_suffix('{')
        && let Some((ty, id)) = decl.trim().split_once(' ')
        && let (id, class) = id.split_once(":::").unwrap_or((id, ""))
        && valid_id(unquote(id))
    {
        a.partial |= !class.is_empty();
        let id = unquote(id);
        a.node(
            id,
            if ty == "element" {
                "element"
            } else {
                "requirement"
            },
            Some(id),
        );
        *current = Some(id.into());
        return;
    }
    let words: Vec<_> = s.split_whitespace().collect();
    if let [src, first, rel, last, dest] = words.as_slice() {
        let (from, to) = if *first == "<-" {
            (*dest, *src)
        } else if *last == "->" {
            (*src, *dest)
        } else {
            a.partial = true;
            return;
        };
        let kind = match *rel {
            "satisfies" => "satisfy",
            "contains" => "contains",
            "verifies" => "verify",
            "traces" => "trace",
            "refines" => "refine",
            "derives" => "derive",
            _ => "dependency",
        };
        a.edge(from, to, kind, rel);
    } else {
        a.partial = true;
    }
}

// A network is an explicit bus. Dual-homed computers have one identity and
// one edge to each connected network, rather than duplicate node labels.
pub(super) fn network<'a>(a: &mut Analysis<'a>, s: &'a str, bus: &mut Option<String>) {
    a.partial = true;
    let s = s.trim_end_matches(';').trim();
    if s.starts_with("//") || s == "nwdiag {" {
        return;
    }
    if s == "}" {
        *bus = None;
        return;
    }
    if let Some(name) = s.strip_prefix("network ").and_then(|v| v.strip_suffix('{')) {
        let id = format!("network{}", a.line);
        let name = name.trim();
        if !name.is_empty() {
            a.slot("node", "네트워크", name, "{};\"");
        }
        a.node(
            &id,
            "switch",
            Some(if name.is_empty() { "network" } else { name }),
        );
        *bus = Some(id);
        return;
    }
    let Some(bus) = bus.as_ref() else {
        return;
    };
    let device = s.split([' ', '[']).next().unwrap_or("");
    let id = if valid_id(device)
        && !matches!(
            device,
            "address" | "description" | "color" | "width" | "group" | "shape"
        ) {
        a.node(device, "server", None);
        a.edge(bus, device, "physical", "");
        device
    } else {
        bus
    };
    for key in ["address", "description"] {
        if let Some((_, after)) = s.split_once(key)
            && let Some((value, _)) = after
                .trim_start()
                .strip_prefix('=')
                .and_then(|v| v.trim_start().strip_prefix('"'))
                .and_then(|v| v.split_once('"'))
        {
            a.slot("field", key, value, "\"");
            if let Some(&idx) = a.indices.get(id) {
                let n = &mut a.d.nodes[idx];
                if key == "description" {
                    n.label = value.into();
                } else {
                    n.details.push(value.into());
                }
            }
        }
    }
}

fn token(s: &str) -> Option<(&str, &str, &str)> {
    let s = s.trim_start();
    for (open, close, kind) in [
        ('[', ']', "component"),
        ('(', ')', "usecase"),
        (':', ':', "person"),
        ('"', '"', "service"),
    ] {
        if let Some(tail) = s.strip_prefix(open) {
            let (name, rest) = tail.split_once(close)?;
            return Some((name, rest.trim_start(), kind));
        }
    }
    let i = s
        .find(|c: char| !c.is_alphanumeric() && !"_.$".contains(c))
        .unwrap_or(s.len());
    (i != 0).then(|| (&s[..i], s[i..].trim_start(), "service"))
}

fn component_id(
    a: &mut Analysis<'_>,
    label: &str,
    ty: &str,
    aliases: &mut HashMap<String, String>,
) -> String {
    let ty = match (a.family, ty) {
        ("usecase", "service") => "person",
        ("component", "service") => "interface",
        _ => ty,
    };
    let id = if let Some(id) = aliases.get(label) {
        id.clone()
    } else if valid_id(label) {
        label.into()
    } else {
        let generated = format!("component_{}", a.d.nodes.len());
        aliases.entry(label.into()).or_insert(generated).clone()
    };
    if !a.indices.contains_key(&id) {
        a.node(&id, ty, Some(label));
    }
    mark_component(a, &id);
    id
}

fn mark_component(a: &mut Analysis<'_>, id: &str) {
    if let Some(&i) = a.indices.get(id) {
        let n = &mut a.d.nodes[i];
        if n.kind != "service" && n.kind != "annotation" && n.kind != "json" {
            n.properties.insert("uml.symbol".into(), n.kind.clone());
        }
    }
}

pub(super) fn container(a: &mut Analysis<'_>, id: &str) {
    let key = format!("group{}", a.line);
    let Some(&idx) = a.indices.get(id) else {
        a.partial = true;
        return;
    };
    let node = &mut a.d.nodes[idx];
    if node.properties.contains_key("uml.container") || a.groups.len() >= 64 {
        a.partial = true;
        return;
    }
    node.properties.insert("uml.container".into(), key.clone());
    let label = node.label.clone();
    a.group(&key, &label, "group");
}

pub(super) fn decorate_node(a: &mut Analysis<'_>, id: &str, attrs: &str) {
    let mut rest = attrs.trim();
    let Some(&idx) = a.indices.get(id) else {
        a.partial = true;
        return;
    };
    if let Some((name, tail)) = rest.strip_prefix("<<").and_then(|s| s.split_once(">>")) {
        a.partial |= name.contains('$') || name.contains('<');
        a.d.nodes[idx]
            .properties
            .insert("uml.stereotype".into(), name.trim().into());
        rest = tail.trim();
    }
    if rest.starts_with('$') {
        a.d.nodes[idx]
            .properties
            .insert("uml.tags".into(), rest.into());
        return;
    }
    if rest.is_empty() {
        return;
    }
    let Some(spec) = rest.strip_prefix('#') else {
        a.partial = true;
        return;
    };
    let mut colors = ["#ffffff".to_owned(), "#4774b2".into(), "#263e59".into()];
    let mut extra = String::new();
    for item in spec.split(';') {
        let (k, v) = item.split_once(':').unwrap_or(("fill", item));
        if item == "line.dashed" {
            extra.push_str(" d=6,4");
            continue;
        }
        if item == "line.dotted" {
            extra.push_str(" d=2,4");
            continue;
        }
        if item == "line.bold" {
            extra.push_str(" w=4");
            continue;
        }
        let index = match k {
            "fill" => 0,
            "line" => 1,
            "text" => 2,
            _ => {
                a.partial = true;
                continue;
            }
        };
        if let Some(c) = color(v) {
            colors[index] = c;
        } else {
            a.partial = true;
        }
    }
    a.d.nodes[idx]
        .properties
        .insert("flow.style".into(), format!("{}{extra}", colors.join(" ")));
}

pub(super) fn component<'a>(
    a: &mut Analysis<'a>,
    s: &'a str,
    aliases: &mut HashMap<String, String>,
) -> bool {
    if a.mermaid || !matches!(a.family, "component" | "usecase" | "deployment") {
        return false;
    }
    let open = s.ends_with('{');
    let s = s.trim_end_matches('{').trim_end();
    let (decl, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let explicit = match decl {
        "actor" => "person",
        "()" | "interface" => "interface",
        "action" | "agent" | "artifact" | "boundary" | "card" | "circle" | "cloud"
        | "collections" | "component" | "control" | "database" | "entity" | "file" | "folder"
        | "frame" | "hexagon" | "label" | "node" | "package" | "person" | "process" | "queue"
        | "rectangle" | "stack" | "storage" | "usecase" | "port" | "portin" | "portout" => decl,
        _ => "",
    };
    let body = if explicit.is_empty() { s } else { rest.trim() };
    if open && body.is_empty() && !explicit.is_empty() {
        let id = format!("_anonymous{}", a.line);
        a.node(&id, explicit, Some(""));
        mark_component(a, &id);
        container(a, &id);
        return true;
    }
    let Some((name, tail, guessed)) = token(body) else {
        return false;
    };
    let (stereotype, tail) = if let Some((tag, rest)) = tail
        .strip_prefix("<<")
        .and_then(|s| s.split_once(">> "))
        .filter(|(_, rest)| rest.trim().starts_with("as "))
    {
        (Some(tag.trim()), rest.trim())
    } else {
        (None, tail)
    };
    let ty = if explicit.is_empty() {
        guessed
    } else {
        explicit
    };
    if let Some(alias) = tail
        .strip_prefix("as ")
        .or_else(|| tail.strip_prefix("AS "))
        && let Some((alias, attrs, alias_ty)) = token(alias)
    {
        let (label, id) = if tail[3..].trim_start().starts_with('"') {
            (alias, name)
        } else {
            (name, alias)
        };
        if !valid_id(id) {
            a.partial = true;
            return true;
        }
        a.slot("node", id, label, "[](){}\";:");
        a.node(
            id,
            if alias_ty == "usecase" { "usecase" } else { ty },
            Some(label),
        );
        mark_component(a, id);
        if let Some(stereo) = stereotype {
            a.partial |= stereo.contains('$');
            a.d.nodes[a.indices[id]]
                .properties
                .insert("uml.stereotype".into(), stereo.into());
        }
        decorate_node(a, id, attrs);
        if open {
            container(a, id);
        }
        return true;
    }
    if tail.starts_with(['#', '$'])
        || tail.starts_with("<<")
        || tail.is_empty() && (body != s || s.starts_with(['(', '[', ':', '"']))
    {
        if open
            && body.starts_with('"')
            && !aliases.contains_key(name)
            && !a.indices.contains_key(name)
        {
            let id = format!("_group_{}", a.line);
            aliases.insert(name.into(), id.clone());
            a.slot("group", &id, name, "[]{}\";");
        }
        let id = component_id(a, name, ty, aliases);
        if !explicit.is_empty() {
            a.node(&id, ty, Some(name));
            mark_component(a, &id);
        }
        decorate_node(a, &id, tail);
        if open {
            container(a, &id);
        }
        return true;
    }
    let (arrow, rest) = tail
        .split_once(char::is_whitespace)
        .or_else(|| {
            tail.split_once('>')
                .map(|(op, t)| (&tail[..op.len() + 1], t))
        })
        .unwrap_or((tail, ""));
    if !arrow.contains(['-', '.', '~', '='])
        || !arrow
            .chars()
            .all(|c| c.is_ascii_alphabetic() || "<>-.|*~=+#0^()".contains(c))
    {
        return false;
    }
    let Some((other, caption, other_ty)) = token(rest) else {
        return false;
    };
    let from = component_id(a, name, ty, aliases);
    let to = component_id(a, other, other_ty, aliases);
    let label = caption.strip_prefix(':').unwrap_or("");
    a.slot("edge", "관계", label, ";");
    let index = a.d.edges.len();
    let kind = if arrow.contains('*') {
        "composition"
    } else if arrow.ends_with('o') || arrow.starts_with('o') {
        "aggregation"
    } else if arrow.contains("|>") || arrow.contains("<|") {
        if arrow.contains("..") {
            "implements"
        } else {
            "inherits"
        }
    } else if arrow.contains("..") && !arrow.contains(['<', '>']) {
        "logical"
    } else if arrow.contains("..") {
        "dependency"
    } else if arrow.contains(['<', '>']) {
        "normal"
    } else {
        "association"
    };
    if arrow.starts_with('<') || arrow.ends_with(['*', 'o']) {
        a.edge(&to, &from, kind, label);
    } else {
        a.edge(&from, &to, kind, label);
    }
    if arrow.starts_with('<') && arrow.ends_with('>') {
        decorate(
            a,
            index,
            &[("line", "solid"), ("start", "tip"), ("end", "tip")],
        )
    }
    if arrow.contains('~') || arrow.contains('=') {
        decorate(
            a,
            index,
            &[
                (
                    "line",
                    if arrow.contains('~') {
                        "dotted"
                    } else {
                        "thick"
                    },
                ),
                ("end", if arrow.ends_with('>') { "tip" } else { "" }),
            ],
        );
    }
    a.partial |= arrow.chars().any(|c| c.is_alphabetic() && c != 'o')
        || arrow.contains(['+', '#', '0', '^', '(', ')'])
        || arrow.contains(">>")
        || !caption.is_empty() && !caption.starts_with(':');
    true
}

// Store source-only decoration on the originating node. The ordinary edge
// remains available to cycle checks and export under its existing relation.
pub(super) fn decorate(a: &mut Analysis<'_>, index: usize, attrs: &[(&str, &str)]) {
    let Some(edge) = a.d.edges.get(index) else {
        return;
    };
    let n = &mut a.d.nodes[a.indices[&edge.from]];
    for (key, value) in attrs {
        if !value.is_empty() {
            n.properties
                .insert(format!("edge.{index}.{key}"), (*value).into());
        }
    }
}

pub(super) fn er_link<'a>(a: &mut Analysis<'a>, pair: &'a str, caption: &'a str) -> bool {
    let mut pair = pair.trim();
    let symbolic;
    if let Some((src, tail)) = pair.split_once(' ')
        && let Some((op, dst)) = tail.rsplit_once(' ')
        && let Some((left, right)) = op.split_once(" to ")
    {
        let (left, style) = left
            .strip_suffix(" optionally")
            .map_or((left, "--"), |s| (s, ".."));
        let card = |s: &str, first: bool| match s.trim() {
            "1" | "one" | "only one" | "exactly one" => Some("||"),
            "0+" | "0 or more" | "many(0)" | "zero or more" => {
                Some(if first { "}o" } else { "o{" })
            }
            "1+" | "1 or more" | "many(1)" | "one or more" => Some(if first { "}|" } else { "|{" }),
            "0 or 1" | "zero or one" => Some(if first { "|o" } else { "o|" }),
            _ => None,
        };
        if let (Some(l), Some(r)) = (card(left, true), card(right, false)) {
            symbolic = format!("{src} {l}{style}{r} {dst}");
            pair = &symbolic;
        }
    }
    let Some(i) = pair.find("--").or_else(|| pair.find("..")) else {
        return false;
    };
    let Some((lhs, rhs)) = pair
        .get(..i)
        .and_then(|s| s.split_at_checked(s.len().checked_sub(2)?))
    else {
        return false;
    };
    let Some((last, dst)) = pair[i + 2..].split_at_checked(2) else {
        return false;
    };
    let key = |s: &str| match s {
        "||" => Some("er-one"),
        "}|" | "|{" => Some("er-many"),
        "|o" | "o|" | "|O" | "O|" => Some("er-opt-one"),
        "}o" | "o{" | "}O" | "O{" => Some("er-opt-many"),
        _ => None,
    };
    let (Some(from), Some(to)) = (key(rhs), key(last)) else {
        return false;
    };
    let (left, right) = (lhs.trim(), dst.trim());
    if !valid_id(left) || !valid_id(right) {
        return false;
    }
    let relation = match (from.ends_with("many"), to.ends_with("many")) {
        (true, true) => "many_to_many",
        (false, true) => "one_to_many",
        (true, false) => "many_to_one",
        _ => "one_to_one",
    };
    let index = a.d.edges.len();
    a.node(left, "entity", None);
    a.node(right, "entity", None);
    a.edge(left, right, relation, caption);
    decorate(
        a,
        index,
        &[
            (
                "line",
                if pair[i..].starts_with("..") {
                    "dashed"
                } else {
                    "solid"
                },
            ),
            ("start", from),
            ("end", to),
        ],
    );
    true
}

pub(super) fn edge_style(a: &mut Analysis<'_>, index: usize, styles: &str, tip: bool) {
    let mut pattern = "solid";
    for entry in styles.split(',').map(str::trim) {
        match entry {
            "plain" => pattern = "solid",
            "bold" => pattern = "thick",
            "hidden" => pattern = "hidden",
            "dashed" | "dotted" => pattern = entry,
            name if name.starts_with('#') => {
                if let Some(rgb) = color(name) {
                    decorate(a, index, &[("stroke", &rgb)]);
                } else {
                    a.partial = true;
                }
            }
            _ => {
                if let Some(value) = entry
                    .strip_prefix("thickness=")
                    .and_then(|s| s.parse::<u8>().ok())
                    .filter(|w| (1..=32).contains(w))
                {
                    decorate(a, index, &[("width", &value.to_string())]);
                } else {
                    a.partial = true;
                }
            }
        }
    }
    decorate(
        a,
        index,
        &[("line", pattern), ("end", if tip { "tip" } else { "" })],
    );
}
