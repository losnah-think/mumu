//! Chart literals in a single physical Mermaid or PlantUML line. Keep the
//! original byte offsets; punctuation, units, references and order matter.
use super::flow::outside;
type Field = (usize, usize, &'static str);
type Record = (&'static str, Vec<Field>);

struct Fields<'a> {
    source: &'a str,
    spans: Vec<Field>,
}

// Quoted separators are data. CSV doubled quotes toggle twice, and backslash
// escapes cannot close a string. Empty cells matter for timeline continuations.
fn split<'a>(s: &'a str, separators: &str) -> Vec<&'a str> {
    let (mut quoted, mut escaped, mut start) = (false, false, 0);
    let mut cells = vec![];
    for (i, c) in s.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            quoted = !quoted;
        } else if !quoted && separators.contains(c) {
            cells.push(s[start..i].trim());
            start = i + c.len_utf8();
        }
    }
    cells.push(s[start..].trim());
    cells
}

fn pair(s: &str) -> (&str, &str) {
    s.split_once(char::is_whitespace)
        .map_or((s, ""), |(k, v)| (k, v.trim_start()))
}
fn numeric(s: &str) -> bool {
    s.parse::<f64>().is_ok_and(f64::is_finite)
}
fn date(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_digit())
        && s.contains(['-', '/', ':'])
        && s.chars()
            .all(|c| c.is_ascii_digit() || "-/:.TZ+".contains(c))
}
fn bracket(s: &str) -> Option<(&str, &str, &str)> {
    let (prefix, rest) = outside(s, "[")?;
    let (values, tail) = rest.rsplit_once(']')?;
    Some((prefix.trim(), values, tail.trim()))
}

