//! Ordered JSON, indented key/value trees, file paths and cause diagrams.
use super::*;
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, SeqAccess, Visitor},
};
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
};

// serde_json::Value sorts map keys. Visit in document order, including equal
// keys, and keep scalar types distinct from their displayed representation.
enum Json {
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
    Value(String),
}
struct ReadJson;
impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(ReadJson)
    }
}
impl<'de> Visitor<'de> for ReadJson {
    type Value = Json;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON 값")
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut entries = vec![];
        while let Some(v) = seq.next_element()? {
            entries.push(v);
        }
        Ok(Json::Array(entries))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut entries = vec![];
        while let Some(v) = map.next_entry()? {
            entries.push(v);
        }
        Ok(Json::Object(entries))
    }
    fn visit_str<E>(self, s: &str) -> Result<Json, E> {
        Ok(Json::Value(serde_json::to_string(s).unwrap()))
    }
    fn visit_bool<E>(self, v: bool) -> Result<Json, E> {
        Ok(Json::Value(v.to_string()))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Json, E> {
        Ok(Json::Value(v.to_string()))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Json, E> {
        Ok(Json::Value(v.to_string()))
    }
    fn visit_f64<E>(self, v: f64) -> Result<Json, E> {
        Ok(Json::Value(v.to_string()))
    }
    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Value("null".into()))
    }
}

#[derive(Default)]
pub(crate) struct Row {
    pub source_row: usize,
    pub incomplete: bool,
    pub depth: usize,
    pub key: String,
    pub value: String,
    pub folder: bool,
    pub icon: Option<String>,
    pub emphasis: bool,
}
impl Row {
    fn new(depth: usize, key: &str, value: &str) -> Self {
        Self {
            depth,
            key: key.into(),
            value: value.into(),
            ..Default::default()
        }
    }
}
fn expand(key: &str, v: &Json, depth: usize, out: &mut Vec<Row>) -> Result<(), String> {
    if depth > 64 || out.len() > 2400 {
        return Err("JSON의 중첩 또는 항목 수가 너무 큽니다.".into());
    }
    let index = out.len();
    out.push(Row::new(depth, key, ""));
    match v {
        Json::Array(list) => {
            out[index].value = format!("[{}]", list.len());
            for (i, v) in list.iter().enumerate() {
                expand(&i.to_string(), v, depth + 1, out)?;
            }
        }
        Json::Object(entries) => {
            out[index].value = format!("{{{}}}", entries.len());
            for (k, v) in entries {
                expand(k, v, depth + 1, out)?;
            }
        }
        Json::Value(value) => out[index].value = value.clone(),
    }
    Ok(())
}

fn files(rows: &[&str], out: &mut Vec<Row>, partial: &mut bool) -> Result<(), String> {
    let mut paths = BTreeMap::new();
    let mut last = "";
    let mut note = false;
    for (source, raw) in rows.iter().enumerate() {
        let line = raw.trim();
        if line == "<note>" {
            note = true;
            continue;
        }
        if line == "</note>" {
            note = false;
            continue;
        }
        if note {
            paths
                .entry(last)
                .or_insert_with(|| (source, Vec::new()))
                .1
                .push((source, line));
            continue;
        }
        if line.starts_with('/') {
            last = line;
            paths.entry(last).or_insert_with(|| (source, Vec::new()));
        } else {
            *partial = true;
        }
    }
    if note {
        return Err("파일 주석을 닫아 주세요.".into());
    }
    let mut used = HashSet::new();
    for (name, (source, notes)) in paths {
        if name.is_empty() {
            for (index, note) in notes {
                out.push(Row {
                    source_row: index,
                    ..Row::new(0, "ⓘ", note)
                });
            }
            continue;
        }
        let parts: Vec<_> = name.split('/').filter(|v| !v.is_empty()).collect();
        let mut path = String::new();
        for (d, k) in parts.iter().enumerate() {
            if d > 64 || out.len() > 2400 {
                return Err("폴더 중첩 또는 항목 수를 확인하세요.".into());
            }
            path.push('/');
            path.push_str(k);
            if used.insert(path.clone()) {
                let mut row = Row::new(d, k, "");
                row.source_row = source;
                row.folder = d + 1 < parts.len() || name.ends_with('/');
                out.push(row);
            }
        }
        for (index, note) in notes {
            out.push(Row {
                source_row: index,
                ..Row::new(parts.len(), "ⓘ", note)
            });
        }
    }
    Ok(())
}

