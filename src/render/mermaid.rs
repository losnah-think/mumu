//! Mermaid flowchart glyphs shared by the legacy and metadata syntaxes.
use super::{Bounds, Kind, Label, Node};
use std::fmt::Write;

pub(crate) fn canonical(name: &str) -> Option<&'static str> {
    Some(match name {
        "bang" => "bang",
        "browser" => "browser",
        "bucket" => "bucket",
        "notch-rect" | "card" | "notched-rectangle" => "notch-rect",
        "cloud" => "cloud",
        "hourglass" | "collate" => "hourglass",
        "bolt" | "com-link" | "lightning-bolt" => "bolt",
        "brace" | "brace-l" | "comment" => "brace",
        "brace-r" => "brace-r",
        "braces" => "braces",
        "console" => "console",
        "lean-r" | "in-out" | "lean-right" | "input" | "output" | "io" | "parallelogram" => {
            "lean-r"
        }
        "lean-l" | "lean-left" | "out-in" => "lean-l",
        "datastore" | "data-store" => "datastore",
        "cyl" | "cylinder" | "database" | "db" => "cyl",
        "diam" | "decision" | "diamond" | "question" => "diam",
        "delay" | "half-rounded-rectangle" => "delay",
        "h-cyl" | "das" | "horizontal-cylinder" => "h-cyl",
        "lin-cyl" | "disk" | "lined-cylinder" => "lin-cyl",
        "curv-trap" | "curved-trapezoid" | "display" => "curv-trap",
        "div-rect" | "div-proc" | "divided-process" | "divided-rectangle" => "div-rect",
        "doc" | "document" | "refdoc" => "doc",
        "rounded" | "event" | "round" => "rounded",
        "tri" | "extract" | "triangle" => "tri",
        "folder" | "directory" => "folder",
        "fork" | "join" => "fork",
        "win-pane" | "internal-storage" | "window-pane" => "win-pane",
        "f-circ" | "filled-circle" | "junction" => "f-circ",
        "lin-doc" | "lined-document" => "lin-doc",
        "lin-rect" | "lin-proc" | "lined-process" | "lined-rectangle" | "shaded-process" => {
            "lin-rect"
        }
        "notch-pent" | "loop-limit" | "notched-pentagon" => "notch-pent",
        "flip-tri" | "flipped-triangle" | "manual-file" => "flip-tri",
        "sl-rect" | "manual-input" | "sloped-rectangle" => "sl-rect",
        "trap-t" | "inv-trapezoid" | "manual" | "trapezoid-top" => "trap-t",
        "docs" | "documents" | "st-doc" | "stacked-document" => "docs",
        "st-rect" | "processes" | "procs" | "stacked-rectangle" => "st-rect",
        "odd" | "asymmetric" => "odd",
        "flag" | "paper-tape" => "flag",
        "person" => "person",
        "hex" | "hexagon" | "prepare" => "hex",
        "trap-b" | "priority" | "trapezoid" | "trapezoid-bottom" => "trap-b",
        "rect" | "proc" | "process" | "rectangle" | "task" | "action" => "rect",
        "circle" | "circ" => "circle",
        "sm-circ" | "small-circle" | "start" => "sm-circ",
        "dbl-circ" | "double-circle" => "dbl-circ",
        "fr-circ" | "framed-circle" | "stop" | "end" => "fr-circ",
        "bow-rect" | "bow-tie-rectangle" | "stored-data" => "bow-rect",
        "fr-rect" | "framed-rectangle" | "subproc" | "subprocess" | "subroutine" => "fr-rect",
        "cross-circ" | "crossed-circle" | "summary" => "cross-circ",
        "tag-doc" | "tagged-document" => "tag-doc",
        "tag-rect" | "tag-proc" | "tagged-process" | "tagged-rectangle" => "tag-rect",
        "stadium" | "pill" | "terminal" => "stadium",
        "text" => "text",
        _ => return None,
    })
}

pub(super) fn shape(kind: Kind, node: &Node) -> Option<&'static str> {
    // .flow stencils use the mxgraph. namespace; leave those and any
    // nodes with field compartments to the existing renderer.
    if !matches!(kind, Kind::Flow | Kind::Mindmap | Kind::Swimlane)
        || !node.details.is_empty()
        || node.owner.is_some()
    {
        return None;
    }
    canonical(node.shape.as_deref()?)
}

pub(super) fn bounds(shape: &str, title: &Label) -> Bounds {
    let (w, h) = (title.w, title.h);
    let (rx, ry) = match shape {
        "circle" | "dbl-circ" | "fr-circ" | "sm-circ" | "f-circ" | "cross-circ" => {
            let padding = match shape {
                "dbl-circ" | "fr-circ" => 18,
                "sm-circ" => 6,
                _ => 12,
            };
            let r = (((w as f64).hypot(h as f64) / 2.).ceil() as i32 + padding).max(20);
            (r, r)
        }
        "diam" => (w + 22, h + 21),
        "tri" | "flip-tri" => (w + 40, h + 34),
        "stadium" => (w / 2 + h / 2 + 34, h / 2 + 14),
        "text" => (w / 2 + 6, h / 2 + 6),
        _ => ((w / 2 + 26).max(46), h / 2 + 23),
    };
    Bounds {
        rx,
        ry,
        ..Bounds::default()
    }
}

