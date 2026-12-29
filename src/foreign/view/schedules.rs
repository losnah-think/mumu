//! Semantic graphs for schedules, signals and revisions. One Flow record can
//! extend an existing task or change the active lane without adding a node.
use super::Record;
use crate::{Diagram, Edge, Group, Kind, Node};
use std::collections::HashMap;

type Row<'a> = (&'a Record, &'a str);

pub(super) fn project(family: &str, text: &str, records: &[Record]) -> Option<Diagram> {
    let kind = match family {
        "gantt" => Kind::Waterfall,
        "timing" => Kind::Timeline,
        "gitGraph" => Kind::Flow,
        _ => return None,
    };
    let mut d = Diagram {
        kind,
        title: family.into(),
        direction: "right".into(),
        theme: "default".into(),
        isometric: false,
        groups: vec![],
        nodes: vec![],
        edges: vec![],
        view: None,
    };
    let mut rows = Vec::new();
    let mut config = false;
    let mut opaque = None;
    let mut main = "main";
    for (rec, raw) in records
        .iter()
        .zip(text.trim_start_matches('\u{feff}').lines())
    {
        let s = raw.trim().trim_end_matches(';');
        if s.is_empty() || s.starts_with(['\'', '#']) || s.starts_with("%%") {
            continue;
        }
        if let Some(end) = opaque {
            if s.eq_ignore_ascii_case(end) {
                opaque = None;
            }
            continue;
        }
        if let Some(end) = match s.to_ascii_lowercase().as_str() {
            "<style>" => Some("</style>"),
            "legend" | "legend left" | "legend right" => Some("end legend"),
            "header" => Some("end header"),
            "footer" => Some("end footer"),
            _ => None,
        } {
            opaque = Some(end);
            continue;
        }
        if s == "---" {
            config = !config;
        } else if let Some(title) = s
            .strip_prefix("title:")
            .or_else(|| s.strip_prefix("title "))
            .or_else(|| s.strip_prefix("Title "))
        {
            d.title = title.trim().trim_matches(['"', '\'']).into();
        } else if config {
            if let Some(name) = s.strip_prefix("mainBranchName:") {
                main = name.trim().trim_matches(['"', '\'']);
            }
        } else if rec.role != "title" {
            rows.push((rec, s));
        }
    }
    match family {
        "gitGraph" => git(&mut d, &rows, main),
        "gantt" => gantt(&mut d, &rows),
        _ => timing(&mut d, &rows),
    }
    (!d.nodes.is_empty()).then_some(d)
}

fn group(d: &mut Diagram, kind: &str, label: &str) -> usize {
    let idx = d.groups.len();
    d.groups.push(Group {
        id: format!("g{idx}"),
        label: label.into(),
        kind: kind.into(),
    });
    idx
}

fn node(d: &mut Diagram, kind: &str, label: &str, line: usize, group: Option<usize>) -> usize {
    let idx = d.nodes.len();
    d.nodes.push(Node {
        id: format!("n{idx}"),
        kind: kind.into(),
        label: label.into(),
        line,
        group: group.map(|i| d.groups[i].id.clone()),
        details: vec![],
        properties: Default::default(),
        pos: None,
        source: None,
        owner: None,
        shape: None,
    });
    idx
}

fn prop(n: &mut Node, key: &str, value: &str) {
    if !value.is_empty() {
        n.properties.insert(format!("flow.{key}"), value.into());
    }
}

fn edge(d: &mut Diagram, from: usize, to: usize, kind: &str, label: &str, line: usize) {
    d.edges.push(Edge {
        from: d.nodes[from].id.clone(),
        to: d.nodes[to].id.clone(),
        kind: kind.into(),
        label: label.into(),
        line,
    });
}

fn word(s: &str) -> (&str, &str) {
    let s = s.trim();
    if let Some(pair) = s.strip_prefix('"').and_then(|s| s.split_once('"')) {
        pair
    } else {
        s.split_once(char::is_whitespace).unwrap_or((s, ""))
    }
}

