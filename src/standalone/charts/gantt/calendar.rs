// Gregorian day zero (0001-01-01) is Monday. Overrides take precedence over weekdays.
use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Calendar {
    closed: [bool; 7],
    overrides: BTreeMap<i32, bool>,
}
fn weekday(s: &str) -> Option<usize> {
    [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ]
    .iter()
    .position(|d| s.eq_ignore_ascii_case(d))
}
fn period(s: &str) -> Option<(i32, i32)> {
    let (from, to) = s.split_once(" to ").unwrap_or((s, s));
    let limits = (date(from)? as i32, date(to)? as i32);
    (limits.0 <= limits.1).then_some(limits)
}
impl Calendar {
    fn set(&mut self, s: &str, closed: bool) -> Result<bool, String> {
        if let Some(d) = weekday(s) {
            self.closed[d] = closed;
        } else if let Some((a, b)) = period(s) {
            if b - a > 100000 || self.overrides.len() + ((b - a + 1) as usize) > 200000 {
                return Err("일별 예외 범위가 너무 큽니다.".into());
            }
            for d in a..=b {
                self.overrides.insert(d, closed);
            }
        } else {
            return Ok(false);
        }
        Ok(true)
    }
    pub(super) fn inactive(&self, d: i32) -> bool {
        self.overrides
            .get(&d)
            .copied()
            .unwrap_or(self.closed[d.rem_euclid(7) as usize])
    }
    pub(super) fn empty(&self) -> bool {
        !self.closed.contains(&true) && self.overrides.is_empty()
    }
}
#[derive(Default)]
pub(super) struct Plan<'a> {
    pub base: f64,
    pub styles: HashMap<(&'a str, &'a str), &'a str>,
    pub dated: bool,
    pub calendar: Calendar,
    pub away: HashMap<&'a str, Calendar>,
    pub pauses: HashMap<&'a str, Calendar>,
    pub bands: Vec<(f64, f64, &'a str)>,
    pub names: Vec<(f64, f64, &'a str)>,
    pub scale: &'a str,
    pub zoom: f64,
    pub label_last: bool,
    pub label_right: bool,
    pub columns: [bool; 3],
    pub hide_floor: bool,
    pub hide_people: bool,
    pub hide_loads: bool,
    pub week_number: Option<i32>,
    pub language: &'a str,
    pub header: &'a str,
    pub caption: &'a str,
    pub footer: &'a str,
    pub legend: Vec<&'a str>,
    pub separators: Vec<&'a str>,
    pub interval: Option<(f64, &'a str)>,
    pub week_start: Option<(usize, &'a str)>,
    pub axis_format: &'a str,
    pub inclusive: bool,
    pub range: Option<(f64, f64)>,
    budget: std::cell::Cell<usize>,
}
impl<'a> Plan<'a> {
    pub fn read(c: &mut Chart, lines: &mut Vec<&'a str>, plant: bool) -> Result<Self, String> {
        let mut plan = Self {
            zoom: 1.,
            ..Self::default()
        };
        let mut keep = vec![];
        let mut legend = false;
        let mut styles = false;
        let mut depth = vec![];
        let mut weekend = 5;
        for &row in &*lines {
            if let Some(day) = row.strip_prefix("weekend ")
                && let Some(w) = weekday(day)
            {
                weekend = w
            }
        }
        for &row in &*lines {
            let (key, value) = pair(row);
            if row == "<style>" {
                styles = true;
                continue;
            }
            if row == "</style>" {
                if !styles || !depth.is_empty() {
                    return Err(BAD.into());
                }
                styles = false;
                continue;
            }
            if styles {
                if let Some(k) = row.strip_suffix('{') {
                    depth.push(k.trim());
                    continue;
                }
                if row == "}" {
                    depth.pop().ok_or(BAD)?;
                    continue;
                }
                let group = depth.last().copied().unwrap_or("");
                let attribute = match key.to_ascii_lowercase().as_str() {
                    "backgroundcolor"
                        if matches!(
                            group,
                            "task"
                                | "undone"
                                | "unstarted"
                                | "milestone"
                                | "note"
                                | "separator"
                                | "closed"
                        ) =>
                    {
                        "fill"
                    }
                    "linecolor"
                        if matches!(
                            group,
                            "task" | "unstarted" | "milestone" | "timeline" | "arrow" | "separator"
                        ) =>
                    {
                        "stroke"
                    }
                    "fontcolor"
                        if matches!(
                            group,
                            "timeline" | "closed" | "task" | "milestone" | "note" | "separator"
                        ) =>
                    {
                        "text"
                    }
                    _ => {
                        c.skip(row);
                        continue;
                    }
                };
                if let Some(paint) = ink(value) {
                    plan.styles.insert((group, attribute), paint);
                } else {
                    c.skip(row)
                }
                continue;
            }
            if legend {
                if row == "end legend" || row == "endlegend" {
                    legend = false
                } else {
                    plan.legend.push(row);
                }
                continue;
            }
            let lower = row.to_ascii_lowercase();
            if !plant {
                match key {
                    "weekend" if weekday(value).is_some() => (),
                    "weekday" => {
                        plan.week_start = Some((weekday(value).ok_or("주 시작 요일 오류")?, value));
                    }
                    "tickInterval" => {
                        let step = if lines
                            .iter()
                            .any(|line| pair(line) == ("dateFormat", "YYYY"))
                        {
                            value
                                .strip_suffix("decade")
                                .and_then(|v| number(v).ok())
                                .map(|n| n * 10.)
                                .or_else(|| value.strip_suffix("year").and_then(|v| number(v).ok()))
                        } else {
                            duration(value)
                        };
                        match step {
                            Some(step) if (1. / 86400. ..=1e8).contains(&step) => {
                                plan.interval = Some((step, value))
                            }
                            Some(_) => return Err("눈금 간격 범위 오류".into()),
                            None => c.skip(row),
                        }
                    }
                    "excludes" | "includes" => {
                        for day in value.split([',', ' ']).filter(|s| !s.is_empty()) {
                            if day == "weekends" {
                                plan.calendar.closed[weekend] = key == "excludes";
                                plan.calendar.closed[(weekend + 1) % 7] = key == "excludes";
                            } else if !plan.calendar.set(day, key == "excludes")? {
                                c.skip(day)
                            }
                        }
                    }
                    "axisFormat" if matches!(value, "%H:%M" | "%Y-%m-%d" | "%s" | "%y") => {
                        plan.axis_format = value
                    }
                    "inclusiveEndDates" => plan.inclusive = true,
                    _ => keep.push(row),
                }
                continue;
            }
            match key {
                "today" if value.starts_with("is ") => {
                    let (date, paint) = value[3..]
                        .split_once(" and is colored in ")
                        .unwrap_or((&value[3..], "#bb3b58"));
                    if let (Some(day), Some(fill)) = (moment(date, plan.base), ink(paint)) {
                        plan.bands.push((day, day, fill))
                    } else {
                        c.skip(row)
                    }
                }
                "header" => plan.header = value,
                "caption" => plan.caption = value,
                "footer" => plan.footer = value,
                "legend" if value.is_empty() => legend = true,
                "Separator" if value.starts_with("just ") => plan.separators.push(&value[5..]),
                "printscale" | "projectscale" => {
                    let (scale, rest) = pair(value);
                    if !matches!(
                        scale,
                        "daily" | "weekly" | "monthly" | "quarterly" | "yearly"
                    ) {
                        c.skip(key);
                        continue;
                    }
                    plan.scale = scale;
                    if let Some(z) = rest.strip_prefix("zoom ") {
                        plan.zoom = number(z)?;
                        if !(0.05..=32.).contains(&plan.zoom) {
                            return Err(BAD.into());
                        }
                    } else if let Some(n) = rest.strip_prefix("with week numbering from ") {
                        plan.week_number = Some(n.parse::<i32>().map_err(|_| BAD)?)
                    } else if !rest.is_empty() && rest != "with calendar date" {
                        c.skip(rest)
                    }
                }
                "show" | "hide" => {
                    let hide = key == "hide";
                    match value {
                        "footbox" => plan.hide_floor = hide,
                        "resources names" => plan.hide_people = hide,
                        "resources footbox" => plan.hide_loads = hide,
                        "column task" => plan.columns[0] = !hide,
                        "column start" => plan.columns[1] = !hide,
                        "column end" => plan.columns[2] = !hide,
                        "column duration" if hide => plan.columns = [false; 3],
                        _ => c.skip(row),
                    }
                }
                "language" if matches!(value, "ko" | "ja" | "zh" | "de" | "en") => {
                    plan.language = value
                }
                "Label" if value.starts_with("on ") && value.ends_with(" aligned") => {
                    plan.label_last = value.contains("last column");
                    plan.label_right = value.contains("right aligned");
                }
                "Print" if value.starts_with("between ") => {
                    let (a, b) = value[8..].split_once(" and ").ok_or(BAD)?;
                    let range = (date(a).ok_or(BAD)?, date(b).ok_or(BAD)? + 1.);
                    if range.0 >= range.1 {
                        return Err(BAD.into());
                    }
                    plan.range = Some(range);
                }
                _ if lower.starts_with("project starts ") => {
                    if let Some(t) = moment(row[15..].trim().trim_start_matches("on "), 0.) {
                        plan.dated = true;
                        plan.base = t
                    } else {
                        c.skip(row)
                    }
                }
                _ if row.starts_with('{') && row.contains("} is off on ") => {
                    let (id, period) = row[1..].split_once("} is off on ").ok_or(BAD)?;
                    if !plan.away.entry(id).or_default().set(period, true)? {
                        c.skip("off")
                    }
                }
                _ if row.starts_with('[') && row.contains("] pauses on ") => {
                    let (id, period) = row[1..].split_once("] pauses on ").ok_or(BAD)?;
                    if !plan.pauses.entry(id).or_default().set(period, true)? {
                        c.skip("pauses")
                    }
                }
                _ if !row.starts_with('[')
                    && let Some((period_name, desc)) =
                        row.split_once(" is ").or_else(|| row.split_once(" are ")) =>
                {
                    if matches!(desc, "closed" | "open" | "close" | "opened")
                        && plan.calendar.set(period_name, desc.starts_with("close"))?
                    {
                        continue;
                    }
                    if let Some((a, b)) = period(period_name) {
                        let (a, b) = (a as f64, b as f64 + 1.);
                        if let Some(name) = desc
                            .strip_prefix("named ")
                            .and_then(bracket)
                            .filter(|p| p.1.is_empty() && !p.0.is_empty())
                        {
                            plan.names.push((a, b, name.0));
                        } else if let Some(paint) = desc.strip_prefix("colored in ").and_then(ink) {
                            plan.bands.push((a, b, paint))
                        } else {
                            c.skip(row)
                        }
                    } else {
                        keep.push(row)
                    }
                }
                _ => keep.push(row),
            }
        }
        if legend || styles {
            return Err(BAD.into());
        }
        *lines = keep;
        Ok(plan)
    }
    pub fn paint<'s>(&'s self, group: &str, prop: &str, fallback: &'s str) -> &'s str {
        self.styles.get(&(group, prop)).copied().unwrap_or(fallback)
    }
    // Duration is measured in person-days. Resource capacity is shared only
    // within this task. Explicit dates in the input take priority.
    pub fn schedule(&self, task: &mut Task, start: f64, days: f64) -> Result<(), String> {
        if days == 0.
            || self.calendar.empty()
                && task.resources.is_empty()
                && !self.pauses.contains_key(task.id)
        {
            task.start = start;
            task.end = start + days;
            return Ok(());
        }
        if start.abs() > 3652059. || days < 0. || days > 3652059. {
            return Err(BAD.into());
        }
        let mut remaining = days;
        let mut t = start;
        let mut first = true;
        while remaining > 1e-9 {
            self.budget.set(self.budget.get() + 1);
            if self.budget.get() > 2000000 {
                return Err("휴무일 또는 작업 가능 기간을 확인하세요.".into());
            }
            let day = t.floor() as i32;
            if !self.calendar.inactive(day)
                && !self.pauses.get(task.id).is_some_and(|d| d.inactive(day))
            {
                let rate = if task.resources.is_empty() {
                    1.
                } else {
                    task.resources
                        .iter()
                        .filter(|(id, _)| !self.away.get(id).is_some_and(|d| d.inactive(day)))
                        .map(|(_, value)| value)
                        .sum()
                };
                if rate > 0. {
                    if first {
                        task.start = t;
                        first = false
                    }
                    remaining -= rate
                }
            }
            t += 1.;
        }
        task.end = t;
        Ok(())
    }
}
