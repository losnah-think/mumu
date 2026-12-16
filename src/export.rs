//! Uncompressed editable mxGraph and drawio-skill Diagram IR v1.
use crate::{
    Diagram, Kind, Node,
    render::{activity_routes, geometry, group_geometry, guard, return_ports},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\n', "&#xa;")
}

fn node_style(d: &Diagram, n: &Node) -> String {
    let t = n.kind.as_str();
    let shape = if let Some(s) = &n.shape {
        format!("shape={s};outlineConnect=0;")
    } else if d.kind == Kind::Network {
        let network = match t {
            "loadbalancer" => "load_balancer",
            "ap" => "wireless_hub",
            "nas" => "nas_filer",
            _ => t,
        };
        format!("shape=mxgraph.networks.{network};outlineConnect=0;")
    } else if d.kind == Kind::Bpmn {
        match t {
            "start" | "end" | "timer" | "message" | "event" => {
                let outline = match t {
                    "end" => "end",
                    "event" => "catching",
                    _ => "standard",
                };
                let symbol = match t {
                    "timer" | "message" => t,
                    _ => "general",
                };
                format!(
                    "shape=mxgraph.bpmn.event;outline={outline};symbol={symbol};aspect=fixed;verticalLabelPosition=bottom;verticalAlign=top;"
                )
            }
            "gateway" | "parallel" | "inclusive" | "complex" => {
                let gw = if t == "gateway" { "exclusive" } else { t };
                format!(
                    "shape=mxgraph.bpmn.gateway2;gwType={gw};perimeter=rhombusPerimeter;verticalLabelPosition=bottom;verticalAlign=top;"
                )
            }
            "data" => "shape=mxgraph.bpmn.data2;size=15;".into(),
            "annotation" => "shape=mxgraph.flowchart.annotation_2;".into(),
            _ => {
                let marker = match t {
                    "task" => "abstract",
                    "rule" => "businessRule",
                    _ => t,
                };
                format!("shape=mxgraph.bpmn.task2;rectStyle=rounded;size=10;taskMarker={marker};")
            }
        }
    } else {
        match t {
            "actor"|"object" if d.kind==Kind::Sequence=>"shape=umlLifeline;perimeter=lifelinePerimeter;size=44;verticalAlign=top;spacingTop=12;",
            "start"|"end"=>"ellipse;perimeter=ellipsePerimeter;",
            "decision"=>"rhombus;perimeter=rhombusPerimeter;",
            "database"|"storage"|"cache"=>"shape=cylinder3;boundedLbl=1;size=12;",
            "document"=>"shape=document;",
            "io"=>"shape=parallelogram;perimeter=parallelogramPerimeter;",
            "subprocess"=>"shape=process;",
            "person"=>"shape=mxgraph.c4.person2;",
            "port"=>"shape=mxgraph.sysml.port;",
            "table"|"entity"|"class"|"abstract"|"enum"|"interface"|"requirement"|"block"=>"rounded=0;align=left;spacingLeft=10;",
            "external"=>"rounded=1;dashed=1;",
            "queue"=>"shape=cylinder;size=10;",
            "process"=>"rounded=0;",
            _=>"rounded=1;arcSize=14;",
        }.into()
    };
    let (fill, stroke, font) = match d.theme.as_str() {
        "dark" => ("#213345", "#94c4d3", "#ffffff"),
        "corporate" => ("#e3f2fd", "#1565c0", "#113453"),
        "colorblind-safe" => ("#fff6de", "#0072b2", "#162f4a"),
        _ => match t {
            "start" | "end" | "root" | "database" | "success" | "recovery" | "ok" => {
                ("#EAF1FF", "#084CB5", "#191A5B")
            }
            "decision" | "gateway" | "queue" | "waiting" | "failure" | "alert" | "error"
            | "security" => ("#fff6df", "#d7972f", "#805218"),
            "external" | "client" | "input" => ("#eef2f7", "#64748b", "#243248"),
            "person" | "system" | "container" => ("#dcecff", "#1865aa", "#124671"),
            _ => ("#F5F8FC", "#79899F", "#101D38"),
        },
    };
    let outside = d.kind == Kind::Network
        || n.shape.is_some()
        || shape.contains("verticalLabelPosition=bottom");
    let (layout, font) = if outside {
        (
            "verticalLabelPosition=bottom;verticalAlign=top;labelBackgroundColor=#ffffff;labelWidth=140;",
            "#203854",
        )
    } else {
        ("", font)
    };
    let (fill, stroke, font) = n.palette().unwrap_or((fill, stroke, font));
    let hand = if d.theme == "handdrawn" {
        "sketch=1;curveFitting=1;"
    } else {
        ""
    };
    format!(
        "{shape}{hand}{layout}whiteSpace=wrap;html=0;fillColor={fill};strokeColor={stroke};fontColor={font};fontSize=14;strokeWidth=1.6;"
    )
}

