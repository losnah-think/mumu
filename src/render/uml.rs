//! Symbols which need a different outline from a generic task. The parser
//! records them separately from business roles for graph analysis.
use super::*;

pub(super) fn mark(n: &Node) -> Option<&str> {
    n.properties.get("uml.symbol").map(String::as_str)
}

fn glyph(mark: &str) -> Option<&'static str> {
    Some(match mark {
        "database" => "cyl",
        "cloud" => "cloud",
        "queue" => "h-cyl",
        "hexagon" => "hex",
        "rectangle" | "agent" => "rect",
        "card" => "notch-rect",
        "circle" => "circle",
        "folder" | "package" | "namespace" => "folder",
        "stack" | "collections" => "st-rect",
        "label" => "text",
        "process" => "fr-rect",
        "storage" => "rounded",
        "sdlreceive" => "odd",
        _ => return None,
    })
}

pub(super) fn bounds(n: &Node, c: &Caption) -> Option<Bounds> {
    let title = &c.title;
    if n.properties.contains_key("uml.container") {
        return Some(Bounds {
            rx: (title
                .w
                .max(c.details.iter().map(|d| d.w).max().unwrap_or(0))
                / 2
                + 32)
                .max(70),
            ry: (title.h + c.details.iter().map(|d| d.h + 5).sum::<i32>()) / 2 + 15,
            ..Bounds::default()
        });
    }
    let (rx, ry) = match mark(n)? {
        "port" | "portin" | "portout" => ((title.w / 2 + 16).max(24), title.h / 2 + 6),
        "file" | "artifact" | "node" | "frame" | "boundary" | "control" | "entity" => {
            ((title.w / 2 + 34).max(64), title.h / 2 + 26)
        }
        kind if glyph(kind).is_some() => return Some(mermaid::bounds(glyph(kind)?, title)),
        "start" | "end" | "terminate" => (14, 14),
        "note" => ((title.w / 2 + 22).max(46), title.h / 2 + 16),
        "grid-group" => (10, 10),
        "grid-arrow" => (title.w / 2 + 42, title.h / 2 + 30),
        "bar" => (52, 6),
        "connector" => {
            let r = (title.w.max(title.h) / 2 + 9).max(20);
            (r, r)
        }
        "input" | "output" | "object" | "procedure" | "acceptEvent" | "sendSignal" | "load"
        | "save" | "continuous" => ((title.w / 2 + 29).max(64), title.h / 2 + 15),
        "choice" => (20, 19),
        "person" | "interface" => ((title.w / 2 + 10).max(40), title.h / 2 + 32),
        "usecase" => ((title.w * 3 / 4 + 22).max(58), title.h * 3 / 4 + 15),
        "component" => (title.w / 2 + 32, title.h / 2 + 25),
        "action" | "state" if c.details.is_empty() => {
            ((title.w / 2 + 23).max(55), title.h / 2 + 15)
        }
        _ => return None,
    };
    Some(Bounds {
        rx,
        ry,
        ..Bounds::default()
    })
}