pub(crate) fn parse_rows(kind: &str, data: Vec<&str>) -> Result<(Vec<Row>, bool), String> {
    let mut partial = false;
    let mut rows = Vec::new();
    match kind {
        "json" => {
            let root = serde_json::from_str::<Json>(&data.join("\n"))
                .map_err(|e| format!("JSON 키·따옴표·괄호를 확인하세요. {}행", e.line()))?;
            expand("JSON", &root, 0, &mut rows)?;
        }
        "files" => files(&data, &mut rows, &mut partial)?,
        _ => {
            let mut stack = vec![];
            let mut counters = HashMap::new();
            for (line, raw) in data.into_iter().enumerate() {
                let first = rows.len();
                let mut incomplete = false;
                let s = raw
                    .trim_start_matches(['─', '└', '├', '│', ' ', '\t'])
                    .trim_end();
                let n = raw[..raw.len()
                    - raw
                        .trim_start_matches(['─', '└', '├', '│', ' ', '\t'])
                        .len()]
                    .chars()
                    .count();
                while stack.last().is_some_and(|&d| d >= n) {
                    stack.pop();
                }
                let depth = stack.len();
                stack.push(n);
                if depth > 128 {
                    return Err("계층이 너무 깊습니다.".into());
                }
                if kind == "yaml" {
                    let list = s == "-" || s.starts_with("- ");
                    let item = if list { s[1..].trim_start() } else { s };
                    let field = item.split_once(':').filter(|(_, value)| {
                        value.is_empty() || value.starts_with(char::is_whitespace)
                    });
                    if list {
                        let index = counters.entry(depth).or_insert(0);
                        rows.push(Row::new(
                            depth,
                            &format!("[{index}]"),
                            if field.is_none() { item } else { "" },
                        ));
                        *index += 1;
                    } else {
                        counters.retain(|&d, _| d < depth);
                    }
                    if let Some((k, v)) = field {
                        if list {
                            stack.push(n + 2);
                        }
                        let v = v.trim();
                        incomplete = v.starts_with(['|', '>', '&', '*', '[', '{', '!'])
                            || v.contains(" #")
                            || k.starts_with('&') && k.contains(' ');
                        rows.push(Row::new(
                            depth + usize::from(list),
                            k.trim().trim_matches('"'),
                            v.trim_matches('"'),
                        ));
                    } else if !list && !item.is_empty() {
                        incomplete = true;
                        rows.push(Row::new(depth, "•", item));
                    }
                } else {
                    let (s, note) = s.split_once(" ##").unwrap_or((s, ""));
                    let (s, icon) = s
                        .split_once(" icon(")
                        .map_or((s, None), |(head, v)| (head, v.strip_suffix(')')));
                    let (s, css) = s.split_once(" :::").unwrap_or((s, ""));
                    let label = s.trim().trim_matches('"');
                    let mut row = Row::new(depth, label.trim_end_matches('/'), note.trim());
                    row.folder = label.ends_with('/');
                    row.icon = icon.map(str::to_string);
                    row.emphasis = css == "highlight";
                    partial |= !css.is_empty() && !row.emphasis;
                    if !row.key.is_empty() {
                        rows.push(row);
                    }
                }
                for row in &mut rows[first..] {
                    row.source_row = line;
                    row.incomplete = incomplete;
                }
                partial |= incomplete;
            }
        }
    }
    if rows.is_empty() {
        return Err("계층 데이터가 없습니다.".into());
    }
    Ok((rows, partial))
}