fn edge_style(kind: &str) -> &'static str {
    match kind {
        "one_to_one" => "startArrow=ERmandOne;endArrow=ERmandOne;",
        "one_to_many" => "startArrow=ERmandOne;endArrow=ERzeroToMany;",
        "many_to_one" => "startArrow=ERzeroToMany;endArrow=ERmandOne;",
        "many_to_many" => "startArrow=ERzeroToMany;endArrow=ERzeroToMany;",
        "inherits" => "endArrow=block;endFill=0;",
        "implements" => "endArrow=block;endFill=0;dashed=1;",
        "composition" => "startArrow=diamondThin;startFill=1;endArrow=none;",
        "aggregation" => "startArrow=diamondThin;startFill=0;endArrow=none;",
        "contains" => "startArrow=sysMLPackCont;endArrow=none;",
        "association" | "physical" | "binding" | "connector" => "endArrow=none;",
        "vpn" | "logical" => "dashed=1;endArrow=none;",
        "conditional" => "startArrow=diamondThin;startFill=0;endArrow=blockThin;",
        "default" => "startArrow=dash;endArrow=blockThin;",
        "message" => "startArrow=oval;startFill=0;dashed=1;endArrow=blockThin;",
        "emphasis" => "strokeWidth=3;endArrow=blockThin;endFill=1;",
        "dashed" | "batch" | "retry" | "timeout" | "async" | "return" | "dependency" | "skip"
        | "derive" | "satisfy" | "verify" | "refine" | "trace" => "dashed=1;endArrow=open;",
        _ => "endArrow=blockThin;endFill=1;",
    }
}

fn properties(n: &Node) -> Value {
    let mut props = json!(n.properties);
    if let Some(owner) = &n.owner {
        props["owner"] = json!(owner);
    }
    if !n.details.is_empty() {
        props["fields"] = json!(n.details);
    }
    if let Some(source) = n.source {
        props["source_line"] = json!(source);
    }
    props
}

// The ordinal only distinguishes parallel edges. Renaming a label does not change identity.
fn edge_ids(d: &Diagram) -> Vec<String> {
    let mut counts = HashMap::new();
    d.edges
        .iter()
        .map(|e| {
            let i = counts.entry((&e.from, &e.to)).or_insert(0);
            *i += 1;
            format!("edge:{}:{}:{i}", e.from, e.to)
        })
        .collect()
}

pub fn ir(d: &Diagram) -> String {
    if d.view.is_some() {
        return json!({"format":"flow-view","diagram":d}).to_string();
    }
    let nodes: Vec<_> = d.nodes.iter().zip(geometry(d)).map(|(n, (x, y, rx, ry))| {
        let mut v=json!({"id":n.id,"kind":n.kind,"label":n.label,"properties":properties(n),
            "provenance":{"line":n.line},"style":node_style(d,n),"x":x-rx,"y":y-ry,"width":rx*2,"height":ry*2});
        if let Some(group)=&n.group{
            v["group"]=json!(group);
            v["groupLabel"]=json!(d.groups.iter().find(|g|g.id==*group).map(|g|&g.label));
        }
        v
    }).collect();
    let edges: Vec<_> = d
        .edges
        .iter()
        .zip(edge_ids(d))
        .map(|(e, id)| {
            json!({
                "id":id,"source":e.from,"target":e.to,"label":e.label,"kind":e.kind,
                "properties":{},"provenance":{"line":e.line},"style":edge_style(&e.kind)
            })
        })
        .collect();
    serde_json::to_string_pretty(&json!({
        "schema":"drawio-skill/diagram-ir/v1",
        "metadata":{"title":d.title,"type":d.kind,"direction":d.direction,"theme":d.theme,"groups":d.groups},
        "nodes":nodes,"edges":edges,"views":[]
    })).unwrap()
}

