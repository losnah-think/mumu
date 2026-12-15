// Shared PlantUML chart styling. A style-only document has no numeric
// measurements. Its legend draws the actual symbols and axis styling.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Style<'a> {
    pub fill: Option<&'a str>,
    pub stroke: Option<&'a str>,
    pub thickness: Option<f64>,
    pub font: Option<&'a str>,
    pub size: Option<f64>,
    pub text: Option<&'a str>,
    pub bar_width: Option<f64>,
    pub marker: Option<&'a str>,
    pub shape: Option<&'a str>,
    pub diameter: Option<f64>,
    pub padding: Option<f64>,
    pub margin: Option<f64>,
}
impl Style<'_> {
    pub fn font_group(&self, c: &mut Chart) {
        c.svg.push_str("<g");
        if let Some(color) = self.text {
            write!(c.svg, r#" fill="{color}""#).unwrap();
        }
        if let Some(size) = self.size {
            write!(c.svg, r#" font-size="{size}""#).unwrap();
        }
        if let Some(name) = self.font {
            write!(c.svg, r#" font-family="{name}""#).unwrap();
        }
        c.svg.push('>');
    }
    pub fn mark(&self, c: &mut Chart, x: f64, y: f64, paint: &str) {
        let r = self.diameter.unwrap_or(8.) / 2.;
        match self.shape {
            Some("square") => write!(
                c.svg,
                r#"<rect x="{}" y="{}" width="{}" height="{}" fill="{paint}"/>"#,
                x - r,
                y - r,
                2. * r,
                2. * r
            )
            .unwrap(),
            Some("triangle") => write!(
                c.svg,
                r#"<polygon points="{x},{} {},{} {},{}" fill="{paint}"/>"#,
                y - r,
                x - r,
                y + r,
                x + r,
                y + r
            )
            .unwrap(),
            _ => c.dot(x, y, r, paint),
        }
    }
    pub fn line(&self, c: &mut Chart, x: f64, y: f64, u: f64, v: f64, default: &str) {
        let stroke = self.stroke.unwrap_or(default);
        let size = self.thickness.unwrap_or(1.8);
        write!(c.svg,r#"<path d="M{x:.2} {y:.2}L{u:.2} {v:.2}" stroke="{stroke}" stroke-width="{size}" fill="none"/>"#).unwrap();
    }
}

pub(super) type Styles<'a> = BTreeMap<&'a str, Style<'a>>;
pub(super) fn parse<'a>(c: &mut Chart, rows: &[&'a str]) -> Result<Styles<'a>, String> {
    let mut groups = vec![];
    let mut styles = Styles::new();
    for &row in rows {
        if let Some(name) = row.strip_suffix('{') {
            let name = name.trim();
            if !matches!(
                name,
                "chartDiagram" | "bar" | "line" | "scatter" | "axis" | "grid" | "legend"
            ) && !name.starts_with('.')
            {
                c.skip(name)
            }
            if name.is_empty() || groups.len() > 8 || name.len() > 100 {
                return Err(BAD.into());
            }
            groups.push(name);
            continue;
        }
        if row == "}" {
            groups.pop().ok_or(BAD)?;
            continue;
        }
        let &group = groups.last().ok_or(BAD)?;
        let style = styles.entry(group).or_default();
        let (key, v) = pair(row);
        let bounded = |min: f64, max: f64| {
            number(v)
                .ok()
                .filter(|n| (min..=max).contains(n))
                .ok_or(BAD)
        };
        match key.to_ascii_lowercase().as_str() {
            "backgroundcolor" => style.fill = Some(ink(v).ok_or(BAD)?),
            "fontcolor" => style.text = Some(ink(v).ok_or(BAD)?),
            "fontsize" => style.size = Some(bounded(1., 100.)?),
            "fontname"
                if !v.is_empty()
                    && v.len() < 80
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" -_".contains(&b)) =>
            {
                style.font = Some(v)
            }
            "linecolor" => style.stroke = Some(ink(v).ok_or(BAD)?),
            "linethickness" => style.thickness = Some(bounded(0., 40.)?),
            "barwidth" => style.bar_width = Some(bounded(0.01, 1.)?),
            "markercolor" => style.marker = Some(ink(v).ok_or(BAD)?),
            "markersize" => style.diameter = Some(bounded(1., 64.)?),
            "markershape" if matches!(v, "circle" | "triangle" | "square") => style.shape = Some(v),
            "padding" => style.padding = Some(bounded(0., 100.)?),
            "margin" => style.margin = Some(bounded(0., 100.)?),
            _ => c.skip(key),
        }
    }
    if !groups.is_empty() {
        return Err(BAD.into());
    }
    Ok(styles)
}

pub(super) fn legend(mut c: Chart, styles: &Styles<'_>) -> Render {
    let default = Style::default();
    let root = styles.get("chartDiagram").unwrap_or(&default);
    let legend = styles.get("legend").unwrap_or(&default);
    let axis = styles.get("axis").unwrap_or(&default);
    let grid = styles.get("grid").unwrap_or(&default);
    let padding = legend.padding.unwrap_or(10.);
    let margin = legend.margin.unwrap_or(8.);
    let row_height = legend.size.unwrap_or(14.).max(32.) + 26.;
    let rows = styles
        .iter()
        .filter(|(k, _)| !matches!(**k, "chartDiagram" | "legend" | "grid" | "axis"));
    let x = 50. + margin + padding;
    let top = 66. + margin + padding;
    let bottom = top + row_height * rows.clone().count().max(1) as f64;
    let width = 680. + 2. * x;
    let height = bottom + padding + margin + 70.;
    c.rect(0., 0., width, height, root.fill.unwrap_or("white"));
    root.font_group(&mut c);
    c.text(width / 2., 38., "차트 스타일 · 데이터 계열 없음");
    c.rect(
        x - padding,
        top - padding,
        680. + padding * 2.,
        bottom - top + padding * 2.,
        legend.fill.unwrap_or("#f7f9fb"),
    );
    axis.line(&mut c, x, top, x, bottom, INK);
    axis.line(&mut c, x, bottom, x + 680., bottom, INK);
    axis.font_group(&mut c);
    c.text(width / 2., bottom + padding + 33., "표시 형식");
    c.svg.push_str("</g>");
    legend.font_group(&mut c);
    for (i, (name, s)) in rows.enumerate() {
        let y = top + (i as f64 + 0.5) * row_height;
        grid.line(
            &mut c,
            x,
            y - row_height / 2.,
            x + 680.,
            y - row_height / 2.,
            GRID,
        );
        c.text(x + 100., y + 4., name);
        let paint = match *name {
            "bar" => {
                let width = 130. * s.bar_width.unwrap_or(0.72);
                let fill = s.fill.unwrap_or(color(0));
                write!(c.svg,r#"<rect x="{}" y="{}" width="{width}" height="26" fill="{fill}" stroke="{}" stroke-width="{}"/>"#,x+310.-width/2.,y-13.,s.stroke.unwrap_or("none"),s.thickness.unwrap_or(1.)).unwrap();
                fill
            }
            "line" => {
                s.line(&mut c, x + 245., y, x + 375., y, color(1));
                s.stroke.unwrap_or(color(1))
            }
            _ => {
                let paint = s.marker.unwrap_or(color(2));
                s.mark(&mut c, x + 310., y, paint);
                paint
            }
        };
        c.text(x + 527., y + 4., paint);
    }
    c.svg.push_str("</g></g>");
    c.finish(width, height)
}