pub(super) fn draw(out: &mut String, shape: &str, b: Bounds, label: &Label) {
    let (x, y) = (b.rx, b.ry);
    let (w, h) = (x * 2, y * 2);
    let (l, r, t, z) = (16 - x, x - 16, 12 - y, y - 12);
    let mut dy = 0;
    let mut text = "#263e59";
    let (fill, stroke) = match shape {
        "diam" => {
            text = "#805218";
            ("#fff6df", "#d7972f")
        }
        "cyl" | "lin-cyl" | "h-cyl" | "bucket" => ("#ddf6f0", "#159581"),
        "fork" | "f-circ" => {
            text = "#ffffff";
            ("#087f72", "#087f72")
        }
        _ => ("#ffffff", "#91a9bd"),
    };
    // All subpaths inherit one palette. style::paint replaces the group
    // fill and stroke and the label's text color independently.
    write!(
        out,
        r#"<g fill="{fill}" stroke="{stroke}" stroke-width="1.7" stroke-linejoin="round">"#
    )
    .unwrap();
    let path = match shape {
        "circle" | "dbl-circ" | "fr-circ" | "sm-circ" | "f-circ" | "cross-circ" => {
            write!(out, r#"<circle cx="0" cy="0" r="{x}"/>"#).unwrap();
            match shape {
                "dbl-circ" | "fr-circ" => {
                    let sw = if shape == "fr-circ" { 5 } else { 1 };
                    write!(
                        out,
                        r#"<circle cx="0" cy="0" r="{}" stroke-width="{sw}" fill="none"/>"#,
                        x - 7
                    )
                    .unwrap()
                }
                "cross-circ" => {
                    let a = x * 707 / 1000;
                    write!(
                        out,
                        r#"<path d="M-{a} -{a}L{a} {a}M-{a} {a}L{a} -{a}" opacity=".5"/>"#
                    )
                    .unwrap()
                }
                _ => {}
            }
            String::new()
        }
        "diam" => format!("M0 -{y}L{x} 0 0 {y} -{x} 0Z"),
        "hex" => format!("M{l} -{y}H{r}L{x} 0 {r} {y}H{l}L-{x} 0Z"),
        "odd" => format!("M-{x} -{y}H{x}V{y}H-{x}L{l} 0Z"),
        "lean-r" => format!("M{l} -{y}H{x}L{r} {y}H-{x}Z"),
        "lean-l" => format!("M-{x} -{y}H{r}L{x} {y}H{l}Z"),
        "trap-b" => format!("M{l} -{y}H{r}L{x} {y}H-{x}Z"),
        "trap-t" => format!("M-{x} -{y}H{x}L{r} {y}H{l}Z"),
        "tri" => {
            dy = y / 3;
            format!("M0 -{y}L{x} {y}H-{x}Z")
        }
        "flip-tri" => {
            dy = -y / 3;
            format!("M-{x} -{y}H{x}L0 {y}Z")
        }
        "sl-rect" => format!("M-{x} {t}L{x} -{y}V{y}H-{x}Z"),
        "notch-rect" => format!("M{l} -{y}H{x}V{y}H-{x}V{t}Z"),
        "notch-pent" => format!("M-{x} {t}L{l} -{y}H{r}L{x} {t}V{y}H-{x}Z"),
        "delay" => format!("M-{x} -{y}H{r}A16 {y} 0 0 1 {r} {y}H-{x}Z"),
        "curv-trap" => format!("M{l} -{y}H{r}A16 {y} 0 0 1 {r} {y}H{l}L-{x} 0Z"),
        "bow-rect" => format!("M-{x} -{y}H{r}A16 {y} 0 0 1 {r} {y}H-{x}A16 {y} 0 0 0 -{x} -{y}Z"),
        "h-cyl" => format!(
            "M{l} -{y}H{r}A16 {y} 0 0 1 {r} {y}H{l}A16 {y} 0 0 1 {l} -{y}ZM{r} -{y}A16 {y} 0 0 0 {r} {y}"
        ),
        "cyl" | "bucket" | "lin-cyl" => {
            dy = 7;
            let bx = if shape == "bucket" { r } else { x };
            let inner = if shape == "lin-cyl" {
                format!("M-{x} {}a{x} 12 0 0 0 {w} 0", t + 6)
            } else {
                String::new()
            };
            format!(
                "M-{x} {t}A{x} 12 0 0 1 {x} {t}L{bx} {z}A{bx} 12 0 0 1 -{bx} {z}ZM-{x} {t}a{x} 12 0 0 0 {w} 0{inner}"
            )
        }
        "datastore" => format!("M-{x} -{y}H{x}M-{x} {y}H{x}"),
        "fr-rect" => format!("M-{x} -{y}H{x}V{y}H-{x}ZM{l} -{y}V{y}M{r} -{y}V{y}"),
        "tag-rect" => format!("M-{x} -{y}H{x}V{y}H-{x}ZM{r} {y}L{x} {z}"),
        "win-pane" | "lin-rect" | "div-rect" => {
            let mut d = format!("M-{x} -{y}H{x}V{y}H-{x}Z");
            if shape != "div-rect" {
                write!(d, "M{l} -{y}V{y}").unwrap()
            }
            if shape != "lin-rect" {
                write!(d, "M-{x} {t}H{x}").unwrap();
                dy = 6
            }
            d
        }
        "brace" | "brace-r" | "braces" => {
            for dir in [-1, 1] {
                if dir == 1 && shape == "brace-r" || dir == -1 && shape == "brace" {
                    continue;
                }
                write!(out,r#"<path transform="scale({dir} 1)" fill="none" d="M{l} -{y}q-8 0 -8 8V-8q0 8 -8 8q8 0 8 8V{}q0 8 8 8"/>"#,y-8).unwrap()
            }
            String::new()
        }
        "doc" | "docs" | "flag" | "tag-doc" | "lin-doc" | "st-rect" => {
            let stack = matches!(shape, "docs" | "st-rect");
            let rx = if stack { x - 12 } else { x };
            if stack {
                write!(
                    out,
                    r#"<path d="M-{r} -{y}H{x}V{z}H-{r}Z M{} {}H{}V{}H{}Z"/>"#,
                    8 - x,
                    6 - y,
                    x - 6,
                    y - 6,
                    8 - x
                )
                .unwrap()
            }
            let top = if stack { t } else { -y };
            let mut d = if shape == "flag" {
                format!("M-{x} {t}q{} -18 {x} 0t{x} 0", x / 2)
            } else {
                format!("M-{x} {top}H{rx}")
            };
            if shape == "st-rect" {
                write!(d, "V{y}H-{x}Z").unwrap()
            } else {
                let a = (rx + x) / 2;
                write!(d, "V{z}q-{} -18 -{a} 0t-{a} 0Z", a / 2).unwrap()
            }
            if shape == "lin-doc" {
                write!(d, "M{l} -{y}V{z}").unwrap()
            }
            if shape == "tag-doc" {
                write!(d, "M{r} {}L{x} {}", z - 4, z - 16).unwrap()
            }
            d
        }
        "hourglass" => format!("M-{x} -{y}H{x}L-{x} {y}H{x}Z"),
        "folder" => format!("M-{x} -{y}H-6L6 {t}H{x}V{y}H-{x}ZM-{x} {t}H6"),
        "browser" | "console" => {
            dy = 10;
            let sign = if shape == "browser" {
                format!("M{l} {t}h4m6 0h4m6 0h4")
            } else {
                format!("M{l} {}l6 5 -6 5m12 0h8", t - 5)
            };
            format!("M-{x} -{y}H{x}V{y}H-{x}ZM-{x} {}H{x}{sign}", t + 10)
        }
        "person" => {
            dy = 12;
            format!(
                "M-11 {}a11 11 0 1 0 22 0a11 11 0 1 0 -22 0ZM-{x} {y}V{}Q-{x} {} 0 {}T{x} {}V{y}Z",
                t,
                t + 25,
                t + 11,
                t + 11,
                t + 25
            )
        }
        "cloud" => format!(
            "M{l} {z}Q{} 0 {l} {t}Q0 {} {r} {t}Q{} 0 {r} {z}Q0 {} {l} {z}Z",
            -x - 16,
            -y - 12,
            x + 16,
            y + 12
        ),
        "bang" => format!(
            "M-{x} 0L{l} -8 -{x} -{y} 0 {t} {x} -{y} {r} -8 {x} 0 {r} 8 {x} {y} 0 {z} -{x} {y} {l} 8Z"
        ),
        "bolt" => format!("M-{x} -{y}H0L-12 -9H{x}L0 {y}L12 9H-{x}Z"),
        "text" => String::new(),
        _ => {
            let radius = match shape {
                "rounded" => 9,
                "stadium" => y,
                _ => 0,
            };
            write!(
                out,
                r#"<rect x="-{x}" y="-{y}" width="{w}" height="{h}" rx="{radius}"/>"#
            )
            .unwrap();
            String::new()
        }
    };
    if !path.is_empty() {
        write!(out, r#"<path d="{path}"/>"#).unwrap()
    }
    out.push_str("</g>");
    label.draw(out, 0, dy, 16, text)
}
