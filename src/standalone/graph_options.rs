//! Declarative graph styling. The source never becomes CSS, SVG or a stylesheet URL.
//! Keep line breaks so the renderer can reconcile note locations with the source.
use crate::{Diagram, Node, foreign};
use std::collections::{BTreeMap, VecDeque};

#[derive(Default)]
pub(super) struct Options {
    background: Option<String>,
    connector: Option<String>,
    no_head: bool,
    theme: Option<String>,
    colors: BTreeMap<String, BTreeMap<String, String>>,
    by_depth: bool,
    grid: bool,
    placements: BTreeMap<String, VecDeque<BTreeMap<String, String>>>,
    gaps: [Option<i32>; 3],
    node_gap: Option<i32>,
    rank_gap: Option<i32>,
    corner: Option<i32>,
    grid_curve: Option<String>,
    scheme: Option<String>,
    use_theme: bool,
    group_inheritance: Option<i32>,
    merge: Option<&'static str>,
    pub partial: bool,
}

fn color(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(['\'', '"']);
    foreign::color(s).or_else(|| {
        Some(
            match s.to_ascii_lowercase().as_str() {
                "darkkhaki" => "#bdb76b",
                "magenta" => "#ff00ff",
                "darkseagreen" => "#8fbc8f",
                "darkslategray" => "#2f4f4f",
                "seagreen" => "#2e8b57",
                "springgreen" => "#00ff7f",
                "olive" => "#808000",
                "rosybrown" => "#bc8f8f",
                "peachpuff" => "#ffdab9",
                "violet" => "#ee82ee",
                "peru" => "#cd853f",
                "saddlebrown" => "#8b4513",
                "aquamarine" => "#7fffd4",
                "aqua" => "#00ffff",
                "cornflowerblue" => "#6495ed",
                "dimgray" => "#696969",
                "yellowgreen" => "#9acd32",
                "lightcoral" => "#f08080",
                "darkred" => "#8b0000",
                "darkorange" => "#ff8c00",
                "maroon" => "#800000",
                "mediumblue" => "#0000cd",
                "orchid" => "#da70d6",
                "darkgray" | "darkgrey" => "#a9a9a9",
                _ => return None,
            }
            .into(),
        )
    })
}
fn number(v: &str) -> Option<i32> {
    v.parse().ok().filter(|n| (0..=4096).contains(n))
}
fn declaration(line: &str) -> Option<(&str, &str)> {
    match line.split_once("<<") {
        Some((field, tag)) if !field.trim_end().contains(char::is_whitespace) => {
            let end = field.len() + 2 + tag.find(">>")? + 2;
            Some((&line[..end], line[end..].trim()))
        }
        _ => line.split_once(char::is_whitespace),
    }
}