impl Fields<'_> {
    fn add(&mut self, s: &str, kind: &'static str) {
        let s = s.trim();
        let value = if s.starts_with('"') {
            let Some(inner) = s.strip_prefix('"').and_then(|x| x.strip_suffix('"')) else {
                return;
            };
            inner.trim()
        } else {
            s
        };
        if value.is_empty()
            || value.chars().any(char::is_control)
            || value.starts_with(['!', '$'])
            || [
                "%date(",
                "[[",
                "]]",
                "://",
                "<img:",
                "javascript:",
                "file:",
                "data:",
            ]
            .iter()
            .any(|p| value.contains(p))
        {
            return;
        }
        if let Some(range) = self.source.as_bytes().subslice_range(value.as_bytes()) {
            self.spans.push((range.start, range.end, kind));
        }
    }

    fn number(&mut self, value: &str) {
        if numeric(value) {
            self.add(value, "number");
        }
    }

    fn series(&mut self, op: &str, rest: &str) -> Option<&'static str> {
        let role = match op {
            "bar" => "bar",
            "line" => "line",
            "scatter" => "scatter",
            "area" => "area",
            "points" => "points",
            "spline" => "spline",
            "annotation" => "annotation",
            "h-axis" | "v-axis" | "v2-axis" | "x-axis" | "y-axis" => "axis",
            _ => return None,
        };
        let (prefix, data, tail) = bracket(rest).unwrap_or((rest, "", ""));
        for word in split(prefix, " \t").into_iter().chain(split(tail, " \t")) {
            if word.starts_with('"') {
                self.add(word, "name");
            } else if word.starts_with('#') {
                self.add(word, "color");
            } else if role != "annotation" {
                self.number(word);
            }
        }
        if role == "annotation" {
            if let Some((_, point)) = outside(rest, " at ") {
                for coord in split(point.split(')').next()?.trim_start_matches('('), ",") {
                    self.add(coord, if numeric(coord) { "number" } else { "key" });
                }
            }
        } else if role == "axis" {
            for entry in split(data, ",") {
                if let Some((key, label)) = entry.split_once(':').filter(|(k, _)| numeric(k)) {
                    self.number(key);
                    self.add(label, "label");
                } else {
                    self.add(entry, "label");
                }
            }
        } else {
            for cell in split(data, " \t,()") {
                if cell.starts_with('"') {
                    self.add(cell, "label");
                } else {
                    self.number(cell);
                }
            }
        }
        Some(role)
    }

    fn git(&mut self, op: &str, rest: &str) -> Option<&'static str> {
        let role = match op {
            "commit" => "commit",
            "branch" => "branch",
            "merge" => "merge",
            "checkout" | "switch" => "checkout",
            "cherry-pick" => "cherry-pick",
            _ => return None,
        };
        let mut tokens = split(rest, ": \t").into_iter().filter(|s| !s.is_empty());
        if matches!(role, "branch" | "merge" | "checkout") {
            self.add(tokens.next()?, "key");
        }
        while let (Some(k), Some(v)) = (tokens.next(), tokens.next()) {
            match k {
                "id" | "parent" => self.add(v, "key"),
                "tag" => self.add(v, "label"),
                "order" => self.number(v),
                _ => (),
            }
        }
        Some(role)
    }

    fn gantt(&mut self, s: &str, op: &str, rest: &str) -> Option<&'static str> {
        if let Some(name) = s.strip_prefix("--").and_then(|v| v.strip_suffix("--")) {
            self.add(name, "name");
            return Some("section");
        }
        if matches!(
            op,
            "dateFormat" | "axisFormat" | "click" | "todayMarker" | "gantt" | "gantt:"
        ) {
            return None;
        }
        let lower = op.to_ascii_lowercase();
        let weekday = matches!(
            lower.as_str(),
            "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
        );
        let task = outside(s, ":");
        if s.starts_with(['[', '{'])
            || lower == "then" && rest.starts_with('[')
            || (task.is_none()
                && (date(op)
                    || weekday
                    || matches!(
                        lower.as_str(),
                        "project"
                            | "today"
                            | "separator"
                            | "print"
                            | "printscale"
                            | "projectscale"
                            | "weeks"
                    )))
        {
            if weekday {
                self.add(op, "date");
            }
            return self.plant_task(s);
        }
        if matches!(
            op,
            "excludes" | "includes" | "weekend" | "weekday" | "tickInterval"
        ) {
            for v in split(rest, " ,\t") {
                self.add(
                    v,
                    if op == "tickInterval" {
                        "duration"
                    } else {
                        "date"
                    },
                );
            }
            return Some("calendar");
        }
        let (name, specs) = task?;
        if specs.trim().is_empty() {
            return None;
        }
        self.add(name, "name");
        let mut role = "task";
        for value in split(specs, ",") {
            let (kw, refs) = pair(value);
            match kw {
                "crit" | "active" | "done" | "vert" => (),
                "milestone" => role = "milestone",
                "after" | "until" => {
                    for key in refs.split_whitespace() {
                        self.add(key, "key");
                    }
                }
                _ if date(value) => self.add(value, "date"),
                _ if numeric(value) => self.number(value),
                _ => {
                    let amount = value.trim_end_matches(|c: char| c.is_ascii_alphabetic());
                    if numeric(amount)
                        && matches!(
                            &value[amount.len()..],
                            "ms" | "s" | "m" | "h" | "d" | "w" | "M" | "y"
                        )
                    {
                        self.add(amount, "duration");
                    } else if value
                        .chars()
                        .all(|c| c.is_alphanumeric() || "_.-".contains(c))
                    {
                        self.add(value, "key");
                    }
                }
            }
        }
        Some(role)
    }

    fn plant_task(&mut self, mut rest: &str) -> Option<&'static str> {
        let mut role = if rest.starts_with('[') || rest.to_ascii_lowercase().starts_with("then ") {
            if rest.contains(" happens ") {
                "milestone"
            } else if rest.contains("->") {
                "dependency"
            } else {
                "task"
            }
        } else {
            "calendar"
        };
        let mut first = true;
        while !rest.is_empty() {
            if rest.starts_with("[[") || rest.starts_with("%date(") {
                break;
            }
            if let Some(t) = rest.strip_prefix('[') {
                let (key, tail) = t.split_once(']')?;
                if !key.starts_with('#') {
                    self.add(key, if first { "name" } else { "key" });
                    first = false;
                }
                rest = tail;
            } else if let Some(t) = rest.strip_prefix('{') {
                let (resource, tail) = t.split_once('}')?;
                let (name, load) = resource.split_once(':').unwrap_or((resource, ""));
                self.add(name, "name");
                self.number(load.trim_end_matches('%'));
                rest = tail;
            } else {
                let at = rest.find(['[', '{']).unwrap_or(rest.len());
                let segment = rest[..at].split("%date(").next()?;
                let mut words = segment.split_whitespace().peekable();
                while let Some(word) = words.next() {
                    if word == "colored" && words.next_if_eq(&"in").is_some() {
                        if let Some(colors) = words.next() {
                            for color in colors.split('/') {
                                self.add(color, "color");
                            }
                        }
                    } else if date(word) {
                        self.add(word, "date");
                    } else if let Some(delta) =
                        word.strip_prefix("D+").or_else(|| word.strip_prefix("D-"))
                    {
                        if numeric(delta) {
                            self.add(delta, "duration");
                        }
                    } else if let Some(percent) = word.strip_suffix('%') {
                        self.number(percent);
                    } else if numeric(word) {
                        let next = words.peek().copied().unwrap_or("");
                        self.add(
                            word,
                            if matches!(
                                next,
                                "day" | "days" | "week" | "weeks" | "month" | "months" | "working"
                            ) {
                                "duration"
                            } else {
                                "number"
                            },
                        );
                    } else if word == "Separator" {
                        role = "separator";
                    }
                }
                rest = &rest[at..];
            }
        }
        Some(role)
    }

    fn mark(&mut self, s: &str) {
        let value = if let Some((lane, time)) = s.split_once('@') {
            self.add(lane, "key");
            time
        } else {
            s
        };
        let value = value.trim_start_matches(':');
        if date(value) {
            self.add(value, "date");
        } else if numeric(value) {
            self.number(value.trim_start_matches('+'));
        } else if let Some((name, offset)) = value
            .rsplit_once(['+', '-', '*'])
            .filter(|(_, n)| numeric(n))
        {
            self.add(name, "key");
            self.number(offset);
        } else {
            self.add(value, "key");
        }
    }

    fn timing(&mut self, s: &str) -> Option<&'static str> {
        let s = s.strip_prefix("compact ").unwrap_or(s);
        let (op, rest) = pair(s);
        if matches!(
            op,
            "clock" | "binary" | "concise" | "robust" | "analog" | "rectangle"
        ) {
            let mut tokens = split(rest, " \t").into_iter().filter(|v| !v.is_empty());
            let name = tokens.next()?;
            self.add(name, if name.starts_with('"') { "name" } else { "key" });
            while let Some(word) = tokens.next() {
                if word == "as" {
                    self.add(tokens.next()?, "key");
                } else {
                    self.number(word);
                }
            }
            return Some("signal");
        }
        if op == "scale" || rest.starts_with("ticks ") {
            for v in rest.split_whitespace() {
                self.number(v);
            }
            return Some("scale");
        }
        if op == "highlight" {
            let (start, tail) = rest.split_once(" to ")?;
            self.mark(start);
            self.mark(pair(tail).0);
            if let Some((_, label)) = tail.rsplit_once(" : ").or_else(|| {
                tail.split_once(':')
                    .filter(|(head, _)| head.contains('#') && !head.contains(';'))
            }) {
                self.add(label, "label");
            }
            return Some("interval");
        }
        if op == "note" {
            let (head, label) = rest.split_once(" : ")?;
            if let Some((_, lane)) = head.split_once(" of ") {
                self.add(lane, "key");
            }
            self.add(label, "label");
            return Some("note");
        }
        if let Some((from, to)) = s.split_once(" <-> ").or_else(|| s.split_once(" -> ")) {
            self.mark(from);
            let (target, label) = to.split_once(" : ").unwrap_or((to, ""));
            self.mark(target);
            self.add(label.trim_start_matches('{').trim_end_matches('}'), "label");
            return Some("message");
        }
        if op.starts_with('@') {
            self.mark(op);
            if let Some(key) = rest.strip_prefix("as ") {
                self.add(key.trim_start_matches(':'), "key");
            }
            return Some("mark");
        }
        let (verb, tail) = pair(rest);
        if !matches!(verb, "is" | "has") {
            return None;
        }
        self.mark(op);
        let (value, note) = outside(tail, ": ").unwrap_or((tail, ""));
        let base = outside(value, " #").map_or(value, |(v, _)| v).trim();
        if !matches!(base, "{-}" | "{hidden}") {
            let (state, alias) = outside(base, " as ").unwrap_or((base, ""));
            for entry in split(state.trim_start_matches('{').trim_end_matches('}'), ",") {
                self.add(entry, if numeric(entry) { "number" } else { "label" });
            }
            self.add(alias, "key");
        }
        self.add(note, "label");
        Some("state")
    }

    fn named_set(&mut self, op: &str, rest: &str) -> Option<&'static str> {
        let role = match op {
            "axis" => "axis",
            "curve" => "curve",
            "set" => "set",
            "union" => "union",
            "text" => "item",
            "max" | "min" => {
                self.number(rest);
                return Some("scale");
            }
            _ => return None,
        };
        let (names, values) = outside(rest, "{").unwrap_or((rest, ""));
        for entry in split(names, ",") {
            if let Some((key, label, size)) = bracket(entry) {
                self.add(key, "key");
                self.add(label, "name");
                self.number(size.trim_start_matches(':').trim());
            } else if let Some((key, size)) = entry.split_once(':') {
                self.add(key, "key");
                self.number(size.trim());
            } else {
                self.add(entry, "key");
            }
        }
        for value in split(values.trim_end_matches('}'), ",") {
            self.number(value);
        }
        Some(role)
    }

    fn wardley(&mut self, s: &str, op: &str, rest: &str) -> Option<&'static str> {
        let role = match op {
            "evolution" => {
                for stage in rest.split("->") {
                    let (name, width) = stage.split_once('@').unwrap_or((stage, ""));
                    for term in name.split('/') {
                        self.add(term, "name");
                    }
                    self.number(width.trim());
                }
                return Some("axis");
            }
            "evolve" => {
                let (name, to) = rest.rsplit_once(char::is_whitespace)?;
                self.add(name, "key");
                self.number(to);
                return Some("evolve");
            }
            "pipeline" => {
                self.add(rest.strip_suffix('{')?, "key");
                return Some("pipeline");
            }
            "component" => "component",
            "anchor" => "anchor",
            "note" => "note",
            "size" => "size",
            "accelerator" | "deaccelerator" => "force",
            "annotations" | "annotation" => "annotation",
            _ => {
                let (from, target) = s
                    .split_once(" -> ")
                    .or_else(|| s.split_once(" +> "))
                    .or_else(|| s.split_once(" +<> "))
                    .or_else(|| s.split_once(" +'"))?;
                self.add(from, "key");
                if let Some((caption, to)) = target.split_once("'> ") {
                    self.add(caption, "label");
                    self.add(to, "key");
                } else {
                    self.add(target, "key");
                }
                return Some("connection");
            }
        };
        let (name, points) = outside(rest, "[")?;
        if op == "annotation" {
            self.number(name.trim_end_matches(','));
        } else {
            self.add(name, "name");
        }
        for point in points.split('[') {
            let (coords, tail) = point.split_once(']')?;
            for v in split(coords, ",") {
                self.number(v);
            }
            if tail.trim_start().starts_with('"') {
                self.add(tail, "label");
            }
        }
        Some(role)
    }
}