pub(super) fn draw(out: &mut String, n: &Node, b: Bounds, c: &Caption) -> bool {
    if bounds(n, c).is_none() {
        return false;
    }
    let shape = mark(n).unwrap_or("rectangle");
    let (x, y) = (b.rx, b.ry);
    let (w, h) = (x * 2, y * 2);
    let mut offset = 0;
    let mut label = true;
    let variant = n.properties.get("ink.variant").map(String::as_str);
    let corner = style::metric(n, "ink.corner");
    if n.properties.contains_key("uml.container") {
        let header = 16 - y + c.title.h / 2;
        let rule = header + c.title.h / 2 + 10 + c.details.iter().map(|d| d.h + 5).sum::<i32>();
        let radius = corner.unwrap_or(if shape == "state" { 14 } else { 5 });
        write!(out,r##"<g class="uml-container" fill="#f5f9fe" stroke="#829eb8" stroke-width="1.5"><rect x="-{x}" y="-{y}" width="{w}" height="{h}" rx="{radius}"/><path d="M-{x} {rule}H{x}"/></g>"##).unwrap();
        c.title.draw(out, 0, header, 16, "#244764");
        let mut top = header + c.title.h / 2 + 4;
        for detail in &c.details {
            detail.draw(out, 0, top + detail.h / 2, 14, "#405e76");
            top += detail.h + 5;
        }
        return true;
    }
    if (shape == "rectangle" && corner.is_some())
        || matches!(shape, "package" | "component") && variant == Some("rectangle")
    {
        let radius = corner.unwrap_or(0);
        write!(out,r##"<rect x="-{x}" y="-{y}" width="{w}" height="{h}" rx="{radius}" fill="#e6f1ff" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
        c.title.draw(out, 0, 0, 16, "#263e59");
        return true;
    }
    if let Some(key) = glyph(shape) {
        mermaid::draw(out, key, b, &c.title);
        return true;
    }
    match shape{
        "port"|"portin"|"portout"=>{
            write!(out,r##"<rect x="-{x}" y="-{y}" width="{w}" height="{h}" fill="#ffffff" stroke="#315777" stroke-width="1.7"/>"##).unwrap();
            if shape!="port"{
                let px=if shape=="portin"{4-x}else{x-10};
                write!(out,r##"<path transform="translate({px} 0)" d="M0 -5L6 0L0 5Z" fill="#315777"/>"##).unwrap();
            }
        }
        "node"|"file"|"artifact"|"frame"=>{
            let (u,v)=(x-14,14-y);
            let path=match shape{
                "node"=>format!("M-{x} {v}L-{u} -{y}H{x}V{}L{u} {y}H-{x}ZM-{x} {v}H{u}L{x} -{y}M{u} {v}V{y}",y-14),
                "frame"=>format!("M-{x} -{y}H{x}V{y}H-{x}ZM-{x} {v}H-{}L-{} -{y}",x-28,x-18),
                _=>format!("M-{x} -{y}H{u}L{x} {v}V{y}H-{x}ZM{u} -{y}V{v}H{x}"),
            };
            write!(out,r##"<path d="{path}" fill="#edf6ff" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
            offset=5;
        }
        "boundary"|"control"|"entity"=>{
            let icon=match shape{"boundary"=>"M-25 -12V12M-25 0H-15","control"=>"M-7 -18L0 -24M-7 -18L0 -12",_=>"M-18 16H18"};
            write!(out,r##"<g transform="translate(0 {})" fill="#f0f8ff" stroke="#4774b2" stroke-width="1.7"><circle r="15"/><path d="{icon}" fill="none"/></g>"##,25-y).unwrap();
            offset=21;
        }
        "start"|"end"|"terminate"=>{
            if shape=="start" {out.push_str(r##"<circle r="14" fill="#203d53" stroke="#203d53"/>"##)}
            else{
                out.push_str(r##"<circle r="14" fill="#ffffff" stroke="#203d53" stroke-width="2"/>"##);
                if shape=="end"{out.push_str(r##"<circle r="9" fill="#203d53"/>"##)}
                else{out.push_str(r##"<path d="M-9 -9L9 9M-9 9L9 -9" stroke="#203d53" stroke-width="2"/>"##)}
            }
            label=false;
        }
        "connector"=>write!(out,r##"<circle r="{x}" fill="#ffffff" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap(),
        "input"|"output"|"object"|"procedure"|"acceptEvent"|"sendSignal"|"load"|"save"|"continuous"=>{
            let u=x-16;
            let path=match shape{
                "input"|"acceptEvent"=>format!("M-{x} -{y}H{x}V{y}H-{x}L-{u} 0Z"),
                "output"|"sendSignal"=>format!("M-{x} -{y}H{u}L{x} 0L{u} {y}H-{x}Z"),
                "procedure"=>format!("M-{x} -{y}H{x}V{y}H-{x}ZM-{} -{y}V{y}M{} -{y}V{y}",x-8,x-8),
                "load"=>format!("M-{u} -{y}H{x}L{u} {y}H-{x}Z"),
                "save"=>format!("M-{x} -{y}H{u}L{x} {y}H-{u}Z"),
                "continuous"=>format!("M-{x} -{y}H{x}L{u} 0L{x} {y}H-{x}L-{u} 0Z"),
                _=>format!("M-{x} -{y}H{x}V{y}H-{x}Z"),
            };
            write!(out,r##"<path d="{path}" fill="#ffffff" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
        }
        "note"=>{
            let side=n.properties.get("uml.note.side").map_or("",String::as_str);
            match side{
                "header"|"footer"|"caption"=>{},
                "legend"|"mainframe"=>write!(out,r##"<rect x="-{x}" y="-{y}" width="{w}" height="{h}" fill="#f8fafc" stroke="#8597a8" stroke-width="1.5"/>"##).unwrap(),
                _=>{
                    let (u,v)=(x-14,14-y);
                    write!(out,r##"<path d="M-{x} -{y}H{u}L{x} {v}V{y}H-{x}ZM{u} -{y}V{v}H{x}" fill="#fff8d7" stroke="#b69c57" stroke-width="1.5"/>"##).unwrap();
                }
            }
        }
        "grid-group"=>{write!(out,r##"<rect x="-{x}" y="-{y}" width="{w}" height="{h}" rx="8" fill="#eff6fc" stroke="#84a1b5" stroke-width="1.6"/>"##).unwrap();label=false;}
        "grid-arrow"=>{
            let dirs=n.properties.get("grid.arrow").map_or("",String::as_str);
            let rx=x-18;let ry=y-18;
            let mut path=format!("M-{rx} -{ry}");
            if dirs.contains('u'){write!(path,"L-{} -{ry}V-{}L0 -{y}L{} -{}V-{ry}",rx/2,ry+7,rx/2,ry+7).unwrap();}
            write!(path,"H{rx}").unwrap();
            if dirs.contains('r'){write!(path,"H{}L{x} 0L{} {ry}",rx+4,rx+4).unwrap();}
            write!(path,"V{ry}H{rx}").unwrap();
            if dirs.contains('d'){write!(path,"H{}V{}L0 {y}L-{} {}V{ry}",rx/2,ry+7,rx/2,ry+7).unwrap();}
            write!(path,"H-{rx}").unwrap();
            if dirs.contains('l'){write!(path,"H-{}L-{x} 0L-{} -{ry}",rx+4,rx+4).unwrap();}
            write!(out,r##"<path d="{path}Z" fill="#dcebf9" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
        }
        "bar"=>{out.push_str(r##"<rect x="-52" y="-6" width="104" height="12" rx="2" fill="#203d53" stroke="#203d53"/>"##);label=false;}
        "choice"=>{out.push_str(r##"<path d="M0 -19L20 0L0 19L-20 0Z" fill="#fff6df" stroke="#d7972f" stroke-width="2"/>"##);label=false;}
        "person"|"interface"=>{
            let top=8-y;
            write!(out,r##"<g transform="translate(0 {top})" fill="#e6f1ff" stroke="#315777" stroke-width="2">"##).unwrap();
            if shape=="person" {
                match variant{
                    Some("awesome")=>out.push_str(r##"<circle cy="9" r="9" fill="#315777"/><path d="M-18 43V36Q-18 21 0 21T18 36V43Z" fill="#315777"/>"##),
                    Some("hollow")=>out.push_str(r#"<circle cy="9" r="9" fill="none"/><path d="M-18 43V36Q-18 21 0 21T18 36V43Z" fill="none"/>"#),
                    _=>out.push_str(r#"<circle cy="7" r="8"/><path d="M0 15V31 M-16 20H16 M-12 44L0 31L12 44" fill="none"/>"#),
                }
                if n.properties.contains_key("ink.business") {
                    out.push_str(r#"<path data-business="actor" d="M-6 13L6 1"/>"#);
                }
            }else{
                out.push_str(r#"<circle cy="23" r="18"/>"#);
            }
            out.push_str("</g>");offset=26;
        }
        "usecase"=>{write!(out,r##"<ellipse rx="{x}" ry="{y}" fill="#e6f1ff" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
            if n.properties.contains_key("ink.business") {
                write!(out,r##"<path data-business="usecase" d="M0 {y}L{x} 0" fill="none" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
            }
        }
        "component" if variant==Some("uml1")=>{
            write!(out,r##"<g fill="#e6f1ff" stroke="#4774b2" stroke-width="1.7"><rect x="{}" y="-{y}" width="{}" height="{h}"/><rect x="-{x}" y="-14" width="20" height="9"/><rect x="-{x}" y="5" width="20" height="9"/></g>"##,10-x,w-10).unwrap();
        }
        "action" if variant==Some("octagon")=>{
            let u=x-10;
            let v=y-10;
            write!(out,r##"<path d="M-{u} -{y}H{u}L{x} -{v}V{v}L{u} {y}H-{u}L-{x} {v}V-{v}Z" fill="#ffffff" stroke="#4774b2" stroke-width="1.7"/>"##).unwrap();
        }
        "component"=>{
            let ix=x-23;
            let iy=6-y;
            write!(out,r##"<g fill="#e6f1ff" stroke="#4774b2" stroke-width="1.7"><rect x="-{x}" y="-{y}" width="{w}" height="{h}"/><g transform="translate({ix} {iy})"><rect width="15" height="17"/><rect x="-4" y="3" width="8" height="4"/><rect x="-4" y="10" width="8" height="4"/></g></g>"##).unwrap();
            offset=6;
        }
        _=>write!(out,r##"<rect x="-{x}" y="-{y}" width="{w}" height="{h}" rx="{}" fill="#ffffff" stroke="#4774b2" stroke-width="1.7"/>"##,corner.unwrap_or(12)).unwrap()
    }
    if label {
        c.title.draw(out, 0, offset, 16, "#263e59")
    }
    true
}