impl Options {
    fn property(&mut self, selector: &str, key: &str, raw: &str) -> Option<()> {
        let key = key.trim().to_ascii_lowercase();
        let (key, tag) = match key.split_once("<<") {
            Some((k, v)) => (k.trim(), Some(v.strip_suffix(">>")?.trim())),
            None => (key.as_str(), None),
        };
        let (key, selector) = if (selector.is_empty() && !key.starts_with("stereotype"))
            || key.starts_with("actor")
            || key.starts_with("arrow")
        {
            let suffix = [
                "backgroundcolor",
                "fontcolor",
                "bordercolor",
                "linecolor",
                "linethickness",
                "fontsize",
                "fontname",
                "fontfamily",
                "fontweight",
                "fontstyle",
            ]
            .into_iter()
            .find(|s| key.ends_with(s));
            match suffix {
                Some(f) => (f, key[..key.len() - f.len()].trim()),
                None => (key, selector),
            }
        } else {
            (key, selector)
        };
        let mut selector = selector.trim().to_ascii_lowercase();
        let raw = raw.trim().trim_end_matches(';');
        let val = raw.to_ascii_lowercase();
        if let Some(n) = selector
            .strip_prefix(":depth(")
            .and_then(|s| s.strip_suffix(')'))
            .and_then(number)
        {
            selector = format!("depth{n}");
        }
        if let Some(tag) = tag {
            if tag.is_empty() {
                return None;
            }
            selector.push('.');
            selector.push_str(tag);
        }
        if selector == "document" && key == "backgroundcolor" {
            selector.clear();
        }
        if key == "arrowcolor" || key == "color" && selector == "arrow" {
            self.connector = Some(color(raw)?);
            return Some(());
        }
        if matches!(key, "nodesep" | "nodespacing") {
            self.node_gap = Some(number(raw)?);
            return Some(());
        }
        if matches!(key, "ranksep" | "rankspacing") {
            self.rank_gap = Some(number(raw)?);
            return Some(());
        }
        // Text-only visibility markers and flat namespace names already match
        // the native renderer. Reject their unsupported alternative forms.
        if matches!(
            (key, val.as_str()),
            ("classattributeiconsize", "0")
                | ("hierarchicalnamespaces", "false")
                | ("htmllabels", "false")
                | ("statediagramedgelabelstyle", "node")
        ) {
            return Some(());
        }
        if key == "handwritten" && matches!(val.as_str(), "true" | "false") {
            self.theme = Some(
                if val == "true" {
                    "handdrawn"
                } else {
                    "default"
                }
                .into(),
            );
            return Some(());
        }
        if matches!(key, "startcolor" | "endcolor" | "barcolor") {
            let symbol = key.strip_suffix("color")?;
            let attrs = self.colors.entry(symbol.into()).or_default();
            attrs.insert("fill".into(), color(raw)?);
            attrs.insert("stroke".into(), color(raw)?);
            return Some(());
        }
        if key == "stereotypecbackgroundcolor" {
            selector = format!("class{selector}");
        }
        if key == "conditionendstyle" {
            self.merge = Some(match val.as_str() {
                "diamond" => "choice",
                "hline" => "bar",
                _ => return None,
            });
            return Some(());
        }
        if key == "groupinheritance" {
            self.group_inheritance = Some(number(raw).filter(|v| *v > 0)?);
            return Some(());
        }
        if key == "linetype" && val == "ortho" {
            self.grid_curve = Some("linear".into());
            return Some(());
        }
        if key == "minclasswidth" {
            selector = "class".into();
        }
        if key == "topurl" && !raw.is_empty() {
            return Some(());
        }
        if matches!(key, "hyperlinkcolor" | "hyperlinkunderline") {
            selector = "hyperlink".into();
        }
        if key == "componentstyle" {
            selector = "component".into();
        }
        if key == "actorstyle" {
            selector = "actor".into();
        }
        if key == "activityshape" {
            selector = "activity".into();
        }
        if key == "conditionstyle" {
            selector = "decision".into();
        }
        if key == "hideemptymembersbox" {
            selector = "class".into();
        }
        if key == "packagestyle" {
            selector = "package".into();
        }
        if key == "horizontalalignment" && val == "center" && selector == "node" {
            return Some(());
        }

        if key == "arrowheadcolor" && raw.eq_ignore_ascii_case("none") {
            self.no_head = true;
            return Some(());
        }
        if key == "backgroundcolor" && selector.is_empty() {
            self.background = if raw.eq_ignore_ascii_case("transparent") {
                None
            } else {
                Some(color(raw)?)
            };
            return Some(());
        }
        if matches!(
            (selector.as_str(), key),
            ("arrow", "color" | "linecolor") | ("", "arrowcolor" | "linecolor")
        ) {
            self.connector = Some(color(raw)?);
            return Some(());
        }
        let (name, value) = match key {
            "hyperlinkcolor" => ("color", color(raw)?),
            "hyperlinkunderline" => (
                "underline",
                match val.as_str() {
                    "true" => "1".into(),
                    "false" => "0".into(),
                    _ => number(raw).filter(|&v| v <= 20)?.to_string(),
                },
            ),
            "componentstyle" if matches!(val.as_str(), "uml1" | "uml2" | "rectangle") => {
                ("variant", val)
            }
            "actorstyle" if matches!(val.as_str(), "hollow" | "awesome" | "stickman") => {
                ("variant", val)
            }
            "activityshape" if matches!(val.as_str(), "roundbox" | "octagon") => ("variant", val),
            "conditionstyle" if matches!(val.as_str(), "inside" | "diamond" | "insidediamond") => {
                ("condition", val)
            }
            "hideemptymembersbox" if matches!(val.as_str(), "true" | "false") => ("compact", val),
            "packagestyle" if val == "rectangle" => ("variant", val),
            "stereotypecbackgroundcolor" => ("badge", color(raw)?),
            "fontsize" | "attributefontsize" => (
                if key == "fontsize" {
                    "size"
                } else {
                    "detail.size"
                },
                number(raw).filter(|v| (6..=96).contains(v))?.to_string(),
            ),
            "fontname" | "fontfamily" | "attributefontname"
                if raw.len() <= 80
                    && raw
                        .chars()
                        .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')) =>
            {
                (
                    if key == "attributefontname" {
                        "detail.font"
                    } else {
                        "font"
                    },
                    raw.into(),
                )
            }
            "fontweight" | "fontstyle" | "attributefontstyle"
                if matches!(val.as_str(), "plain" | "normal" | "bold" | "italic") =>
            {
                (
                    if key == "attributefontstyle" {
                        "detail.weightName"
                    } else {
                        "weightName"
                    },
                    val,
                )
            }
            "attributefontcolor" => ("detail.color", color(raw)?),
            "horizontalalignment" if matches!(val.as_str(), "left" | "right" | "center") => {
                ("align", val)
            }
            "roundcorner" => ("corner", number(raw)?.to_string()),
            "minclasswidth" | "minimumwidth" => ("minwidth", number(raw)?.to_string()),
            "maximumwidth" => ("maxwidth", number(raw).filter(|v| *v >= 32)?.to_string()),
            "padding" => ("padding", number(raw)?.to_string()),
            "margin" => ("margin", number(raw)?.to_string()),
            "linestyle" => {
                let pattern = val
                    .split([';', ',', '-'])
                    .map(|v| {
                        v.trim()
                            .parse::<f32>()
                            .ok()
                            .filter(|v| v.fract() == 0. && (1.0..=255.0).contains(v))
                            .map(|v| v.to_string())
                    })
                    .collect::<Option<Vec<_>>>()?;
                if pattern.len() > 2 {
                    return None;
                }
                ("dash", pattern.join(","))
            }
            "shadowing" if val.parse::<f32>() == Ok(0.) => ("shadow", "false".into()),
            "shadowing" if matches!(val.as_str(), "true" | "false") => ("shadow", val),
            "backgroundcolor" | "primarycolor" | "mainbkg" => ("fill", color(raw)?),
            "bordercolor" | "linecolor" | "primarybordercolor" | "nodeborder" => {
                ("stroke", color(raw)?)
            }
            "fontcolor" | "primarytextcolor" | "textcolor" | "defaultfontcolor" => {
                ("text", color(raw)?)
            }
            "linethickness" | "borderthickness" => (
                "weight",
                raw.parse::<f32>()
                    .ok()
                    .filter(|v| (0.25..=20.).contains(v))?
                    .to_string(),
            ),
            _ => return None,
        };
        self.colors
            .entry(selector)
            .or_default()
            .insert(name.into(), value);
        Some(())
    }

