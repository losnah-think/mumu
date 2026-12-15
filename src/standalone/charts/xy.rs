use super::*;

struct Series<'a> {
    kind: &'a str,
    name: &'a str,
    paint: &'a str,
    style: &'a xy_style::Style<'a>,
    labels: bool,
    secondary: bool,
    values: Vec<(Option<f64>, f64, &'a str)>,
}
fn array(s: &str) -> Result<(&str, &str, &str), String> {
    let (prefix, body) = s.split_once('[').ok_or(BAD)?;
    let (data, tail) = body.split_once(']').ok_or(BAD)?;
    Ok((unquote(prefix), data.trim(), tail.trim()))
}
pub(super) fn draw(
    mut c: Chart,
    lines: Vec<&str>,
    mut horizontal: bool,
    styles: &xy_style::Styles<'_>,
) -> Render {
    let fallback = xy_style::Style::default();
    let style = |group: &str| styles.get(group).unwrap_or(&fallback);
    let mut labels = vec![];
    let (mut domain, mut range) = (None, None);
    let (mut xtitle, mut ytitle) = ("", "");
    let mut series = vec![];
    let mut stacked = false;
    let (mut x_spacing, mut y_spacing) = (None, None);
    let (mut x_grid, mut label_right, mut label_top) = (false, false, false);
    let mut custom_ticks = vec![];
    let mut annotations = vec![];
    let mut secondary_axis = None;
    let palette = std::mem::take(&mut c.palette);
    for line in lines {
        let (k, v) = pair(line);
        match k {
            "orientation" if v == "horizontal" => horizontal = true,
            "stackMode" if matches!(v, "stacked" | "grouped") => stacked = v == "stacked",
            "legend" if v == "right" => (),
            "annotation" => {
                let (label, position) = v.split_once(" at (").ok_or(BAD)?;
                let (point, tail) = position.split_once(')').ok_or(BAD)?;
                let (key, y) = point.split_once(',').ok_or(BAD)?;
                if !matches!(tail.trim(), "" | "<<arrow>>") {
                    c.skip(tail)
                }
                annotations.push((
                    unquote(label),
                    unquote(key),
                    number(y)?,
                    tail.contains("arrow"),
                ))
            }
            "h-axis" | "v-axis" | "x-axis" | "y-axis" | "v2-axis" => {
                let category =
                    matches!(k, "x-axis") || k == if horizontal { "v-axis" } else { "h-axis" };
                if v.contains('[') && !v.contains("-->") {
                    let (name, body, tail) = array(v)?;
                    match tail {
                        "grid" => x_grid = true,
                        "label-right" => label_right = true,
                        "" => (),
                        _ => {
                            if let Some(step) = tail.strip_prefix("spacing ") {
                                x_spacing = Some(number(step)?)
                            } else {
                                c.skip(tail)
                            }
                        }
                    }
                    xtitle = name;
                    labels = body.split(',').map(unquote).collect();
                } else {
                    let (name, rest) = if let Some(v) = v.strip_prefix('"') {
                        v.split_once('"').ok_or(BAD)?
                    } else {
                        ("", v)
                    };
                    if category {
                        xtitle = name
                    } else if k != "v2-axis" {
                        ytitle = name
                    }
                    if !rest.trim().is_empty() {
                        let (a, b) = rest.split_once("-->").ok_or(BAD)?;
                        let (b, options) = pair(b.trim());
                        let mut options = options;
                        while !options.is_empty() {
                            let (option, tail) = pair(options);
                            options = tail;
                            match option {
                                "spacing" => {
                                    let (v, rest) = pair(tail);
                                    let amount = number(v)?;
                                    if amount <= 0. {
                                        return Err(BAD.into());
                                    }
                                    if category {
                                        x_spacing = Some(amount)
                                    } else {
                                        y_spacing = Some(amount)
                                    }
                                    options = rest;
                                }
                                "grid" => {
                                    if category {
                                        x_grid = true
                                    }
                                }
                                "label-right" => label_right = true,
                                "label-top" => label_top = true,
                                "ticks" => {
                                    for entry in array(tail)?.1.split(',') {
                                        let (n, caption) = entry.split_once(':').ok_or(BAD)?;
                                        custom_ticks
                                            .push((number(n)?, unquote(caption).to_string()));
                                    }
                                    break;
                                }
                                _ => c.skip(option),
                            }
                        }
                        let span = (number(a)?, number(b)?);
                        if span.1 <= span.0 {
                            return Err(BAD.into());
                        }
                        if k == "v2-axis" {
                            secondary_axis = Some((name, span))
                        } else if category {
                            domain = Some(span)
                        } else {
                            range = Some(span)
                        }
                    }
                }
            }
            "bar" | "line" | "scatter" | "area" => {
                let (mut name, data, tail) = array(v)?;
                let mut appearance = style(k);
                if let Some((tag, actual)) = name.split_once(">>") {
                    if let Some(applied) =
                        styles.get(format!(".{}", tag.trim_start_matches("<<")).as_str())
                    {
                        appearance = applied;
                    } else {
                        c.skip("stereotype");
                    }
                    name = unquote(actual)
                }
                let mut paint = palette
                    .get(series.len())
                    .map(String::as_str)
                    .unwrap_or_else(|| color(series.len()));
                paint = match k {
                    "bar" => appearance.fill,
                    "scatter" => appearance.marker,
                    _ => appearance.stroke,
                }
                .unwrap_or(paint);
                let mut secondary = false;
                let mut show = false;
                for option in tail.split_whitespace() {
                    match option {
                        "labels" => show = true,
                        "v2" => secondary = true,
                        s if ink(s).is_some() => paint = ink(s).unwrap(),
                        _ => c.skip(option),
                    }
                }
                let mut values = vec![];
                if data.starts_with('(') {
                    for p in data.split(')').filter(|s| !s.trim().is_empty()) {
                        let p = p
                            .trim()
                            .trim_start_matches(',')
                            .trim()
                            .strip_prefix('(')
                            .ok_or(BAD)?;
                        let (x, y) = p.split_once(',').ok_or(BAD)?;
                        values.push((Some(number(x)?), number(y)?, ""));
                    }
                } else {
                    for point in data.split(',') {
                        let (n, label) = pair(point.trim());
                        values.push((None, number(n)?, unquote(label)));
                    }
                }
                if values.is_empty() {
                    return Err(BAD.into());
                }
                series.push(Series {
                    kind: k,
                    style: appearance,
                    name,
                    paint,
                    labels: show || c.data_labels,
                    secondary,
                    values,
                })
            }
            _ => c.skip(k),
        }
    }
    let n = series.iter().map(|s| s.values.len()).max().ok_or(BAD)?;
    if !labels.is_empty() && n != labels.len() {
        return Err(BAD.into());
    }
    let (mut lo, mut hi) = (0_f64, 0_f64);
    let (mut xmin, mut xmax) = (f64::MAX, f64::MIN);
    let mut sums = vec![0.; n];
    for s in &series {
        for (i, &(x, y, _)) in s.values.iter().enumerate() {
            if let Some(x) = x {
                xmin = xmin.min(x);
                xmax = xmax.max(x)
            }
            let value = if stacked && s.kind == "bar" {
                sums[i] += y;
                sums[i]
            } else {
                y
            };
            lo = lo.min(value);
            hi = hi.max(value)
        }
    }
    if hi <= lo {
        hi = lo + 1.
    }
    if xmin < xmax && domain.is_none() {
        domain = Some((xmin, xmax))
    }
    let (lo, hi) = range.unwrap_or((lo, hi));
    let size = (n as f64 * 52.).max(580.);
    let step = size / n as f64;
    let (x0, w, h) = if horizontal {
        (185., 520., size)
    } else {
        (110., size, 356.)
    };
    let y0 = 90.;
    let point = |at: f64, y: f64| {
        let ratio = ((y - lo) / (hi - lo)).clamp(0., 1.);
        if horizontal {
            (x0 + w * ratio, y0 + at)
        } else {
            (x0 + at, y0 + h * (1. - ratio))
        }
    };
    let label = |n: f64| {
        format!("{n:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    };
    let root = style("chartDiagram");
    let axis = style("axis");
    let grid = style("grid");
    if let Some(bg) = root.fill {
        write!(c.svg, r#"<rect width="100%" height="100%" fill="{bg}"/>"#).unwrap();
    }
    if !styles.is_empty() {
        root.font_group(&mut c);
        axis.font_group(&mut c);
    }
    c.text(if label_top { x0 } else { x0 + 64. }, 60., ytitle);
    c.text(
        if label_right { x0 + w } else { x0 + w / 2. },
        y0 + h + 58.,
        xtitle,
    );
    let ticks = |a: f64, b: f64, spacing: Option<f64>| -> Result<Vec<f64>, String> {
        let step = spacing.unwrap_or((b - a) / 5.);
        if step <= 0. || (b - a) / step > 2048. {
            return Err("축의 눈금 간격을 확인하세요.".into());
        }
        let count = (((b - a) / step) + 1e-10).floor() as usize;
        Ok((0..=count).map(|i| a + step * i as f64).collect())
    };
    if custom_ticks.is_empty() {
        custom_ticks = ticks(lo, hi, y_spacing)?
            .into_iter()
            .map(|t| (t, label(t)))
            .collect()
    }
    for (value, text) in custom_ticks {
        let (x, y) = point(0., value);
        let (a, b) = point(size, value);
        grid.line(&mut c, x, y, a, b, GRID);
        if horizontal {
            c.text(x, b + 24., &text)
        } else {
            c.text(x - 46., y + 4., &text)
        }
    }
    if let Some((name, (min, max))) = secondary_axis {
        c.text(x0 + w, 60., name);
        for value in ticks(min, max, None)? {
            c.text(
                x0 + w + 32.,
                y0 + h * (1. - (value - min) / (max - min)) + 4.,
                &label(value),
            )
        }
    }
    if let Some((min, max)) = domain {
        for value in ticks(min, max, x_spacing)? {
            let x = x0 + (value - min) / (max - min) * w;
            if x_grid {
                grid.line(&mut c, x, y0, x, y0 + h, GRID)
            }
            c.text(x, y0 + h + 24., &label(value));
        }
    } else {
        let stride = x_spacing.unwrap_or(1.);
        if stride < 1. || stride.fract() != 0. {
            return Err(BAD.into());
        }
        for i in (0..n).step_by(stride as usize) {
            let at = (i as f64 + 0.5) * step;
            if x_grid {
                let (x, y) = point(at, lo);
                let (a, b) = point(at, hi);
                grid.line(&mut c, x, y, a, b, GRID)
            }
            let default_label = (i + 1).to_string();
            let text = labels.get(i).copied().unwrap_or(&default_label);
            if horizontal {
                c.text(x0 / 2., y0 + at + 4., text)
            } else {
                c.text(x0 + at, y0 + h + 24., text)
            }
        }
    }
    if !styles.is_empty() {
        c.svg.push_str("</g>");
        if styles.contains_key("axis") {
            axis.line(&mut c, x0, y0, x0, y0 + h, INK);
            axis.line(&mut c, x0, y0 + h, x0 + w, y0 + h, INK);
        }
    }
    let bars = if stacked {
        1
    } else {
        series.iter().filter(|s| s.kind == "bar").count().max(1)
    };
    let proportion = style("bar").bar_width.unwrap_or(0.72);
    let breadth = step * proportion / bars as f64;
    let mut bar = 0;
    sums.fill(0.);
    let legend_offset = if secondary_axis.is_some() { 58. } else { 0. };
    let key = style("legend");
    let pad = key.padding.unwrap_or(0.);
    let gap = key.margin.unwrap_or(0.);
    let legend = series.iter().map(|s| width(s.name)).fold(0., f64::max);
    if let Some(bg) = key.fill {
        c.rect(
            x0 + w + legend_offset + 24. + gap,
            y0 - 16.,
            legend + 32. + pad * 2.,
            series.len() as f64 * 24. + pad * 2.,
            bg,
        );
    }
    for (j, s) in series.iter().enumerate() {
        let paint = s.paint;
        if !s.name.is_empty() {
            let y = y0 + 24. * j as f64 + pad;
            let x = x0 + w + legend_offset + pad + gap;
            if s.kind == "scatter" && s.style.shape.is_some() {
                s.style.mark(&mut c, x + 35., y - 4., paint)
            } else {
                c.rect(x + 30., y - 10., 11., 11., paint);
            }
            if !styles.is_empty() {
                key.font_group(&mut c);
            }
            c.text(x + 50. + width(s.name) / 2., y, s.name);
            if !styles.is_empty() {
                c.svg.push_str("</g>");
            }
        }
        let mut path = String::new();
        let mut start = (0., 0.);
        let mut end = (0., 0.);
        for (i, &(pos, value, text)) in s.values.iter().enumerate() {
            let at = if let (Some(x), Some((min, max))) = (pos, domain) {
                size * ((x - min) / (max - min)).clamp(0., 1.)
            } else {
                (i as f64 + 0.5) * step
            };
            let original = value;
            let value = if s.secondary {
                let (_, (a, b)) = secondary_axis.ok_or(BAD)?;
                lo + (value - a) / (b - a) * (hi - lo)
            } else {
                value
            };
            let (x, y) = if s.kind == "bar" {
                let slot = at - step * proportion / 2. + (bar as f64 + 0.5) * breadth;
                let (a, b) = point(slot, sums[i]);
                let (x, y) = point(slot, sums[i] + value);
                if stacked {
                    sums[i] += value
                }
                if let Some(stroke) = s.style.stroke {
                    write!(
                        c.svg,
                        r#"<g stroke="{stroke}" stroke-width="{}">"#,
                        s.style.thickness.unwrap_or(1.)
                    )
                    .unwrap();
                }
                if horizontal {
                    c.rect(x.min(a), y - breadth / 2., (x - a).abs(), breadth, paint)
                } else {
                    c.rect(x - breadth / 2., y.min(b), breadth, (b - y).abs(), paint)
                }
                if s.style.stroke.is_some() {
                    c.svg.push_str("</g>");
                }
                (x, y)
            } else {
                let (x, y) = point(at, value);
                s.style.mark(&mut c, x, y, paint);
                if i == 0 {
                    start = point(at, 0.)
                }
                end = point(at, 0.);
                write!(path, "{x:.2},{y:.2} ").unwrap();
                (x, y)
            };
            if !text.is_empty() {
                c.text(x, y - 10., text)
            } else if s.labels {
                let inside = s.kind == "bar" && c.data_labels && !c.outside_bar && !horizontal;
                if inside {
                    c.svg.push_str("<g fill=\"white\">")
                }
                c.text(x, if inside { y + 17. } else { y - 10. }, &label(original));
                if inside {
                    c.svg.push_str("</g>")
                }
            }
        }
        match s.kind{
            "bar" if !stacked=>bar+=1,
            "area"=>write!(c.svg,r#"<polygon points="{},{} {path}{},{}" fill="{paint}" fill-opacity=".28" stroke="{paint}"/>"#,start.0,start.1,end.0,end.1).unwrap(),
            "line"=>write!(c.svg,r#"<polyline points="{path}" fill="none" stroke="{paint}" stroke-width="{}"/>"#,s.style.thickness.unwrap_or(2.5)).unwrap(),
            _=>()
        }
    }
    for (caption, key, value, arrow) in annotations {
        let at = if let Some(i) = labels.iter().position(|v| v == &key) {
            (i as f64 + 0.5) * step
        } else if let Some((min, max)) = domain {
            (number(key)? - min) / (max - min) * size
        } else {
            return Err(BAD.into());
        };
        let (x, y) = point(at, value);
        c.line(x, y, x, y - 28., INK);
        if arrow {
            c.line(x, y, x - 4., y - 8., INK);
            c.line(x, y, x + 4., y - 8., INK)
        }
        c.text(x, y - 34., caption)
    }
    if !styles.is_empty() {
        c.svg.push_str("</g>");
    }
    c.finish(
        x0 + w + legend + legend_offset + 86. + pad * 2. + gap,
        y0 + h.max(series.len() as f64 * 24. + pad * 2.) + 82.,
    )
}
