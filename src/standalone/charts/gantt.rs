// Dates use an integer Gregorian day index. Tasks span [start,end).
use super::*;
mod calendar;
use calendar::Plan;
use std::collections::HashMap;

#[derive(Default)]
struct Task<'a> {
    label: &'a str,
    id: &'a str,
    effort: f64,
    border: &'a str,
    resources: Vec<(&'a str, f64)>,
    notes: Vec<&'a str>,
    hidden: bool,
    vertical: bool,
    section: &'a str,
    start: f64,
    end: f64,
    mark: bool,
    percent: f64,
    color: &'a str,
    after: Vec<usize>,
    same_row: Option<usize>,
    explicit_percent: bool,
    links: HashMap<usize, (&'a str, &'a str)>,
}

fn date(s: &str) -> Option<f64> {
    crate::parser::day_index(s).map(f64::from)
}

fn moment(s: &str, zero: f64) -> Option<f64> {
    let s = s
        .trim()
        .trim_start_matches("the ")
        .trim_start_matches("at ");
    if let Some(n) = s.strip_prefix("D+") {
        return Some(zero + number(n).ok()?);
    }
    if let Some((h, m)) = s.split_once(':') {
        let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
        return (h < 24 && m < 60).then_some((h * 60 + m) as f64 / 1440.);
    }
    if let Some(delta) = s.strip_suffix(" after start") {
        return Some(zero + duration(delta)?);
    }
    if let [ordinal, "of", month, year] = s.split_whitespace().collect::<Vec<_>>().as_slice() {
        let day = ordinal.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        let month = [
            "january",
            "february",
            "march",
            "april",
            "may",
            "june",
            "july",
            "august",
            "september",
            "october",
            "november",
            "december",
        ]
        .iter()
        .position(|m| m.eq_ignore_ascii_case(month))?
            + 1;
        return date(&format!("{year}-{month}-{day}"));
    }
    date(s).or_else(|| number(s).ok())
}
fn duration(s: &str) -> Option<f64> {
    let index = s.find(|ch: char| !ch.is_ascii_digit() && ch != '.')?;
    let n = number(&s[..index]).ok()?;
    let multiplier = match s[index..].trim() {
        "weeks" | "week" | "w" => 7.,
        "days" | "day" | "d" => 1.,
        "hours" | "hour" | "h" => 1. / 24.,
        "minutes" | "minute" | "m" => 1. / 1440.,
        "seconds" | "second" | "s" => 1. / 86400.,
        _ => return None,
    };
    Some(n * multiplier)
}
fn bracket(s: &str) -> Option<(&str, &str)> {
    s.trim_start()
        .strip_prefix('[')?
        .split_once(']')
        .map(|(key, body)| (key, body.trim()))
}
fn reference(
    s: &str,
    tasks: &[Task],
    ids: &HashMap<&str, usize>,
    plan: &Plan,
) -> Option<(f64, Option<usize>)> {
    let s = s.trim_start_matches("on ").trim_start_matches("at ");
    let (duration_text, reference, sign) = if let Some((n, rest)) = s.split_once(" after ") {
        (n, rest, 1.)
    } else if let Some((n, rest)) = s.split_once(" before ") {
        (n, rest, -1.)
    } else {
        ("", s, 1.)
    };
    let (base, idx) = if let Some((key, side)) = bracket(reference) {
        let idx = *ids.get(key)?;
        let t = &tasks[idx];
        let base = if side.ends_with("start") {
            t.start
        } else if side.ends_with("end") || side.is_empty() {
            t.end
        } else {
            return None;
        };
        (base, Some(idx))
    } else if reference == "start" {
        (plan.base, None)
    } else {
        return moment(s, plan.base).map(|t| (t, None));
    };
    if duration_text.is_empty() {
        return Some((base, idx));
    }
    let work = duration_text.contains("working ");
    let days = duration_text
        .replace("working ", "")
        .split(" and ")
        .map(duration)
        .sum::<Option<f64>>()?;
    if work && sign > 0. {
        let mut task = Task::default();
        plan.schedule(&mut task, base, days).ok()?;
        Some((task.end, idx))
    } else {
        Some((base + days * sign, idx))
    }
}