    fn style(&mut self, selector: &[String], line: &str) {
        let Some((key, val)) = declaration(line) else {
            self.partial = true;
            return;
        };
        let mut blocks = selector.iter().filter(|s| !s.ends_with("diagram"));
        let outer = blocks.next().map(String::as_str).unwrap_or("element");
        let nested = blocks.next().map(String::as_str);
        if blocks.next().is_some() {
            self.partial = true;
        }
        let selector = match nested {
            Some(v) if v.starts_with(":depth(") && v.ends_with(')') => {
                let Some(depth) = number(&v[7..v.len() - 1]) else {
                    self.partial = true;
                    return;
                };
                format!("{outer}.depth{depth}")
            }
            Some("state,statebody") if outer.starts_with('.') => format!("state{outer}"),
            Some(_) => {
                self.partial = true;
                return;
            }
            None => outer.to_owned(),
        };
        for sel in selector.split(',') {
            if self.property(sel, key, val).is_none() {
                self.partial = true;
            }
        }
    }

    pub fn plant(&mut self, source: &str) -> String {
        let mut out = String::new();
        let mut skin = false;
        let mut style = false;
        let mut selectors = vec![];
        for line in source.lines() {
            let s = line.trim();
            let s = if skin || style || s.starts_with("skinparam ") {
                s.strip_suffix("'/")
                    .and_then(|s| s.split_once("/'"))
                    .map_or(s, |(a, _)| a.trim_end())
            } else {
                s
            };
            if let Some(v) = s.strip_prefix("!option handwritten ") {
                self.partial |= self.property("", "handwritten", v).is_none();
            } else if let Some(theme) = s.strip_prefix("!theme ") {
                if theme == "spacelab" {
                    self.theme = Some(theme.into());
                    self.connector = Some("#446e9b".into());
                    self.background = Some("#ffffff".into());
                    self.property("element", "backgroundcolor", "#e9ecef");
                    self.property("element", "linecolor", "#446e9b");
                    self.property("element", "fontcolor", "#2d3e50");
                    // shortcut: native palette only, not the upstream gradient pack.
                    self.partial = true;
                } else {
                    self.partial = true
                }
            } else if s.starts_with("<style>") {
                style = !s.ends_with("</style>");
                self.partial |= s != "<style>";
            } else if style && s == "</style>" {
                style = false;
                self.partial |= !selectors.is_empty();
                selectors.clear();
            } else if let Some(arg) = s.strip_prefix("skinparam ") {
                if let Some(name) = arg.strip_suffix('{') {
                    skin = true;
                    selectors.push(name.trim().to_ascii_lowercase());
                } else if arg == "{" {
                    skin = true
                } else if let Some((k, v)) = declaration(arg) {
                    self.partial |= self.property("", k, v).is_none();
                } else {
                    self.partial = true
                }
            } else if skin || style {
                if let Some((parent, values)) = s.split_once('{') {
                    selectors.push(parent.trim().to_ascii_lowercase());
                    if let Some(body) = values.trim().strip_suffix('}') {
                        self.style(&selectors, body.trim());
                        selectors.pop();
                    } else if !values.trim().is_empty() {
                        self.partial = true
                    }
                } else if s == "}" {
                    self.partial |= selectors.pop().is_none();
                    skin &= !selectors.is_empty()
                } else if !s.is_empty() && !s.starts_with("//") {
                    self.style(&selectors, s)
                }
            } else {
                out.push_str(line)
            }
            out.push('\n');
        }
        self.partial |= style || skin;
        out
    }
    fn placement(&mut self, id: &str, v: &str) -> Option<()> {
        let body = v.strip_prefix('{')?.strip_suffix('}')?;
        let mut map = BTreeMap::new();
        for attr in body.split(',') {
            let (k, value) = attr.trim().split_once(':')?;
            match k.trim() {
                "row" | "column" | "horizontalAlign" | "verticalAlign" => {
                    map.insert(format!("grid.{}", k.trim()), value.trim().into());
                }
                _ => self.partial = true,
            }
        }
        self.placements.entry(id.into()).or_default().push_back(map);
        Some(())
    }