pub(super) fn classify(family: &str, text: &str) -> Option<Record> {
    let family = family.trim_end_matches(':').trim_end_matches("-beta");
    if !matches!(
        family,
        "gantt"
            | "timing"
            | "xychart"
            | "chart"
            | "gitGraph"
            | "timeline"
            | "journey"
            | "sankey"
            | "packet"
            | "quadrantChart"
            | "pie"
            | "treemap"
            | "radar"
            | "venn"
            | "wardley"
            | "cynefin"
    ) {
        return None;
    }
    let s = outside(text, "%%")
        .map_or(text, |(body, _)| body)
        .trim()
        .trim_end_matches(';');
    if s.is_empty()
        || s.ends_with(':')
        || ["@start", "@end", "classDef ", "style ", "/'", "---"]
            .iter()
            .any(|p| s.starts_with(p))
        || s.starts_with(['!', '#', '\'', '<'])
    {
        return None;
    }
    let (op, rest) = pair(s);
    if rest == "{" && op != "pipeline" {
        return None;
    }
    let mut f = Fields {
        source: text,
        spans: vec![],
    };
    let role = match op.trim_end_matches(':').to_ascii_lowercase().as_str() {
        "fontcolor" | "markercolor" | "linecolor" | "backgroundcolor" => {
            if !rest
                .trim_start_matches('#')
                .chars()
                .all(|c| c.is_ascii_alphanumeric())
            {
                return None;
            }
            f.add(rest, "color");
            "style"
        }
        "fontsize" | "markersize" | "barwidth" | "linethickness" | "margin" | "padding" => {
            f.number(rest);
            "style"
        }
        "fontname" | "fontstyle" | "markershape" | "horizontalalignment" => {
            f.add(rest, "name");
            "style"
        }
        "title" | "caption" | "header" | "footer" | "mainframe" => {
            f.add(rest, "label");
            "title"
        }
        "section" => {
            f.add(rest, "name");
            "section"
        }
        "pie" if family == "pie" => {
            let (_, title) = s.split_once("title ")?;
            f.add(title, "label");
            "title"
        }
        _ => match family {
            "gantt" => f.gantt(s, op, rest)?,
            "timing" => f.timing(s)?,
            "chart" | "xychart" => f.series(op, rest)?,
            "gitGraph" => f.git(op, rest)?,
            "radar" | "venn" => f.named_set(op, rest)?,
            "wardley" => f.wardley(s, op, rest)?,
            "cynefin" => {
                if s.starts_with('"') {
                    f.add(s, "label");
                    "item"
                } else if matches!(
                    s,
                    "complex" | "complicated" | "clear" | "chaotic" | "confusion"
                ) {
                    "domain"
                } else {
                    let (_, label) = s.split_once(" : ")?;
                    f.add(label, "label");
                    "connection"
                }
            }
            "timeline" => {
                if !s.contains(':') {
                    return None;
                }
                for (i, value) in split(s, ":").into_iter().enumerate() {
                    f.add(
                        value,
                        if i != 0 {
                            "label"
                        } else if date(value) || numeric(value) {
                            "date"
                        } else {
                            "name"
                        },
                    );
                }
                "event"
            }
            "journey" => {
                let parts = split(s, ":");
                let [task, score, actors @ ..] = parts.as_slice() else {
                    return None;
                };
                if !numeric(score) {
                    return None;
                }
                f.add(task, "name");
                f.number(score);
                for group in actors {
                    for actor in split(group, ",") {
                        f.add(actor, "name");
                    }
                }
                "step"
            }
            "packet" => {
                let (bits, name) = s.split_once(':')?;
                for i in bits.trim().trim_start_matches('+').split('-') {
                    if !i.chars().all(|c| c.is_ascii_digit()) {
                        return None;
                    }
                    f.number(i);
                }
                f.add(name, "label");
                "packet"
            }
            "sankey" => {
                let cells = split(s, ",");
                let [from, to, weight] = cells.as_slice() else {
                    return None;
                };
                if !numeric(weight) {
                    return None;
                }
                f.add(from, "name");
                f.add(to, "name");
                f.number(weight);
                "flow"
            }
            "pie" | "treemap" => {
                if !s.starts_with('"') {
                    return None;
                }
                let base = outside(s, ":::").map_or(s, |(v, _)| v);
                let (name, num) = base
                    .rsplit_once(':')
                    .filter(|(_, v)| numeric(v.trim()))
                    .unwrap_or((base, ""));
                f.add(name, "name");
                f.number(num.trim());
                if family == "pie" {
                    "slice"
                } else if num.is_empty() {
                    "group"
                } else {
                    "item"
                }
            }
            "quadrantChart" => {
                if matches!(op, "x-axis" | "y-axis") {
                    for name in rest.split("-->") {
                        f.add(name, "label");
                    }
                    "axis"
                } else if op.starts_with("quadrant-") {
                    f.add(rest, "label");
                    "quadrant"
                } else {
                    let (head, values, _) = bracket(s)?;
                    f.add(head.strip_suffix(':')?.split(":::").next()?, "name");
                    for v in split(values, ",") {
                        f.number(v);
                    }
                    "point"
                }
            }
            _ => return None,
        },
    };
    f.spans.sort_unstable_by_key(|v| v.0);
    // Overlapping interpretations are ambiguous. Retain the first complete
    // literal while preserving the rest as unedited syntax.
    let mut end = 0;
    f.spans.retain(|&(a, b, _)| {
        if a < end {
            return false;
        }
        end = b;
        true
    });
    if f.spans.is_empty() && !matches!(role, "commit" | "domain") {
        return None;
    }
    Some((role, f.spans))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values<'a>(family: &str, row: &'a str) -> Vec<(&'static str, &'a str)> {
        let (_, fields) = classify(family, row).unwrap();
        let mut last = 0;
        fields
            .into_iter()
            .map(|(start, end, kind)| {
                assert!(start >= last && start < end);
                last = end;
                (kind, &row[start..end])
            })
            .collect()
    }

    #[test]
    fn schedules_keep_grammar_and_units_literal() {
        assert_eq!(
            values(
                "gantt",
                r#"  "매입: 확정" :crit, done, a1, after a2 b, 2.5d %% 보류"#
            ),
            [
                ("name", "매입: 확정"),
                ("key", "a1"),
                ("key", "a2"),
                ("key", "b"),
                ("duration", "2.5")
            ]
        );
        assert_eq!(
            values(
                "gantt",
                "  then [승인] as [go] on {이름:25%} starts at 2026-01-03 and lasts 3 days"
            ),
            [
                ("name", "승인"),
                ("key", "go"),
                ("name", "이름"),
                ("number", "25"),
                ("date", "2026-01-03"),
                ("duration", "3")
            ]
        );
        assert_eq!(
            values(
                "gantt",
                "[배포] starts at [검증]'s end and requires 2 weeks"
            ),
            [("name", "배포"), ("key", "검증"), ("duration", "2")]
        );
        assert_eq!(
            values("timing", "@12.5 as :active"),
            [("number", "12.5"), ("key", "active")]
        );
        assert_eq!(
            values("timing", "  bus@:start-3 -> io@+2 : 준비"),
            [
                ("key", "bus"),
                ("key", "start"),
                ("number", "3"),
                ("key", "io"),
                ("number", "2"),
                ("label", "준비")
            ]
        );
    }

    #[test]
    fn repeated_quoted_values_refer_to_their_own_occurrences() {
        assert_eq!(
            values("sankey", r#"  "여름, 물", "여름, ""물""", 42.75"#),
            [
                ("name", "여름, 물"),
                ("name", r#"여름, ""물"""#),
                ("number", "42.75")
            ]
        );
        assert_eq!(
            values("xychart-beta", r#" line "첫째" [5 "A,B",5 "A,B", -2] "#),
            [
                ("name", "첫째"),
                ("number", "5"),
                ("label", "A,B"),
                ("number", "5"),
                ("label", "A,B"),
                ("number", "-2")
            ]
        );
        assert_eq!(
            values("chart", r#"scatter "점" [(-1,0), (1,5)] #3498db"#),
            [
                ("name", "점"),
                ("number", "-1"),
                ("number", "0"),
                ("number", "1"),
                ("number", "5"),
                ("color", "#3498db")
            ]
        );
        assert_eq!(values("chart", "    FontSize 12"), [("number", "12")]);
        assert_eq!(values("chart", "    LineColor #abc"), [("color", "#abc")]);
        assert_eq!(
            values(
                "gitGraph:",
                r#"merge develop id:"A" tag: "RC 1" type: REVERSE"#
            ),
            [("key", "develop"), ("key", "A"), ("label", "RC 1")]
        );
        assert_eq!(classify("gitGraph", "commit"), Some(("commit", vec![])));
        let relation = "Cache +'예비'> Database";
        assert_eq!(classify("wardley-beta", relation).unwrap().0, "connection");
        assert_eq!(
            values("wardley-beta", relation),
            [("key", "Cache"), ("label", "예비"), ("key", "Database")]
        );
    }
    #[test]
    fn individual_chart_cells_do_not_include_formatting() {
        for (family, row, expected) in [
            ("packet", r#" +16: "바이트""#, vec!["16", "바이트"]),
            ("treemap-beta", r#" "심사": 12:::high "#, vec!["심사", "12"]),
            ("pie", r#"  "생산%%검증" : 30 "#, vec!["생산%%검증", "30"]),
            (
                "timeline",
                "2026 : 설계 : 검토",
                vec!["2026", "설계", "검토"],
            ),
            (
                "journey",
                "확정: 4: 대리, 팀장",
                vec!["확정", "4", "대리", "팀장"],
            ),
            (
                "radar-beta",
                r#"curve a["부서"]{3,7,2}"#,
                vec!["a", "부서", "3", "7", "2"],
            ),
            (
                "quadrantChart",
                "캠페인:::primary: [0.45, 0.9] radius: 25",
                vec!["캠페인", "0.45", "0.9"],
            ),
            (
                "venn-beta",
                r#"union A,B["공통"]:3"#,
                vec!["A", "B", "공통", "3"],
            ),
            (
                "wardley-beta",
                r#"component "데이터" [0.3, 0.2] label [-50, 10]"#,
                vec!["데이터", "0.3", "0.2", "-50", "10"],
            ),
            (
                "cynefin-beta",
                r#"complex --> complicated : "확인""#,
                vec!["확인"],
            ),
        ] {
            assert_eq!(
                values(family, row)
                    .iter()
                    .map(|(_, v)| *v)
                    .collect::<Vec<_>>(),
                expected,
                "{family}"
            );
        }
    }
    #[test]
    fn unsupported_lines_are_not_values_and_series_do_not_have_point_caps() {
        for row in [
            "",
            "%% ignored",
            "!include other",
            "@startgantt",
            "click id href \"https://invalid.test\"",
            "[broken",
        ] {
            assert!(classify("gantt", row).is_none());
        }
        assert_eq!(
            values("gantt", "[업무] links to [[https://invalid.test]]"),
            [("name", "업무")]
        );
        let row = format!("bar [{}]", vec!["3"; 2000].join(","));
        assert_eq!(values("chart", &row).len(), 2000);
    }
}