pub fn drawio(d: &Diagram) -> String {
    if let Some(view) = &d.view {
        return view.drawio(&d.title);
    }
    let mut boxes = geometry(d);
    for (n, b) in d.nodes.iter().zip(&mut boxes) {
        if d.kind == Kind::Network || n.shape.is_some() {
            b.2 = b.2.min(45);
            b.3 = b.3.min(33);
        }
        if d.kind == Kind::Bpmn
            && matches!(
                n.kind.as_str(),
                "start"
                    | "end"
                    | "timer"
                    | "message"
                    | "event"
                    | "gateway"
                    | "parallel"
                    | "inclusive"
                    | "complex"
            )
        {
            b.2 = 27;
            b.3 = 27;
        }
    }
    let groups = if d.groups.is_empty() {
        vec![]
    } else {
        group_geometry(d)
    };
    let routes = activity_routes(d);
    let returns = return_ports(d);
    let dx = 40
        - boxes
            .iter()
            .chain(&groups)
            .map(|b| b.0 - b.2)
            // An outer bypass can carry a guard up to 160 px wide.
            .chain(routes.iter().flatten().map(|p| p.0 - 40))
            .chain(returns.iter().flatten().map(|p| p.x - p.rx))
            .min()
            .unwrap_or(0);
    let dy = 40
        - boxes
            .iter()
            .chain(&groups)
            .map(|b| b.1 - b.3)
            .chain(returns.iter().flatten().map(|p| p.y - p.ry))
            .chain(routes.iter().flatten().map(|p| p.1))
            .min()
            .unwrap_or(0);
    let dx = if d.kind == Kind::Waterfall {
        dx + 300
    } else if returns.iter().any(Option::is_some) {
        dx + 61
    } else {
        dx
    };
    let mut out = format!(
        r#"<mxfile host="MUMU"><diagram id="flow" name="{}"><mxGraphModel grid="1" gridSize="10" page="0"><root><mxCell id="0"/><mxCell id="1" parent="0"/>"#,
        xml(&d.title)
    );
    let mut parents = HashMap::new();
    for (g, (x, y, rx, ry)) in d.groups.iter().zip(groups) {
        parents.insert(&g.id, (x - rx, y - ry));
        write!(out,r##"<mxCell id="group:{}" vertex="1" parent="1" value="{}" style="swimlane;startSize=30;html=0;collapsible=0;align=left;spacingLeft=12;fillColor=#e5f2f6;strokeColor=#8baebe;fontStyle=1;"><mxGeometry x="{}" y="{}" width="{}" height="{}" as="geometry"/></mxCell>"##,g.id,xml(&g.label),x-rx+dx,y-ry+dy,2*rx,2*ry).unwrap();
    }
    let sequence = d.kind == Kind::Sequence;
    let seq_height = 100 + 68 * d.edges.len();
    for (n, (x, y, rx, ry)) in d.nodes.iter().zip(boxes.iter().copied()) {
        let (parent, px, py) = match &n.group {
            Some(g) => {
                let (gx, gy) = parents[g];
                (format!("group:{g}"), gx, gy)
            }
            None => ("1".to_string(), -dx, -dy),
        };
        let mut value = n.label.clone();
        let mut style = node_style(d, n);
        if matches!(d.kind, Kind::Timeline | Kind::Waterfall)
            && let Some(at) = n.properties.get("flow.at")
        {
            let unit = n.properties.get("flow.unit").map_or("", String::as_str);
            write!(value, "\n{at} {unit} · {}", n.kind).unwrap();
            if d.kind == Kind::Waterfall {
                write!(
                    style,
                    "labelPosition=left;align=right;labelWidth=270;spacingRight={};",
                    x - rx + 20
                )
                .unwrap();
            }
        }
        for field in &n.details {
            write!(value, "\n{field}").unwrap();
        }
        let h = if sequence {
            seq_height
        } else {
            (2 * ry) as usize
        };
        let props = xml(&properties(n).to_string());
        let provenance = xml(&json!({"line":n.line}).to_string());
        write!(out,r#"<mxCell id="{id}" data-model-id="{id}" data-kind="{}" data-properties="{props}" data-source-properties="{props}" data-provenance="{provenance}" value="{}" style="{}" vertex="1" parent="{parent}"><mxGeometry x="{}" y="{}" width="{}" height="{h}" as="geometry"/></mxCell>"#,n.kind,xml(&value),style,x-rx-px,y-ry-py,2*rx,id=n.id).unwrap();
    }
    let bounds: HashMap<_, _> = d
        .nodes
        .iter()
        .zip(boxes.iter().copied())
        .map(|(n, b)| (&n.id, (n, b)))
        .collect();
    let right = matches!(d.direction.as_str(), "right" | "left");
    let mut detour = boxes
        .iter()
        .map(|(x, y, w, h)| if right { y + h + dy } else { x + w + dx })
        .max()
        .unwrap_or_default()
        + 45;
    let mut badges = HashSet::new();
    for (i, (e, id)) in d.edges.iter().zip(edge_ids(d)).enumerate() {
        let mut points = String::new();
        let mut label_pos = String::new();
        let (source, (ax, ay, arx, ary)) = bounds[&e.from];
        let decision = source.kind == "decision";
        let (destination, b) = bounds[&e.to];
        let alias;
        let (target, (bx, by, brx, bry)) = if let Some(p) = returns.get(i).and_then(Option::as_ref)
        {
            let number = p.number;
            if badges.insert(&e.to) {
                // A child cell moves with the actual destination in draw.io.
                write!(out,r##"<mxCell id="mumu:destination:{to}" data-kind="mumu-destination" data-return-target="{to}" data-return-number="{number:02}" vertex="1" parent="{to}" connectable="0" value="{number:02}" style="ellipse;aspect=fixed;html=0;fillColor=#144997;strokeColor=none;fontColor=#FFFFFF;fontSize=14;fontStyle=1;"><mxGeometry x="-61" y="{}" width="38" height="38" as="geometry"/></mxCell>"##,b.3-19+p.badge_dy,to=e.to).unwrap();
            }
            alias = format!("mumu:return:{id}");
            let name = xml(&destination.label);
            write!(out,r##"<mxCell id="{alias}" data-kind="mumu-return" data-flow-return="{to}" data-return-number="{number:02}" data-return-edge="{i}" data-return-name="{name}" vertex="1" parent="1" value="↩ {number:02}  {name}" style="rounded=1;arcSize=50;html=0;whiteSpace=wrap;fillColor=#EDF5FF;strokeColor=#84A8E0;fontColor=#144997;fontSize=13;fontStyle=1;"><mxGeometry x="{}" y="{}" width="{}" height="{}" as="geometry"/></mxCell>"##,p.x-p.rx+dx,p.y-p.ry+dy,2*p.rx,2*p.ry,to=e.to).unwrap();
            (&alias, (p.x, p.y, p.rx, p.ry))
        } else {
            (&e.to, b)
        };
        let path = routes.get(i).filter(|p| p.len() >= 2);
        let routing = if let Some(path) = path {
            // Keep the renderer's distinct ports, including points on a diamond's slope.
            let port = |p: i32, center: i32, radius: i32| {
                let relative = f64::from(p - center + radius) / f64::from(2 * radius);
                (relative * 100_000.).round() / 100_000.
            };
            let (x, y) = path[0];
            let (sx, sy) = (port(x, ax, arx), port(y, ay, ary));
            let (x, y) = path[path.len() - 1];
            let (tx, ty) = (port(x, bx, brx), port(y, by, bry));
            if path.len() > 2 {
                points.push_str(r#"<Array as="points">"#);
                for (x, y) in &path[1..path.len() - 1] {
                    write!(points, r#"<mxPoint x="{}" y="{}"/>"#, x + dx, y + dy).unwrap();
                }
                points.push_str("</Array>");
            }
            // mxGraph measures edge labels from -1 to +1 along the full path.
            // Center the guard on the horizontal segment before the turn.
            if decision
                && !e.label.is_empty()
                && let &[(x, y), (u, v), (a, b)] = path.as_slice()
                && y == v
                && u == a
                && b != v
            {
                let drop = (b - v).abs() as f64;
                let offset = -drop / ((u - x).abs() as f64 + drop);
                label_pos = format!(r#" x="{offset:.5}""#);
            }
            format!(
                "edgeStyle=none;rounded=1;exitX={sx};exitY={sy};entryX={tx};entryY={ty};exitPerimeter=0;entryPerimeter=0;"
            )
        } else if sequence {
            let y = (85 + 68 * i) as f64 / seq_height as f64;
            let end = if e.from == e.to {
                y + 28.0 / seq_height as f64
            } else {
                y
            };
            format!(
                "edgeStyle=none;exitX=0.5;exitY={y};entryX=0.5;entryY={end};exitPerimeter=0;entryPerimeter=0;verticalAlign=bottom;"
            )
        } else if !right
            && (if d.direction == "up" {
                ay + ary < by - bry
            } else {
                by + bry < ay - ary
            })
            && e.from != e.to
        {
            points = format!(
                r#"<Array as="points"><mxPoint x="{detour}" y="{}"/><mxPoint x="{detour}" y="{}"/></Array>"#,
                ay + dy,
                by + dy
            );
            detour += 22;
            "edgeStyle=none;rounded=1;exitX=1;exitY=0.5;entryX=1;entryY=0.5;".into()
        } else if right
            && (if d.direction == "left" {
                ax + arx < bx - brx
            } else {
                bx + brx < ax - arx
            })
            && e.from != e.to
        {
            points = format!(
                r#"<Array as="points"><mxPoint x="{}" y="{detour}"/><mxPoint x="{}" y="{detour}"/></Array>"#,
                ax + dx,
                bx + dx
            );
            detour += 22;
            "edgeStyle=none;rounded=1;exitX=0.5;exitY=1;entryX=0.5;entryY=1;".into()
        } else if d.kind == Kind::Bpmn
            && right
            && ay > by
            && ax + arx < bx - brx
            && !boxes
                .iter()
                .any(|(x, y, w, h)| x - w <= ax && x + w >= ax && y + h >= by && y - h < ay - ary)
        {
            points = format!(
                r#"<Array as="points"><mxPoint x="{}" y="{}"/></Array>"#,
                ax + dx,
                by + dy
            );
            "edgeStyle=none;rounded=1;exitX=0.5;exitY=0;entryX=0;entryY=0.5;".into()
        } else if right && ax + arx < bx - brx && ay != by {
            let x = (ax + arx + bx - brx) / 2 + dx;
            points = format!(
                r#"<Array as="points"><mxPoint x="{x}" y="{}"/><mxPoint x="{x}" y="{}"/></Array>"#,
                ay + dy,
                by + dy
            );
            "edgeStyle=none;rounded=1;exitX=1;exitY=0.5;entryX=0;entryY=0.5;".into()
        } else {
            "edgeStyle=orthogonalEdgeStyle;rounded=1;".into()
        };
        let arrow = if matches!(d.kind, Kind::Tree | Kind::Mindmap) {
            "endArrow=none;"
        } else {
            edge_style(&e.kind)
        };
        let label = if decision && path.is_some() {
            xml(&guard(&e.label))
        } else {
            xml(&e.label)
        };
        write!(out,r##"<mxCell id="{id}" data-model-id="{id}" data-kind="{}" value="{label}" edge="1" parent="1" source="{}" target="{target}" style="{routing}{arrow}html=0;strokeColor=#617991;strokeWidth=1.5;fontSize=13;labelBackgroundColor=#ffffff;"><mxGeometry relative="1"{label_pos} as="geometry">{points}</mxGeometry></mxCell>"##,e.kind,e.from).unwrap();
    }
    out.push_str("</root></mxGraphModel></diagram></mxfile>");
    out
}