fn git(d: &mut Diagram, rows: &[Row<'_>], main: &str) {
    let mut current = main;
    let mut tips = HashMap::from([(main, (group(d, "branch", main), None))]);
    let mut revisions: HashMap<String, Option<usize>> = HashMap::new();
    let mut parents = HashMap::new();
    for &(rec, row) in rows {
        let (op, mut args) = word(row);
        if op.trim_end_matches(':') == "gitGraph" {
            d.direction = match args.trim().trim_end_matches(':') {
                "TB" => "down",
                "BT" => "up",
                _ => "right",
            }
            .into();
            continue;
        }
        let (lane, tip) = tips[current];
        let mut branch = "";
        if matches!(op, "branch" | "switch" | "checkout" | "merge") {
            (branch, args) = word(args);
            if op == "branch" {
                tips.insert(branch, (group(d, "branch", branch), tip));
                current = branch;
                continue;
            }
            if op != "merge" {
                if tips.contains_key(branch) {
                    current = branch;
                } else {
                    let idx = node(d, "checkout", branch, rec.line, None);
                    prop(&mut d.nodes[idx], "incomplete", "unknown branch");
                }
                continue;
            }
        }
        if !matches!(op, "commit" | "merge" | "cherry-pick") {
            continue;
        }
        let mut fields = HashMap::new();
        while let Some((key, rest)) = args.split_once(':') {
            let (value, tail) = word(rest);
            fields.insert(key.trim(), value);
            args = tail;
        }
        let id = fields.get("id").copied().unwrap_or("");
        let pick = op == "cherry-pick";
        let label = if pick {
            format!("↳ {id}")
        } else if id.is_empty() {
            format!("#{}", d.nodes.len() + 1)
        } else {
            id.into()
        };
        let idx = node(d, op, &label, rec.line, Some(lane));
        prop(&mut d.nodes[idx], "branch", current);
        for key in ["type", "tag", "parent", "id"] {
            if let Some(value) = fields.get(key) {
                prop(&mut d.nodes[idx], key, value);
            }
        }
        if let Some(parent) = tip {
            edge(d, parent, idx, "parent", "", rec.line);
        }
        let mut second = None;
        if op == "merge" || pick {
            let (other, key) = if pick {
                (revisions.get(id).copied().flatten(), id)
            } else {
                (tips.get(branch).and_then(|(_, tip)| *tip), branch)
            };
            if let Some(parent) = other {
                second = Some(parent);
                edge(d, parent, idx, op, key, rec.line);
                if pick && let Some(&name) = fields.get("parent") {
                    if let Some(&Some(base)) = revisions.get(name)
                        && parents
                            .get(&parent)
                            .is_some_and(|pair: &[Option<usize>; 2]| pair.contains(&Some(base)))
                    {
                        edge(d, base, idx, "mainline", name, rec.line);
                    } else {
                        prop(
                            &mut d.nodes[idx],
                            "incomplete",
                            "unknown cherry-pick parent",
                        );
                    }
                }
            } else {
                prop(&mut d.nodes[idx], "incomplete", "unknown revision");
            }
        }
        parents.insert(idx, [tip, second]);
        // Repeated display IDs are distinct commits on explicit branch tips.
        // Only a cherry-pick by an ambiguous ID leaves an unresolved edge.
        if !pick {
            revisions
                .entry(label)
                .and_modify(|prior| {
                    if let Some(other) = prior.take() {
                        prop(&mut d.nodes[other], "duplicate_id", "true");
                    }
                    prop(&mut d.nodes[idx], "duplicate_id", "true");
                })
                .or_insert(Some(idx));
        }
        tips.insert(current, (lane, Some(idx)));
    }
}

fn bracket(s: &str) -> Option<(&str, &str)> {
    let (name, tail) = s.trim_start().strip_prefix('[')?.split_once(']')?;
    Some((name.trim(), tail.trim_start()))
}

fn gantt(d: &mut Diagram, rows: &[Row<'_>]) {
    let mut ids = HashMap::new();
    let mut refs = Vec::new();
    let mut section = None;
    let mut previous = None;
    let mut calendar = Vec::new();
    let mut note = false;
    let mut plant = false;
    for &(rec, row) in rows {
        if row.starts_with("@startgantt") {
            plant = true;
            continue;
        }
        if note || row == "note bottom" {
            note = row != "end note";
            if note
                && row != "note bottom"
                && let Some(i) = previous
            {
                let n: &mut Node = &mut d.nodes[i];
                n.details.push(row.into());
            }
            continue;
        }
        if let Some(label) = row
            .strip_prefix("section ")
            .or_else(|| row.strip_prefix("--")?.strip_suffix("--"))
        {
            section = Some(group(d, "section", label.trim()));
            continue;
        }
        if matches!(rec.role.as_str(), "calendar" | "separator")
            || matches!(
                word(row).0,
                "dateFormat"
                    | "axisFormat"
                    | "includes"
                    | "excludes"
                    | "weekday"
                    | "tickInterval"
                    | "weekend"
                    | "inclusiveEndDates"
            )
        {
            calendar.push((rec.line, row));
            continue;
        }
        if plant {
            let then = row
                .strip_prefix("then ")
                .or_else(|| row.strip_prefix("Then "));
            let Some((label, spec)) = bracket(then.unwrap_or(row)) else {
                continue;
            };
            let (id, spec) = spec
                .strip_prefix("as ")
                .and_then(bracket)
                .unwrap_or((label, spec));
            let i = *ids.entry(id).or_insert_with(|| {
                let i = node(d, "task", label, rec.line, section);
                prop(&mut d.nodes[i], "task_id", id);
                if let Some(j) = previous
                    && then.is_some()
                {
                    edge(d, j, i, "dependency", "then", rec.line);
                }
                previous = Some(i);
                i
            });
            let n = &mut d.nodes[i];
            n.details.push(spec.into());
            if let Some((style, tail)) = spec.split_once("->")
                && let Some((name, _)) = bracket(tail)
            {
                let j = *ids.entry(name).or_insert_with(|| {
                    let j = node(d, "task", name, rec.line, section);
                    prop(&mut d.nodes[j], "task_id", name);
                    previous = Some(j);
                    j
                });
                edge(d, i, j, "dependency", style, rec.line);
                continue;
            }
            let mut rest = spec;
            if let Some(people) = rest.strip_prefix("on ") {
                rest = people.trim_start();
                let mut owners = vec![];
                while let Some((resource, tail)) =
                    rest.strip_prefix('{').and_then(|s| s.split_once('}'))
                {
                    owners.push(resource.split(':').next().unwrap_or(resource));
                    prop(n, &format!("resource.{}", owners.len()), resource);
                    rest = tail.trim_start();
                }
                if !owners.is_empty() {
                    n.owner = Some(owners.join(", "));
                }
            }
            for clause in rest.split(" and ") {
                let (verb, args) = word(clause);
                match verb {
                    "requires" | "lasts" => prop(n, "duration", args),
                    "starts" | "ends" | "happens" | "occurs" | "displays" => {
                        if verb == "happens" {
                            n.kind = "milestone".into();
                        }
                        prop(n, verb, args);
                        for value in args.split('[').skip(1) {
                            if let Some((key, _)) = value.split_once(']') {
                                refs.push((i, key.trim(), verb, rec.line));
                            }
                        }
                    }
                    "is" if args.contains('%') => prop(n, "progress", word(args).0),
                    "is" if args == "deleted" => prop(n, "deleted", "true"),
                    "is" if args.starts_with("colored in ") => prop(n, "color", &args[11..]),
                    "pauses" => prop(n, "pauses", args),
                    _ => {}
                }
            }
        } else if let Some((name, spec)) = row.split_once(':') {
            if !matches!(rec.role.as_str(), "task" | "milestone") {
                continue;
            }
            let i = node(d, "task", name.trim(), rec.line, section);
            let n = &mut d.nodes[i];
            let mut parts = vec![];
            for part in spec
                .split("%%")
                .next()
                .unwrap_or("")
                .split(',')
                .map(str::trim)
            {
                match part {
                    "milestone" | "vert" => n.kind = part.into(),
                    "crit" | "active" | "done" => prop(n, part, "true"),
                    _ => parts.push(part),
                }
            }
            let Some(end) = parts.pop().filter(|s| !s.is_empty()) else {
                prop(n, "incomplete", "missing duration");
                continue;
            };
            if let Some(keys) = end.strip_prefix("until ") {
                refs.extend(
                    keys.split_whitespace()
                        .map(|key| (i, key, "until", rec.line)),
                );
            } else if end.ends_with(|c: char| c.is_ascii_alphabetic()) {
                prop(n, "duration", end);
            } else {
                prop(n, "end", end);
            }
            let start = parts.last().copied().filter(|s| {
                parts.len() >= 2
                    || s.starts_with("after ")
                    || s.parse::<f64>().is_ok()
                    || s.starts_with(|c: char| c.is_ascii_digit()) && s.contains([':', '-', '/'])
            });
            if let Some(start) = start {
                parts.pop();
                prop(n, "start", start);
                if let Some(keys) = start.strip_prefix("after ") {
                    refs.extend(
                        keys.split_whitespace()
                            .map(|key| (i, key, "after", rec.line)),
                    );
                }
            }
            if let Some(&id) = parts.first() {
                prop(n, "task_id", id);
                if ids.insert(id, i).is_some() || parts.len() > 1 {
                    prop(n, "incomplete", "ambiguous task id");
                }
            }
            if start.is_none()
                && let Some(j) = previous
            {
                edge(d, j, i, "dependency", "implicit", rec.line);
            }
            previous = Some(i);
        }
    }
    for (i, id, verb, line) in refs {
        if let Some(&j) = ids.get(id) {
            let (a, b) = if verb == "until" { (i, j) } else { (j, i) };
            let kind = if verb == "displays" {
                "same-row"
            } else {
                "dependency"
            };
            edge(d, a, b, kind, verb, line);
        } else {
            prop(&mut d.nodes[i], "incomplete", &format!("unknown task {id}"));
        }
    }
    if let Some(&(line, _)) = calendar.first() {
        let i = node(d, "calendar", "Calendar", line, None);
        for (line, value) in calendar {
            prop(&mut d.nodes[i], &format!("calendar.{line}"), value);
        }
    }
}

fn timing(d: &mut Diagram, rows: &[Row<'_>]) {
    use crate::standalone::timing_time;
    let mut marks = HashMap::new();
    let mut signals = HashMap::new();
    let mut changes = Vec::new();
    let mut aliases = HashMap::new();
    let mut selected = None;
    let mut first = None;
    let mut at = 0.;
    for &(rec, row) in rows {
        let row = row.strip_prefix("compact ").unwrap_or(row);
        let (op, rest) = word(row);
        if matches!(
            op,
            "binary" | "analog" | "robust" | "concise" | "clock" | "rectangle"
        ) {
            let name = rest.split(" <<").next().unwrap_or(rest);
            let (name, options) = name.split_once(" with period ").unwrap_or((name, ""));
            let (label, id) = name.rsplit_once(" as ").unwrap_or((name, name));
            let id = id.trim().trim_matches('"');
            let (label, range) = label.split_once(" between ").unwrap_or((label, ""));
            let label = label.trim().trim_matches('"');
            let lane = group(d, "signal", label);
            let i = node(d, op, label, rec.line, Some(lane));
            let n = &mut d.nodes[i];
            prop(n, "signal", id);
            prop(n, "range", range);
            if op == "clock" {
                let mut values = options.split_whitespace();
                if let Some(period) = values.next()
                    && let Ok(value) = period.parse()
                {
                    marks.insert(id, value);
                    prop(n, "period", period);
                }
                while let (Some(k), Some(v)) = (values.next(), values.next()) {
                    if matches!(k, "pulse" | "offset") {
                        prop(n, k, v);
                    }
                }
            }
            first.get_or_insert((i, lane));
            if signals.insert(id, (i, lane)).is_some() {
                prop(n, "incomplete", "duplicate signal");
            }
            changes.push((i, vec![]));
        } else if let Some((id, value)) = row.split_once(" has ")
            && let Some(&(i, _)) = signals.get(id.trim())
        {
            d.nodes[i].details.push(value.into());
            if let Some((value, key)) = value.rsplit_once(" as ") {
                aliases.insert((i, key.trim()), value.trim().trim_matches('"'));
            }
        } else if op == "note" {
            if let Some((who, value)) = rest.split_once(" :")
                && let Some((_, id)) = who.split_once(" of ")
                && let Some(&(i, _)) = signals.get(id.trim())
            {
                d.nodes[i].details.push(format!("@{at} {}", value.trim()));
            }
        } else if op == "highlight" {
            if let Some((a, rest)) = rest.split_once(" to ") {
                let (b, style) = word(rest);
                let title = style
                    .rsplit_once(':')
                    .filter(|(prefix, _)| !prefix.ends_with(";line"))
                    .map_or("", |(_, v)| v.trim());
                let i = node(
                    d,
                    "highlight",
                    if title.is_empty() { rest } else { title },
                    rec.line,
                    None,
                );
                for (key, raw) in [("start", a), ("end", b)] {
                    if let Some(t) = timing_time(raw, at, &marks) {
                        prop(&mut d.nodes[i], key, &t.to_string());
                    } else {
                        prop(&mut d.nodes[i], "incomplete", "unknown time");
                    }
                }
            }
        } else if let Some((left, right)) = row.split_once("->") {
            let both = left.ends_with('<');
            let (right, msg) = right.split_once(" :").unwrap_or((right, ""));
            let endpoint = |s: &str, base| {
                let (key, t) = s.trim().split_once('@').unwrap_or((s.trim(), ""));
                let (track, lane) = if key.is_empty() {
                    selected.or(first)
                } else {
                    signals.get(key).copied()
                }?;
                let t = if t.is_empty() {
                    base
                } else {
                    timing_time(t, base, &marks)?
                };
                Some((track, lane, t))
            };
            if let Some((from, a, t)) = endpoint(left.trim_end_matches('<'), at)
                && let Some((to, b, u)) = endpoint(right, t)
            {
                let start = node(d, "mark", &format!("@{t}"), rec.line, Some(a));
                let end = node(d, "mark", &format!("@{u}"), rec.line, Some(b));
                for (idx, track, time) in [(start, from, t), (end, to, u)] {
                    prop(&mut d.nodes[idx], "at", &time.to_string());
                    edge(d, track, idx, "mark", "", rec.line);
                }
                edge(
                    d,
                    start,
                    end,
                    if both { "interval" } else { "message" },
                    msg.trim(),
                    rec.line,
                );
            } else {
                let i = node(d, "message", row, rec.line, None);
                prop(&mut d.nodes[i], "incomplete", "unknown endpoint");
            }
        } else if let Some(stamp) = row.strip_prefix('@') {
            if let Some(&lane) = signals.get(stamp) {
                selected = Some(lane);
                at = 0.;
            } else if !stamp.starts_with("startuml") && !stamp.starts_with("enduml") {
                let (stamp, alias) = stamp.split_once(" as ").unwrap_or((stamp, ""));
                if let Some(time) = timing_time(stamp, at, &marks) {
                    at = time;
                    if !alias.is_empty() {
                        marks.insert(alias.trim(), at);
                    }
                } else {
                    let i = node(d, "mark", row, rec.line, None);
                    prop(&mut d.nodes[i], "incomplete", "unknown time");
                }
            }
        } else if let Some((who, value)) = row.split_once(" is ") {
            let track = signals.get(who.trim()).copied().or_else(|| {
                at = timing_time(who, at, &marks)?;
                selected
            });
            let Some((signal, lane)) = track else {
                let i = node(d, "state", row, rec.line, None);
                prop(&mut d.nodes[i], "incomplete", "unknown signal");
                continue;
            };
            let (value, color) = value.split_once(" #").unwrap_or((value, ""));
            let (state, note) = value.split_once(':').unwrap_or((value, ""));
            let state = state.trim().trim_matches('"');
            let label = aliases.get(&(signal, state)).copied().unwrap_or(state);
            let i = node(d, "state", label, rec.line, Some(lane));
            let n = &mut d.nodes[i];
            prop(n, "at", &at.to_string());
            prop(n, "state", state);
            prop(n, "note", note.trim());
            prop(n, "color", color);
            changes[lane].1.push((at, i));
        }
    }
    // Source may revisit an earlier timestamp through an alias.
    for (signal, mut events) in changes {
        let mut from = signal;
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (time, to) in events {
            edge(
                d,
                from,
                to,
                if from == signal {
                    "initial"
                } else {
                    "transition"
                },
                &time.to_string(),
                d.nodes[to].line,
            );
            from = to;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{foreign::to_flow, parse};

    fn diagram(text: &str) -> Diagram {
        let page = to_flow(text).unwrap();
        let d = parse(&page.flow).unwrap();
        let view = d.view.as_ref().unwrap();
        assert_eq!(view.source(), text);
        assert!(!view.partial, "{:?}", view.warnings());
        for n in &d.nodes {
            assert!(view.records.iter().any(|r| r.line == n.line));
            assert!(!n.properties.contains_key("flow.incomplete"));
        }
        for e in &d.edges {
            assert!(view.records.iter().any(|r| r.line == e.line));
            assert!(d.nodes.iter().any(|n| n.id == e.from));
            assert!(d.nodes.iter().any(|n| n.id == e.to));
        }
        d
    }

    fn linked(d: &Diagram, from: &str, to: &str, kind: &str) -> bool {
        d.edges.iter().any(|e| {
            e.kind == kind
                && d.nodes.iter().any(|n| n.id == e.from && n.label == from)
                && d.nodes.iter().any(|n| n.id == e.to && n.label == to)
        })
    }

    #[test]
    fn gantt_follows_aliases_and_preserves_repeated_labels_and_resources() {
        let d = diagram(
            "@startgantt\n-- 검증 --\n[검토] as [A] on {민:50%} requires 2 days\n[검토] as [B] starts at [A]'s end and requires 1 day\n[B] is 50% complete\n[배포] happens at [B]'s end\n@endgantt",
        );
        assert_eq!(d.nodes.len(), 3);
        assert_eq!(d.groups[0].label, "검증");
        assert_eq!(d.nodes[0].owner.as_deref(), Some("민"));
        assert_eq!(d.nodes[1].properties["flow.task_id"], "B");
        assert_eq!(d.nodes[1].properties["flow.progress"], "50%");
        assert_eq!(d.nodes[2].kind, "milestone");
        for (i, e) in d.edges.iter().enumerate() {
            assert_eq!(e.from, d.nodes[i].id);
            assert_eq!(e.to, d.nodes[i + 1].id);
        }
        assert_eq!(d.edges.len(), 2);
    }

    #[test]
    fn gantt_links_multiple_predecessors_and_forward_until() {
        let d = diagram(
            "gantt\nsection QA\nA : a,2026-01-01,1d\nB : b,2026-01-01,2d\nC : crit,c,after a b,until d\nD : d,2026-01-05,1d",
        );
        for (a, b) in [("A", "C"), ("B", "C"), ("C", "D")] {
            assert!(linked(&d, a, b, "dependency"));
        }
        assert_eq!(d.edges.len(), 3);
        assert_eq!(d.nodes[2].properties["flow.crit"], "true");
        assert_eq!(d.nodes[2].line, d.view.as_ref().unwrap().records[4].line);
    }

    #[test]
    fn branch_parents_merge_and_cherry_pick_retain_distinct_roles() {
        let d = diagram(
            "---\nconfig:\n  gitGraph:\n    mainBranchName: 'trunk'\n---\ngitGraph TB:\ncommit id:\"root\"\nbranch qa\ncommit id:\"test\"\ncheckout trunk\ncommit id:\"review\"\nmerge qa id:\"launch\" tag:\"v1\"\ncheckout qa\ncherry-pick id:\"launch\" parent:\"test\"",
        );
        assert_eq!(d.direction, "down");
        assert_eq!(d.groups[0].label, "trunk");
        assert_eq!(d.nodes[3].properties["flow.tag"], "v1");
        assert_eq!(d.nodes[4].properties["flow.branch"], "qa");
        assert!(linked(&d, "root", "test", "parent"));
        assert!(linked(&d, "root", "review", "parent"));
        assert!(linked(&d, "test", "launch", "merge"));
        assert!(linked(&d, "review", "launch", "parent"));
        assert!(linked(&d, "launch", "↳ launch", "cherry-pick"));
        assert!(linked(&d, "test", "↳ launch", "mainline"));
    }

    #[test]
    fn timing_sorts_aliases_and_resolves_relative_message_times() {
        let d = diagram(
            "@startuml\ncaption This is caption\nrobust \"Client\" as C\nconcise \"Server\" as S\n@20 as :done\nC is Complete\n@:done-10\nC is Running\nS is Ready\nC -> S@+3 : Query\n@enduml",
        );
        assert_eq!(d.groups.len(), 2);
        assert_eq!(d.nodes[0].label, "Client");
        assert!(linked(&d, "Client", "Running", "initial"));
        assert!(linked(&d, "Running", "Complete", "transition"));
        assert!(linked(&d, "@10", "@13", "message"));
        assert!(linked(&d, "Server", "@13", "mark"));
    }

    #[test]
    fn unresolved_time_and_task_references_are_not_reported_as_complete() {
        for (family, text) in [
            ("timing", "binary C\n@:unknown\nC is 1"),
            ("gantt", "@startgantt\n[B] starts at [A]'s end\n@endgantt"),
        ] {
            let rows: Vec<_> = text
                .lines()
                .enumerate()
                .map(|(i, _)| Record {
                    line: i + 2,
                    role: "statement".into(),
                    fields: vec![],
                })
                .collect();
            let d = project(family, text, &rows).unwrap();
            assert!(
                d.nodes
                    .iter()
                    .any(|n| n.properties.contains_key("flow.incomplete"))
            );
        }
    }
}