    pub fn mermaid(&mut self, source: &str) -> String {
        let mut out = String::new();
        let mut front = false;
        let mut id = "";
        for line in source.lines() {
            let s = line.trim();
            if s == "---" {
                front = !front;
            } else if !front || s.starts_with("title:") {
                out.push_str(line)
            } else if let Some((k, v)) = s.split_once(':') {
                let val = v.trim();
                match k {
                    "config" | "themeVariables" | "mindmap" | "grid" | "placements"
                    | "agentflow" | "flowchart" | "class" | "usecase"
                        if val.is_empty() => {}
                    "look" if val == "classic" => {}
                    "layout" if val == "grid" => self.grid = true,
                    "curve" if self.grid && matches!(val, "linear" | "rounded") => {
                        self.grid_curve = Some(val.into())
                    }
                    "edgeCornerRadius" if self.grid => {
                        self.corner = number(val);
                        self.partial |= self.corner.is_none()
                    }
                    "colorScheme" if matches!(val, "role" | "rotate") => {
                        self.scheme = Some(val.into())
                    }
                    "useMaxWidth" if val == "false" => {}
                    "diagramPadding" if val == "24" => {}
                    "rowGap" | "columnGap" | "cellGap" => {
                        let n = number(val);
                        self.partial |= n.is_none();
                        self.gaps[match k {
                            "rowGap" => 0,
                            "columnGap" => 1,
                            _ => 2,
                        }] = n
                    }
                    "theme" if val == "redux-color" => {
                        self.theme = Some(val.into());
                        self.use_theme = true;
                        self.partial = true;
                    }
                    "theme" if matches!(val, "dark" | "default" | "base") => {
                        self.theme = Some(val.into())
                    }
                    "colorBy" if val == "depth" => self.by_depth = true,
                    k if k.starts_with("cScale") || matches!(k, "git0" | "gitBranchLabel0") => {
                        let n = k.trim_start_matches(|c: char| !c.is_ascii_digit());
                        let key = if k.contains("Label") {
                            "fontcolor"
                        } else {
                            "backgroundcolor"
                        };
                        self.partial |= self.property(&format!("depth{n}"), key, val).is_none();
                    }
                    _ if self.grid && val.starts_with('{') => {
                        self.partial |= self.placement(k, val).is_none()
                    }
                    _ if self.grid && val.is_empty() => id = k,
                    _ if self.grid && s.starts_with("- {") => {
                        self.partial |= self.placement(id, s[2..].trim()).is_none()
                    }
                    _ => self.partial |= self.property("", k, val).is_none(),
                }
            } else {
                self.partial |= !s.is_empty()
            }
            out.push('\n');
        }
        self.partial |= front;
        out
    }
    pub fn apply(&mut self, d: &mut Diagram, source: &str) {
        if let Some(theme) = self.theme.take() {
            d.theme = theme
        }
        let raw: Vec<_> = source.lines().collect();
        if let Some(shape) = self.merge {
            // Insert a visual join only where at least two actual branch ends
            // converge after an endif. The source and analysis stay unchanged.
            let mut count = 0;
            for (line, s) in raw.iter().enumerate() {
                if !s.trim_start().starts_with("endif") {
                    continue;
                }
                let Some(dest) = d
                    .nodes
                    .iter()
                    .find(|n| n.line > line + 1 && n.kind != "annotation")
                else {
                    continue;
                };
                let edges = d
                    .edges
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| (e.to == dest.id && e.line == dest.line).then_some(i))
                    .collect::<Vec<_>>();
                if edges.len() < 2 || d.nodes.len() >= 2048 || d.edges.len() >= 4096 {
                    self.partial = true;
                    continue;
                }
                let id = format!("_flow_join_{}", line + 1);
                if d.nodes.iter().any(|n| n.id == id) {
                    self.partial = true;
                    continue;
                }
                for index in edges {
                    d.edges[index].to = id.clone();
                }
                d.edges.push(crate::Edge {
                    kind: "normal".into(),
                    from: id.clone(),
                    to: dest.id.clone(),
                    label: String::new(),
                    line: line + 1,
                });
                d.nodes.push(Node {
                    id,
                    kind: "merge".into(),
                    line: line + 1,
                    label: String::new(),
                    pos: None,
                    source: None,
                    group: dest.group.clone(),
                    owner: None,
                    details: vec![],
                    shape: None,
                    properties: BTreeMap::from([("uml.symbol".into(), shape.into())]),
                });
                count += 1;
            }
            self.partial |= count == 0;
        }
        let mut depths = BTreeMap::new();
        for e in &d.edges {
            depths.insert(
                e.to.as_str(),
                depths.get(e.from.as_str()).copied().unwrap_or(0usize) + 1,
            );
        }
        let parents: std::collections::BTreeSet<_> =
            d.edges.iter().map(|e| e.from.as_str()).collect();
        // Mermaid and PlantUML trees are declared in preorder. A wildcard
        // stereotype applies until we leave its branch.
        let mut branch_tags: Vec<(usize, String)> = Vec::new();
        let mut used = std::collections::BTreeSet::new();
        // These options are scoped to one UML type. A diagram containing
        // no declarations of that type has no matching shapes to style.
        for key in ["class", "package"] {
            if self.colors.contains_key(key) && !d.nodes.iter().any(|n| n.kind == key) {
                used.insert(key.into());
            }
        }
        let palette = [
            "#374151", "#bfdbfe", "#bbf7d0", "#fde68a", "#fbcfe8", "#ddd6fe",
        ];
        let mut positions = BTreeMap::new();
        for (i, n) in d.nodes.iter_mut().enumerate() {
            if self.grid_curve.is_some() || self.corner.is_some() {
                positions.insert(n.id.clone(), i);
            }
            let row = raw
                .get(n.line.saturating_sub(1))
                .copied()
                .unwrap_or("")
                .trim();
            let tag = row
                .split_once("<<")
                .and_then(|(_, s)| s.split_once(">>"))
                .map(|(s, _)| s.trim().to_ascii_lowercase());
            let depth = depths.get(n.id.as_str()).copied().unwrap_or(0);
            if self.grid {
                let key = if d.kind == crate::Kind::Mindmap {
                    row.split(['[', '(', '{']).next().unwrap_or(row)
                } else {
                    &n.id
                };
                if let Some(opts) = self.placements.get_mut(key).and_then(VecDeque::pop_front) {
                    n.properties.extend(opts);
                }
            }
            let mut attrs = BTreeMap::new();
            if self.by_depth {
                attrs.insert("fill", palette[depth.min(palette.len() - 1)]);
                attrs.insert("text", if depth == 0 { "#ffffff" } else { "#142338" });
            }
            if self.use_theme || self.scheme.is_some() {
                let series = if self.scheme.as_deref() == Some("rotate") {
                    i
                } else {
                    usize::from(n.kind != "person")
                };
                let palette = [
                    ("#f0e5ff", "#7544bf"),
                    ("#dbebff", "#226abb"),
                    ("#d6f4ee", "#18836d"),
                    ("#ffefd0", "#c47815"),
                ];
                let (fill, stroke) = palette[series % palette.len()];
                attrs.insert("fill", fill);
                attrs.insert("stroke", stroke);
            }
            let mut merge = |key: &str| {
                if let Some(props) = self.colors.get(key) {
                    used.insert(key.to_owned());
                    for (k, v) in props {
                        attrs.insert(k.as_str(), v.as_str());
                    }
                }
            };
            let symbol = n.properties.get("uml.symbol").map_or("", String::as_str);
            let side = n.properties.get("uml.note.side").map_or("", String::as_str);
            let alias = match n.kind.as_str() {
                "person" => "actor",
                "decision" => "diamond",
                "task" if symbol == "action" => "activity",
                "root" => "rootnode",
                _ if symbol == "connector" => "circle",
                _ => "",
            };
            let tag = tag.as_deref().map(|s| s.trim_matches(['<', '>']));
            let tree = matches!(d.kind, crate::Kind::Mindmap | crate::Kind::Tree);
            let common = if tree { "node" } else { "" };
            let leaf = if tree && !parents.contains(n.id.as_str()) {
                "leafnode"
            } else {
                ""
            };
            let selectors = [
                "",
                "root",
                "element",
                "default",
                common,
                n.kind.as_str(),
                symbol,
                alias,
                side,
                leaf,
            ];
            merge("");
            for sel in selectors {
                if !sel.is_empty() {
                    merge(sel)
                }
            }
            merge(&format!("depth{depth}"));
            if tree {
                merge(&format!("node.depth{depth}"));
                while branch_tags.last().is_some_and(|(d, _)| *d >= depth) {
                    branch_tags.pop();
                }
                if let Some(tag) = tag {
                    branch_tags.push((depth, format!(".{tag} *")));
                }
                for (_, ancestor) in &branch_tags {
                    merge(ancestor);
                    merge(&format!("{ancestor}.depth{depth}"));
                }
            }
            if let Some(tag) = tag {
                for sel in selectors {
                    merge(&format!("{sel}.{tag}"))
                }
            }
            if n.properties.contains_key("ink.link") {
                merge("hyperlink");
            }
            if tree && row.trim_start_matches(['*', '+', '-']).starts_with('_') {
                merge("boxless");
                n.properties.insert("uml.symbol".into(), "label".into());
            }
            if parents.contains(n.id.as_str()) {
                for selector in ["arrow".to_string(), format!("arrow.depth{depth}")] {
                    if let Some(props) = self.colors.get(&selector) {
                        used.insert(selector);
                        for (key, value) in props {
                            let k = if key == "text" { "color" } else { key };
                            n.properties.insert(format!("ink.arrow.{k}"), value.clone());
                        }
                    }
                }
            }
            if n.properties.contains_key("ink.link") {
                attrs.entry("color").or_insert("#0000ee");
            }
            for (key, value) in &attrs {
                if !matches!(*key, "fill" | "stroke" | "text" | "weight") {
                    n.properties.insert(format!("ink.{key}"), value.to_string());
                }
            }
            if i == 0 {
                for (key, val) in [
                    ("nodeGap", self.node_gap),
                    ("rankGap", self.rank_gap),
                    ("groupInheritance", self.group_inheritance),
                ] {
                    if let Some(val) = val {
                        n.properties.insert(format!("ink.{key}"), val.to_string());
                    }
                }
                if let Some(props) = self.colors.get("title")
                    && raw.iter().any(|s| s.trim().starts_with("title "))
                {
                    used.insert("title".into());
                    for (k, v) in props {
                        n.properties.insert(format!("ink.title.{k}"), v.clone());
                    }
                }
            }
            if ["fill", "stroke", "text", "weight", "dash"]
                .iter()
                .any(|k| attrs.contains_key(k))
                && !n.properties.contains_key("flow.style")
            {
                let get = |s, fallback| attrs.get(s).copied().unwrap_or(fallback);
                let mut p = format!(
                    "{} {} {}",
                    get("fill", "#ffffff"),
                    get("stroke", "#159581"),
                    get("text", "#263e59")
                );
                if let Some(w) = attrs.get("weight") {
                    p.push_str(&format!(" w={w}"))
                }
                if let Some(dash) = attrs.get("dash") {
                    p.push_str(&format!(" d={dash}"))
                }
                n.properties.insert("flow.style".into(), p);
            }
        }
        for (index, e) in d.edges.iter().enumerate() {
            if let Some(&i) = positions.get(&e.from) {
                let attrs = &mut d.nodes[i].properties;
                if let Some(curve) = &self.grid_curve {
                    attrs
                        .entry(format!("edge.{index}.curve"))
                        .or_insert_with(|| curve.clone());
                }
                if let Some(corner) = self.corner {
                    attrs.insert(format!("edge.{index}.radius"), corner.to_string());
                }
            }
        }
        self.partial |= used.len() != self.colors.len();
        if self.grid {
            self.position(d);
        } else if d
            .nodes
            .iter()
            .any(|n| n.properties.keys().any(|k| k.starts_with("grid.")))
        {
            self.partial = true
        }
    }
    fn position(&mut self, d: &mut Diagram) {
        if !d.groups.is_empty() {
            self.partial = true;
            return;
        }
        let geom = crate::render::geometry(d);
        let step = |n: &Node, k: &str| {
            n.properties
                .get(k)
                .and_then(|v| number(v))
                .filter(|&v| v > 0)
        };
        let mut cells = BTreeMap::<(i32, i32), Vec<usize>>::new();
        let mut loose = vec![];
        let mut cols = BTreeMap::new();
        let mut rows = BTreeMap::new();
        for (i, n) in d.nodes.iter().enumerate() {
            match (step(n, "grid.row"), step(n, "grid.column")) {
                (Some(r), Some(c)) => cells.entry((r, c)).or_default().push(i),
                _ => {
                    self.partial |= n.properties.keys().any(|k| k.starts_with("grid."));
                    loose.push(i)
                }
            }
        }
        self.partial |= self.placements.values().any(|v| !v.is_empty());
        let row = cells.keys().next_back().map_or(1, |(r, _)| r + 1);
        for (i, n) in loose.into_iter().enumerate() {
            cells.insert((row, i as i32 + 1), vec![n]);
        }
        let gap = self.gaps[2].unwrap_or(16);
        for (&(r, c), ids) in &mut cells {
            ids.sort_by_key(|&i| {
                match d.nodes[i]
                    .properties
                    .get("grid.horizontalAlign")
                    .map(String::as_str)
                {
                    Some("left") => 0,
                    Some("right") => 2,
                    _ => 1,
                }
            });
            let width = ids.iter().map(|&i| geom[i].2 * 2 + gap).sum::<i32>() - gap;
            let height = ids.iter().map(|&i| geom[i].3 * 2).max().unwrap_or(0);
            let w = cols.entry(c).or_insert(0);
            *w = width.max(*w);
            let h = rows.entry(r).or_insert(0);
            *h = height.max(*h);
        }
        let offsets = |sizes: &BTreeMap<i32, i32>, gap: i32| {
            let mut offset = 0;
            sizes
                .iter()
                .map(|(&k, &w)| {
                    let p = offset;
                    offset += w + gap;
                    (k, p)
                })
                .collect::<BTreeMap<_, _>>()
        };
        let xs = offsets(&cols, self.gaps[1].unwrap_or(72));
        let ys = offsets(&rows, self.gaps[0].unwrap_or(68));
        for ((r, c), ids) in cells {
            let width = ids.iter().map(|&i| geom[i].2 * 2 + gap).sum::<i32>() - gap;
            let mut x = xs[&c] + (cols[&c] - width) / 2;
            for i in ids {
                let n = &mut d.nodes[i];
                let (_, _, rx, ry) = geom[i];
                let y = ys[&r]
                    + match n.properties.get("grid.verticalAlign").map(String::as_str) {
                        Some("top") => ry,
                        Some("bottom") => rows[&r] - ry,
                        _ => rows[&r] / 2,
                    };
                n.pos = Some((x + rx, y));
                x += rx * 2 + gap;
            }
        }
    }
    pub fn finish(self, mut svg: String) -> String {
        if self.no_head {
            svg = svg.replace(" marker-end=\"url(#flow-tip)\"", "")
        }
        if let Some(v) = self.connector {
            for old in ["#687f93", "#65aea6"] {
                for k in ["stroke", "fill"] {
                    svg = svg.replace(&format!(" {k}=\"{old}\""), &format!(" {k}=\"{v}\""))
                }
            }
        }
        if let Some(bg) = self.background
            && let Some((_, tail)) = svg.split_once("viewBox=\"")
            && let Some((v, _)) = tail.split_once('"')
        {
            let coords: Vec<_> = v.split_whitespace().collect();
            if let [x, y, w, h] = coords.as_slice() {
                svg=svg.replacen("</defs>",&format!("</defs><rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>"),1);
            }
        }
        svg
    }
}