fn plant<'a>(
    c: &mut Chart,
    lines: &[&'a str],
    plan: &mut Plan<'a>,
) -> Result<Vec<Task<'a>>, String> {
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut tasks: Vec<Task> = vec![];
    let mut section = "";
    let mut scheduled = false;
    let mut notes = false;
    let mut target = None;
    for &line in lines {
        if notes {
            if line == "end note" {
                notes = false
            } else if let Some(idx) = target {
                let t: &mut Task = &mut tasks[idx];
                t.notes.push(line)
            }
            continue;
        }
        if line == "note bottom" && target.is_some() {
            notes = true;
            continue;
        }
        if line.starts_with("--") {
            section = line.trim_matches('-').trim();
            continue;
        }
        let sequential = line.starts_with("then ") || line.starts_with("Then ");
        let Some((name, mut spec)) = bracket(if sequential { &line[5..] } else { line }) else {
            c.skip(line);
            continue;
        };
        if name.is_empty() {
            return Err(BAD.into());
        }
        let mut id = name;
        if let Some(alias) = spec.strip_prefix("as ") {
            (id, spec) = bracket(alias).ok_or(BAD)?
        }
        let mut resources = vec![];
        if let Some(tail) = spec.strip_prefix("on ") {
            spec = tail.trim_start();
            while let Some(tail) = spec.strip_prefix('{') {
                let (assignment, rest) = tail.split_once('}').ok_or(BAD)?;
                let (key, load) = assignment.split_once(':').unwrap_or((assignment, "100%"));
                let rate = number(load.strip_suffix('%').ok_or(BAD)?)? / 100.;
                if key.is_empty() || rate <= 0. || rate > 1. {
                    return Err(BAD.into());
                }
                resources.push((key, rate));
                spec = rest.trim_start();
            }
        }
        let idx = if let Some(&idx) = ids.get(id) {
            idx
        } else {
            let start = if sequential {
                tasks.last().map_or(plan.base, |t| t.end)
            } else {
                plan.base
            };
            let idx = tasks.len();
            let mut task = Task {
                id,
                label: name,
                section,
                effort: 1.,
                color: color(1),
                resources,
                ..Task::default()
            };
            plan.schedule(&mut task, start, 1.)?;
            tasks.push(task);
            ids.insert(id, idx);
            idx
        };
        target = Some(idx);
        let (arrow, link) =
            if let Some((link, tail)) = spec.strip_prefix("-[").and_then(|s| s.split_once("]->")) {
                (Some(tail), link)
            } else {
                (spec.strip_prefix("->"), "")
            };
        if let Some(arrow) = arrow {
            let (name, rest) = bracket(arrow).ok_or(BAD)?;
            if !rest.is_empty() {
                c.skip(rest)
            }
            let to = if let Some(&to) = ids.get(name) {
                to
            } else {
                let to = tasks.len();
                ids.insert(name, to);
                tasks.push(Task {
                    id: name,
                    label: name,
                    section,
                    effort: 1.,
                    color: color(1),
                    ..Task::default()
                });
                to
            };
            if idx == to {
                return Err(BAD.into());
            }
            let start = if tasks[to].after.is_empty() {
                tasks[idx].end
            } else {
                tasks[to].start.max(tasks[idx].end)
            };
            let work = tasks[to].effort;
            plan.schedule(&mut tasks[to], start, work)?;
            tasks[to].after.push(idx);
            if !link.is_empty() {
                if let Some(paint) = ink(link) {
                    tasks[to].links.insert(idx, (paint, ""));
                } else if matches!(link, "dotted" | "dashed" | "bold") {
                    tasks[to].links.insert(idx, ("", link));
                } else {
                    c.skip("link")
                }
            }
            scheduled = true;
            continue;
        }
        let mut more = false;
        loop {
            // Compound lead times use "1 week and 2 days after ...".
            let from = if spec.starts_with("starts ") {
                spec.find(" after ").unwrap_or(0)
            } else {
                0
            };
            let (clause, next) = if let Some(i) = spec[from..].find(" and ") {
                (&spec[..from + i], &spec[from + i + 5..])
            } else {
                (spec, "")
            };
            let (verb, rest) = pair(clause);
            let start = tasks[idx].start;
            let effort = tasks[idx].effort;
            match verb {
                "requires" | "lasts" => {
                    let n = if matches!(pair(rest).1, "month" | "months") {
                        c.unsupported
                            .push("월 단위 기간은 한 달을 30일로 환산합니다.".into());
                        number(pair(rest).0)? * 30.
                    } else {
                        duration(rest).ok_or(BAD)?
                    };
                    tasks[idx].effort = n;
                    plan.schedule(&mut tasks[idx], start, n)?;
                    more = true;
                    scheduled = true;
                }
                "starts" | "ends" | "happens" => {
                    let (rest, link) = rest.split_once(" with ").unwrap_or((rest, ""));
                    if let Some((date, dependency)) = reference(rest, &tasks, &ids, plan) {
                        if let Some(dep) = dependency {
                            tasks[idx].after.push(dep);
                            if !link.is_empty() {
                                let (color, style) = pair(link.trim_end_matches(" link"));
                                if let Some(paint) = ink(color)
                                    && matches!(style, "dotted" | "dashed" | "bold" | "")
                                {
                                    tasks[idx].links.insert(dep, (paint, style));
                                } else {
                                    c.skip("link")
                                }
                            }
                        } else if !link.is_empty() {
                            c.skip("link")
                        }
                        let task = &mut tasks[idx];
                        scheduled = true;
                        match verb {
                            "ends" => {
                                task.end = if dependency.is_some() {
                                    date
                                } else {
                                    date + 1.
                                };
                                if task.start == plan.base && effort != 1. {
                                    task.start = task.end - effort
                                }
                                task.effort = task.end - task.start;
                            }
                            "happens" => {
                                task.start = date;
                                task.end = date;
                                task.mark = true;
                                task.effort = 0.
                            }
                            _ => plan.schedule(task, date, effort)?,
                        }
                    } else {
                        c.skip(clause)
                    }
                }
                "occurs" if rest.starts_with("from ") => {
                    let (a, b) = rest[5..].split_once(" to ").ok_or(BAD)?;
                    let from = reference(a, &tasks, &ids, plan).ok_or(BAD)?.0;
                    let to = reference(b, &tasks, &ids, plan).ok_or(BAD)?.0;
                    tasks[idx].start = from;
                    tasks[idx].end = to;
                    tasks[idx].effort = to - from;
                    scheduled = true
                }
                "displays" if rest.starts_with("on same row as ") => {
                    if let Some((key, "")) = bracket(&rest[15..])
                        && let Some(&row) = ids.get(key)
                        && row < idx
                    {
                        tasks[idx].same_row = Some(row)
                    } else {
                        c.skip("displays")
                    }
                }
                "is" if rest == "deleted" => tasks[idx].hidden = true,
                "is" if rest.contains('%') => {
                    let value = number(rest.split_once('%').ok_or(BAD)?.0)?;
                    if !(0.0..=100.0).contains(&value) {
                        return Err(BAD.into());
                    }
                    tasks[idx].percent = value / 100.;
                    tasks[idx].explicit_percent = true;
                }
                "is" if rest.starts_with("colored in ") => {
                    let paint = &rest[11..];
                    let (bg, border) = paint.split_once('/').unwrap_or((paint, paint));
                    if let (Some(bg), Some(border)) = (ink(bg), ink(border)) {
                        tasks[idx].color = bg;
                        tasks[idx].border = border
                    } else {
                        c.skip("colored")
                    }
                }
                _ if more && duration(clause).is_some() => {
                    let n = effort + duration(clause).unwrap();
                    tasks[idx].effort = n;
                    plan.schedule(&mut tasks[idx], start, n)?
                }
                _ => c.skip(clause),
            }
            if next.is_empty() {
                break;
            }
            spec = next;
        }
    }
    if !scheduled || notes {
        return Err("일정의 기간 또는 주석의 끝을 확인하세요.".into());
    }
    for spec in &plan.separators {
        if let Some((t, _)) = reference(spec, &tasks, &ids, plan) {
            plan.bands.push((t, t, INK))
        } else {
            c.skip("Separator")
        }
    }
    Ok(tasks)
}
fn mermaid<'a>(c: &mut Chart, lines: &[&'a str], plan: &Plan) -> Result<Vec<Task<'a>>, String> {
    let mut tasks: Vec<Task> = vec![];
    let mut ids: HashMap<&str, usize> = HashMap::new();
    // A milestone referenced by "until" may be declared later in the file.
    let mut starts = HashMap::new();
    for &row in lines {
        if let Some((_, body)) = row.split_once(':') {
            let mut fields = body.split(',').rev().map(str::trim);
            let _ = fields.next();
            if let (Some(start), Some(id)) = (fields.next(), fields.next())
                && let Some(time) = moment(start, 0.)
            {
                starts.insert(id, time);
            }
        }
    }
    let mut section = "";
    for &s in lines {
        let s = s.split_once("%%").map_or(s, |(s, _)| s.trim_end());
        let (key, value) = pair(s);
        match key {
            "section" => {
                section = value;
                continue;
            }
            "dateFormat" if matches!(value, "YYYY-MM-DD" | "HH:mm" | "X" | "YYYY") => continue,
            "dateFormat" | "axisFormat" | "tickInterval" | "weekday" | "excludes" | "includes"
            | "weekend" | "todayMarker" | "click" | "inclusiveEndDates" | "topAxis" | "title" => {
                c.skip(key);
                continue;
            }
            _ => (),
        }
        let (name, desc) = s.split_once(':').ok_or(BAD)?;
        let mut task = Task {
            label: name.trim(),
            section,
            color: color(1),
            ..Task::default()
        };
        let mut fields = vec![];
        for f in desc.split(',').map(str::trim) {
            match f {
                "done" => task.color = color(0),
                "crit" => task.color = color(4),
                "active" => task.color = color(2),
                "milestone" => task.mark = true,
                "vert" => {
                    task.vertical = true;
                }
                _ => fields.push(f),
            }
        }
        if name.trim().is_empty() || fields.is_empty() || fields.len() > 3 {
            return Err(BAD.into());
        }
        let last = fields.pop().ok_or(BAD)?;
        let mut start = tasks.last().map_or(0., |t| t.end);
        if let Some(&first) = fields.last() {
            if let Some(deps) = first.strip_prefix("after ") {
                start = f64::NEG_INFINITY;
                for dep in deps.split_whitespace() {
                    let prior = *ids.get(dep).ok_or("선행 작업의 식별자를 확인하세요.")?;
                    start = start.max(tasks[prior].end);
                    task.after.push(prior);
                }
                if !start.is_finite() {
                    return Err(BAD.into());
                }
                fields.pop();
            } else if let Some(t) = moment(first, 0.) {
                start = t;
                fields.pop();
            }
        }
        if fields.len() > 1 {
            return Err(BAD.into());
        }
        if let Some(id) = fields.first()
            && ids.insert(id, tasks.len()).is_some()
        {
            return Err("작업 식별자가 중복됩니다.".into());
        }
        task.start = start;
        task.end = if let Some(n) = duration(last) {
            plan.schedule(&mut task, start, n)?;
            task.end
        } else if let Some(deps) = last.strip_prefix("until ") {
            let mut stop = f64::INFINITY;
            for id in deps.split_whitespace() {
                let t = ids
                    .get(id)
                    .and_then(|&i| tasks.get(i))
                    .map(|task| task.start)
                    .or_else(|| starts.get(id).copied())
                    .ok_or(BAD)?;
                stop = stop.min(t)
            }
            if !stop.is_finite() {
                return Err(BAD.into());
            }
            stop
        } else {
            moment(last, 0.).ok_or(BAD)? + if plan.inclusive { 1. } else { 0. }
        };
        tasks.push(task)
    }
    Ok(tasks)
}
pub(super) fn draw(mut c: Chart, mut lines: Vec<&str>, is_plant: bool) -> Render {
    let mut plan = Plan::read(&mut c, &mut lines, is_plant)?;
    let tasks = if is_plant {
        plant(&mut c, &lines, &mut plan)?
    } else {
        mermaid(&mut c, &lines, &plan)?
    };
    // Axis-only Mermaid snippets define a scale, not task dates. Use relative
    // ticks and an explicit empty state rather than inventing dates or bars.
    if tasks.is_empty()
        && !is_plant
        && let Some((step, interval)) = plan.interval
    {
        if c.title.is_empty() {
            c.title = "간트 시간 축".into();
        }
        c.text(380., 62., interval);
        c.line(60., 105., 700., 105., INK);
        for i in 0..=4 {
            let x = 60. + 160. * i as f64;
            c.line(x, 96., x, 116., INK);
            let label = if interval.ends_with("week") || interval.ends_with("weeks") {
                let day = plan.week_start.map_or("sunday", |(_, day)| day);
                format!("{day} +{}w", i as f64 * step / 7.)
            } else {
                format!("+{i} × {interval}")
            };
            c.text(x, 137., &label);
        }
        c.text(380., 181., "일정 데이터 없음");
        return c.finish(760., 205.);
    }
    if tasks.is_empty() || tasks.iter().any(|t| t.end < t.start) {
        return Err(BAD.into());
    }
    let min = tasks.iter().map(|t| t.start).fold(f64::INFINITY, f64::min);
    let max = tasks
        .iter()
        .map(|t| t.end)
        .fold(f64::NEG_INFINITY, f64::max);
    // Named periods and highlights can precede the first task or follow the final one.
    // Only an explicit print window should clip those annotations.
    let origin = if plan.dated { min.min(plan.base) } else { min };
    let (min, max) = plan.range.unwrap_or_else(|| {
        plan.names
            .iter()
            .chain(plan.bands.iter())
            .fold((origin, max), |(lo, hi), &(from, to, _)| {
                (lo.min(from), hi.max(to))
            })
    });
    let span = if max > min { max - min } else { 1. };
    let calendar = plan.dated
        || lines
            .iter()
            .any(|s| s.split([',', ' ', ':']).any(|token| date(token).is_some()));
    let axis = lines
        .iter()
        .find_map(|s| {
            let (key, value) = pair(s);
            (key == "dateFormat").then_some(value)
        })
        .unwrap_or_default();
    let date_label = |t: f64| {
        let stamp = iso(t.clamp(0., 3652058.).round() as i32);
        let (y, m, d) = (&stamp[0..4], &stamp[5..7], &stamp[8..10]);
        match plan.language {
            "de" => format!("{d}.{m}.{y}"),
            "ko" => format!("{y}년 {m}월 {d}일"),
            "ja" | "zh" => format!("{y}年{m}月{d}日"),
            _ => stamp,
        }
    };
    let tick = |t: f64| {
        if axis == "HH:mm" || plan.axis_format == "%H:%M" {
            let m = (t * 1440.).round() as i64;
            format!("{:02}:{:02}", m / 60, m % 60)
        } else if plan.axis_format == "%y" {
            format!("{:02}", (t.round() as i64).rem_euclid(100))
        } else if matches!(axis, "YYYY" | "X") {
            format!("{t:.0}")
        } else if calendar && (0.0..=3652058.).contains(&t) {
            date_label(t)
        } else {
            format!("D+{:.1}", t - min)
        }
    };
    let mut ticks = vec![];
    let scale = plan.scale;
    if let Some((step, unit)) = plan.interval {
        let start = if unit.ends_with("week") || unit.ends_with("weeks") {
            let day = plan.week_start.map_or(6, |(day, _)| day);
            min.ceil() + (day as f64 - min.ceil()).rem_euclid(7.)
        } else {
            min
        };
        if span / step > 2048. {
            return Err("눈금 간격을 더 넓게 지정하세요.".into());
        }
        for i in 0..=2048 {
            let time = start + i as f64 * step;
            if time > max {
                break;
            }
            ticks.push((time, tick(time)));
        }
        if ticks.is_empty() {
            ticks.push((min, tick(min)))
        }
    } else if !scale.is_empty() && min >= 0. && max <= 3652058. {
        let mut t = min;
        while t < max {
            if ticks.len() >= 2048 {
                return Err("눈금 간격을 더 넓게 지정하세요.".into());
            }
            let stamp = iso(t as i32);
            let year = stamp[..4].parse::<i32>().map_err(|_| BAD)?;
            let month = stamp[5..7].parse::<i32>().map_err(|_| BAD)?;
            let label = match scale {
                "yearly" => year.to_string(),
                "quarterly" => format!("{year} Q{}", (month - 1) / 3 + 1),
                "monthly" => stamp[..7].to_string(),
                "weekly" if plan.week_number.is_some() => format!(
                    "W{}",
                    i64::from(plan.week_number.unwrap()) + ticks.len() as i64
                ),
                _ => tick(t),
            };
            ticks.push((t, label));
            t = match scale {
                "daily" => t + 1.,
                "weekly" => t + 7.,
                _ => {
                    let step = match scale {
                        "yearly" => 12,
                        "quarterly" => 3,
                        _ => 1,
                    };
                    let next = ((month - 1) / step + 1) * step;
                    date(&format!("{}-{}-1", year + next / 12, next % 12 + 1)).unwrap_or(max)
                }
            }
        }
    } else {
        let n = if calendar {
            (span.ceil() as usize).clamp(1, 5)
        } else {
            5
        };
        for i in 0..=n {
            let t = min + span * i as f64 / n as f64;
            ticks.push((t, tick(t)))
        }
    }
    let longest = ticks
        .iter()
        .map(|(_, name)| width(name))
        .fold(62., f64::max);
    let chart_width = (640_f64.max((longest + 14.) * ticks.len() as f64) * plan.zoom).min(99000.);
    let label_width = tasks.iter().map(|t| width(t.label)).fold(165., f64::max) + 32.;
    let col_width = if plan.columns[0] { 252. } else { 0. };
    let x0 = if plan.label_last {
        90.
    } else {
        label_width + col_width + 40.
    };
    let offset = |t: f64| x0 + chart_width * ((t - min) / span).clamp(0., 1.);
    let label_at = if plan.label_last {
        x0 + chart_width + 34.
    } else {
        20.
    };
    let mut y = if plan.header.is_empty() {
        56.
    } else {
        c.text(30. + width(plan.header) / 2., 24., plan.header);
        84.
    };
    if !plan.names.is_empty() {
        for &(from, to, label) in &plan.names {
            if to <= min || from >= max {
                continue;
            }
            let x = offset(from);
            let right = offset(to);
            c.rect(x, y - 18., right - x, 24., "#e3e9ff");
            c.text((x + right) / 2., y, label);
            y += 28.;
        }
    }
    let top = y;
    y += 38.;
    let mut section = "";
    let mut positions = vec![];
    for t in &tasks {
        if t.hidden || t.end < min || t.start > max {
            positions.push(None);
            continue;
        }
        if let Some(other) = t.same_row
            && let Some(n) = positions[other]
        {
            positions.push(Some(n));
            continue;
        }
        if t.section != section {
            section = t.section;
            c.rect(
                15.,
                y - 18.,
                x0 + chart_width,
                27.,
                plan.paint("separator", "fill", "#e8f3f8"),
            );
            c.line(
                15.,
                y + 9.,
                x0 + chart_width,
                y + 9.,
                plan.paint("separator", "stroke", GRID),
            );
            write!(
                c.svg,
                r#"<g fill="{}">"#,
                plan.paint("separator", "text", INK)
            )
            .unwrap();
            c.text(28. + width(section) / 2., y, section);
            c.svg.push_str("</g>");
            y += 36.;
        }
        positions.push(Some(y));
        y += 38. + t.notes.len() as f64 * 22.;
        if !plan.hide_people && !t.resources.is_empty() {
            y += 20.;
        }
    }
    if span <= 3660. {
        let days = span.ceil() as i32;
        for day in 0..=days {
            let t = min.floor() + day as f64;
            if plan.calendar.inactive(t as i32) {
                c.rect(
                    offset(t),
                    top + 9.,
                    offset(t + 1.) - offset(t),
                    y - top - 26.,
                    plan.paint("closed", "fill", "#f1f3f6"),
                )
            }
        }
    } else if !plan.calendar.empty() {
        c.skip("휴무일음영")
    }
    for (a, b, paint) in &plan.bands {
        if *b < min || *a > max {
            continue;
        }
        if a == b {
            c.line(offset(*a), top + 8., offset(*a), y - 14., paint)
        } else {
            c.svg.push_str("<g opacity=\"0.42\">");
            c.rect(
                offset(*a),
                top + 8.,
                offset(*b) - offset(*a),
                y - top - 22.,
                paint,
            );
            c.svg.push_str("</g>");
        }
    }
    for (t, label) in &ticks {
        let x = offset(*t);
        let paint = plan.paint("timeline", "text", INK);
        let paint = if plan.calendar.inactive(*t as i32) {
            plan.paint("closed", "text", paint)
        } else {
            paint
        };
        write!(c.svg, r#"<g fill="{paint}">"#).unwrap();
        c.text(x, top, label);
        c.line(
            x,
            top + 9.,
            x,
            y - 14.,
            plan.paint("timeline", "stroke", GRID),
        );
        if is_plant && !plan.hide_floor {
            c.text(x, y + 6., label)
        }
        c.svg.push_str("</g>");
    }
    let mut people = std::collections::BTreeMap::<&str, Vec<(f64, f64, f64)>>::new();
    for (i, t) in tasks.iter().enumerate() {
        let Some(row) = positions[i] else { continue };
        let x = offset(t.start);
        let w = (offset(t.end) - x).max(2.);
        let dx = if plan.label_right {
            label_width - 24. - width(t.label) / 2.
        } else {
            width(t.label) / 2.
        };
        let class = if t.mark { "milestone" } else { "task" };
        let fill = if t.border.is_empty() {
            plan.paint(class, "fill", t.color)
        } else {
            t.color
        };
        let border = if t.border.is_empty() {
            plan.paint(class, "stroke", fill)
        } else {
            t.border
        };
        write!(c.svg, r#"<g fill="{}">"#, plan.paint(class, "text", INK)).unwrap();
        if t.same_row.is_some() {
            c.text(
                (x + w / 2.).min(x0 + chart_width - width(t.label) / 2.),
                row - 13.,
                t.label,
            )
        } else {
            c.text(label_at + dx, row + 5., t.label);
        }
        c.svg.push_str("</g>");
        if plan.columns[0] && t.same_row.is_none() {
            c.text(label_at + label_width + 54., row + 5., &tick(t.start));
            c.text(
                label_at + label_width + 158.,
                row + 5.,
                &tick((t.end - 1.).max(t.start)),
            );
            c.text(
                label_at + label_width + 220.,
                row + 5.,
                &format!("{}d", t.effort),
            );
        }
        if !t.resources.is_empty() {
            let mut labels = vec![];
            for &(name, rate) in &t.resources {
                let pct = rate * 100.;
                labels.push(format!("{name} {pct}%"));
                people.entry(name).or_default().push((t.start, t.end, pct))
            }
            if !plan.hide_people {
                let text = labels.join(", ");
                c.text(20. + width(&text) / 2., row + 23., &text);
            }
        }
        for &dep in &t.after {
            if let Some(py) = positions[dep] {
                let origin = offset(tasks[dep].end);
                let (paint, style) = t.links.get(&dep).copied().unwrap_or_default();
                let paint = if paint.is_empty() {
                    plan.paint("arrow", "stroke", "#657c91")
                } else {
                    paint
                };
                let dash = match style {
                    "dotted" => "2 4",
                    "dashed" => "7 5",
                    _ => "none",
                };
                let thickness = if style == "bold" { 3. } else { 1.5 };
                write!(c.svg,r#"<path class="dependency" d="M{origin:.2} {py} h6 V{row} H{x:.2}" fill="none" stroke="{paint}" stroke-width="{thickness}" stroke-dasharray="{dash}"/><path d="M{} {}L{x} {row}l-7 4Z" fill="{paint}"/>"#,x-7.,row-4.).unwrap()
            }
        }
        if t.mark {
            write!(
                c.svg,
                r#"<path d="M{x:.2} {} l10 10 -10 10 -10 -10Z" fill="{fill}" stroke="{border}"/>"#,
                row - 10.
            )
            .unwrap()
        } else if t.vertical {
            c.line(x, top + 9., x, y - 14., t.color)
        } else {
            let pending = plan.paint("undone", "fill", plan.paint("unstarted", "fill", fill));
            let base = if t.explicit_percent { pending } else { fill };
            let stroke = if t.explicit_percent && t.percent == 0. {
                plan.paint("unstarted", "stroke", border)
            } else {
                border
            };
            write!(c.svg,r#"<rect x="{x:.2}" y="{}" width="{w:.2}" height="20" rx="3" fill="{base}" stroke="{stroke}" stroke-width="1.5"/>"#,row-10.).unwrap();
            if t.percent > 0. {
                c.rect(
                    x,
                    row - 10.,
                    w * t.percent,
                    20.,
                    if fill == pending { color(0) } else { fill },
                )
            }
        }
        for (line, note) in t.notes.iter().enumerate() {
            let ny = row + 28. + 22. * line as f64;
            c.rect(
                x,
                ny - 15.,
                width(note) + 20.,
                21.,
                plan.paint("note", "fill", "#fff2d6"),
            );
            write!(c.svg, r#"<g fill="{}">"#, plan.paint("note", "text", INK)).unwrap();
            c.text(x + 10. + width(note) / 2., ny, note);
            c.svg.push_str("</g>")
        }
    }
    y += if is_plant && !plan.hide_floor {
        32.
    } else {
        6.
    };
    if !plan.hide_loads {
        for (name, times) in people {
            c.text(20. + width(name) / 2., y, name);
            for (a, b, percent) in times {
                if b <= min || a >= max {
                    continue;
                }
                let x = offset(a);
                let end = offset(b);
                c.rect(x, y - 14., end - x, 20., "#d5ede9");
                c.text((x + end) / 2., y, &format!("{percent}%"));
            }
            y += 26.;
        }
    }
    for label in plan
        .legend
        .into_iter()
        .chain([plan.caption, plan.footer])
        .filter(|s| !s.is_empty())
    {
        if label.starts_with('|') && label.ends_with('|') {
            let fields = label
                .trim_matches('|')
                .split('|')
                .map(str::trim)
                .collect::<Vec<_>>();
            let cw = chart_width / fields.len() as f64;
            for (i, value) in fields.iter().enumerate() {
                let x = x0 + i as f64 * cw;
                if let Some(mark) = value
                    .strip_prefix('<')
                    .and_then(|s| s.strip_suffix('>'))
                    .and_then(ink)
                {
                    c.rect(x, y - 16., cw - 3., 22., mark)
                } else {
                    if value.starts_with('<') {
                        c.skip("legend")
                    }
                    c.rect(
                        x,
                        y - 16.,
                        cw - 3.,
                        22.,
                        if value.starts_with('=') {
                            "#dce6ef"
                        } else {
                            "#f2f7fc"
                        },
                    );
                    c.text(x + cw / 2., y, value.trim_start_matches('=').trim())
                }
            }
        } else {
            c.text(x0 + chart_width / 2., y, label);
        }
        y += 24.;
    }
    c.finish(
        (label_at + label_width + col_width + 32.).max(x0 + chart_width + longest / 2. + 26.),
        y + 10.,
    )
}
fn iso(days: i32) -> String {
    let mut year = days / 365 + 1;
    while (year - 1) * 365 + (year - 1) / 4 - (year - 1) / 100 + (year - 1) / 400 > days {
        year -= 1
    }
    let mut month = 12;
    loop {
        let base = date(&format!("{year}-{month}-1")).unwrap_or(f64::MAX);
        if base <= days as f64 {
            return format!("{year:04}-{month:02}-{:02}", days - base as i32 + 1);
        }
        if month == 1 {
            return format!("D+{days}");
        }
        month -= 1;
    }
}