#[derive(Default, Clone, Copy)]
struct Style<'a> {
    fg: Option<&'a str>,
    bg: Option<&'a str>,
    bold: bool,
    italic: bool,
}
pub(super) fn draw(kind: &str, lines: &[&str], header: &str) -> ResultSvg {
    let mut data = Vec::new();
    let mut partial = false;
    let mut title = "";
    let mut styles = HashMap::<&str, Style>::new();
    let mut style = None;
    let mut marked = HashMap::new();
    let mut row_indent = 26;
    let mut thickness = 2;
    let mut font_size = 14;
    let mut show_icons = kind == "files";
    let mut fg = "#203950";
    let mut line = "#bbcedc";
    for raw in header.lines().map(str::trim) {
        if raw.is_empty()
            || matches!(raw, "---" | "config:" | "treeView:" | "themeVariables:")
            || raw.starts_with("%%")
        {
            continue;
        }
        let Some((key, value)) = raw.split_once(':') else {
            partial = true;
            continue;
        };
        let v = value.trim().trim_matches(['\'', '"']);
        match key {
            "title" => title = v,
            "showIcons" if matches!(v, "true" | "false") => show_icons = v == "true",
            "labelColor" if paint(v).is_some() => fg = v,
            "lineColor" if paint(v).is_some() => line = v,
            "lineThickness" | "rowIndent" | "labelFontSize" => {
                let n = v
                    .trim_end_matches("px")
                    .parse::<i32>()
                    .map_err(|_| "트리 크기 설정을 확인하세요.")?;
                match key {
                    "lineThickness" if (1..=16).contains(&n) => thickness = n,
                    "rowIndent" if (10..=512).contains(&n) => row_indent = n,
                    "labelFontSize" if (8..=28).contains(&n) => font_size = n,
                    _ => partial = true,
                }
            }
            _ => partial = true,
        }
    }
    for &raw in lines {
        let s = raw.trim();
        if s == "<style>" {
            style = Some("");
            continue;
        }
        if s == "</style>" {
            style = None;
            continue;
        }
        if let Some(current) = style {
            if s == "}" {
                style = Some("");
                continue;
            }
            if let Some(key) = s.strip_suffix('{') {
                style = Some(key.trim().trim_start_matches('.'));
                continue;
            }
            let st = styles.entry(current).or_default();
            let (prop, v) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
            match prop.to_ascii_lowercase().as_str() {
                "backgroundcolor" if paint(v).is_some() => st.bg = Some(v),
                "fontcolor" if paint(v).is_some() => st.fg = Some(v),
                "fontstyle" if v == "italic" => st.italic = true,
                "fontstyle" if v == "bold" => st.bold = true,
                _ => partial = true,
            }
            if matches!(current, "" | "node" | "jsonDiagram" | "yamlDiagram") {
                partial = true;
            }
            continue;
        }
        if let Some(t) = s.strip_prefix("title ") {
            title = t;
            continue;
        }
        if let Some(path) = s.strip_prefix("#highlight ") {
            let (path, style) = path
                .split_once("<<")
                .map_or((path, "highlight"), |(p, c)| (p, c.trim_end_matches(">>")));
            let segments = path
                .split('/')
                .map(|k| k.trim().trim_matches('"').to_string())
                .collect::<Vec<_>>();
            marked.insert(segments, style);
            continue;
        }
        if s.starts_with(['!', '#']) {
            partial |= kind != "yaml" || s.starts_with('!');
            continue;
        }
        data.push(raw);
    }
    if style.is_some() {
        return Err("스타일 블록을 닫아 주세요.".into());
    }
    let (rows, tree_partial) = parse_rows(kind, data)?;
    partial |= tree_partial;
    if kind == "ishikawa" {
        return fish(&rows, partial);
    }
    let mut p = Page::default();
    let mut parents = vec![];
    let mut path = Vec::<String>::new();
    let mut y = 30;
    if !title.is_empty() {
        p.label(20, y, title, fg);
        y += 38;
    }
    let col = rows
        .iter()
        .map(|r| r.depth as i32 * row_indent + measure(&r.key) * font_size / 14)
        .max()
        .unwrap()
        + 100;
    let mut matches = HashSet::new();
    for (i, row) in rows.iter().enumerate() {
        let x = 28 + row.depth as i32 * row_indent;
        parents.truncate(row.depth);
        if let Some(&(u, v)) = parents.last() {
            write!(p.body,r#"<path d="M{u} {}V{y}H{}" stroke="{line}" stroke-width="{thickness}" fill="none"/>"#,v+6,x-6).unwrap();
        }
        if !(kind == "json" && i == 0) {
            path.truncate(row.depth.saturating_sub(usize::from(kind == "json")));
            path.push(row.key.trim_matches(['[', ']']).to_string());
        }
        let marked_style = marked.get(&path);
        if marked_style.is_some() {
            matches.insert(path.clone());
        }
        let st = marked_style
            .and_then(|k| styles.get(k))
            .copied()
            .unwrap_or_default();
        let highlighted = marked_style.is_some() || row.emphasis;
        let color = st.fg.unwrap_or(fg);
        if highlighted {
            p.rect(
                x + 11,
                y - 15,
                (measure(&row.key) * font_size / 14 + 22).max(35),
                31,
                st.bg.unwrap_or("#ffedb4"),
                "#d3a245",
            );
        }
        let folder = row.folder || rows.get(i + 1).is_some_and(|r| r.depth > row.depth);
        let icon = row
            .icon
            .as_deref()
            .unwrap_or(if folder { "folder" } else { "file" });
        if (show_icons || row.icon.is_some()) && icon != "none" {
            if let Some((name, path)) = icons::ICONS.iter().copied().find(|(n, _)| *n == icon) {
                p.icon(x - 9, y - 8, name, path, PALETTE[row.depth % 6]);
            } else {
                partial = true;
                p.circle(x, y, 5, PALETTE[row.depth % 6]);
            }
        } else {
            p.circle(x, y, 5, PALETTE[row.depth % 6]);
        }
        write!(
            p.body,
            r#"<g font-size="{font_size}" font-weight="{}" font-style="{}">"#,
            if st.bold { 700 } else { 500 },
            if st.italic { "italic" } else { "normal" }
        )
        .unwrap();
        let key = if row.key.is_empty() { "\"\"" } else { &row.key };
        p.plain_label(x + 18, y + 5, key, color);
        p.bound(x + 18 + measure(key) * font_size / 14, y + 9);
        p.body.push_str("</g>");
        let value = &row.value;
        partial |= [key, value].iter().any(|v| {
            ["**", "~~", "__", "<color:", "<b>", "//", "--"]
                .iter()
                .any(|m| v.contains(m))
        });
        if !value.is_empty() {
            p.rect(
                col - 7,
                y - 15,
                measure(value) + 20,
                30,
                if highlighted {
                    st.bg.unwrap_or("#ffedb4")
                } else {
                    "#eff9f6"
                },
                "#d1ede6",
            );
            p.plain_label(col, y + 5, value, st.fg.unwrap_or("#0a7067"));
        }
        parents.push((x, y));
        y += 37;
    }
    partial |= matches.len() != marked.len();
    p.finish(if partial{"계층과 값을 표시했습니다. 해석할 수 없는 스타일·아이콘·참조 또는 서식은 적용하지 않았습니다."}else{""})
}

fn fish(rows: &[Row], mut partial: bool) -> ResultSvg {
    let mut p = Page::default();
    let mut groups = vec![];
    for row in &rows[1..] {
        if row.depth == 0 {
            groups.push((row, Vec::new()));
        } else if let Some((_, causes)) = groups.last_mut() {
            causes.push(row);
        } else {
            partial = true;
        }
    }
    if groups.is_empty() {
        return Err("원인 분류가 필요합니다.".into());
    }
    let axis = groups
        .iter()
        .map(|(_, causes)| causes.len() as i32 * 32 + 85)
        .max()
        .unwrap();
    let mut x = 32;
    for (i, (name, causes)) in groups.iter().enumerate() {
        let direction = if i % 2 == 0 { -1 } else { 1 };
        let w = causes
            .iter()
            .chain([name])
            .map(|c| measure(&c.key) + c.depth as i32 * 18)
            .max()
            .unwrap()
            + 80;
        let top = axis + direction * (causes.len() as i32 * 32 + 36);
        let end = x + w;
        p.line(end - 38, top, end, axis, PALETTE[i % 6]);
        p.label(x, top + 4, &name.key, PALETTE[i % 6]);
        for (j, c) in causes.iter().enumerate() {
            let y = top - direction * 32 * (j as i32 + 1);
            let right = end - 38 + 38 * (j as i32 + 1) / (causes.len() as i32 + 1);
            let left = x + c.depth as i32 * 18;
            p.line(left, y, right, y, "#89adbe");
            p.label(left, y - 5, &c.key, "#243b53");
        }
        x = end + 18;
    }
    p.line(12, axis, x, axis, "#193650");
    p.rect(
        x,
        axis - 22,
        measure(&rows[0].key) + 32,
        44,
        "#ddf6f0",
        "#158173",
    );
    p.label(x + 16, axis + 5, &rows[0].key, "#134c52");
    p.finish(if partial {
        "일부 원인 분류를 연결하지 못했습니다."
    } else {
        ""
    })
}
