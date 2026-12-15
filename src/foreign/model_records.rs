//! Non-chart records. Fields are always slices of the original physical
//! line; delimiters, operators, escapes and resource locations stay literal.
use super::flow::{outside, shaped};
type Record = (&'static str, Vec<(usize, usize, &'static str)>);

struct Fields<'a> {
    line: &'a str,
    spans: Vec<(usize, usize, &'static str)>,
}

fn quoted(s: &str) -> Option<(&str, &str)> {
    let quote = s.chars().next()?;
    if !matches!(quote, '"' | '\'' | '`') {
        return None;
    }
    let inner = s.get(1..)?;
    let mut escaped = false;
    for (i, c) in inner.char_indices() {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return Some((&inner[..i], &inner[i + 1..]));
        }
    }
    None
}

// Return slices between separators, keeping commas and colons inside strings.
fn parts<'a>(mut s: &'a str, delimiters: &'a str) -> impl Iterator<Item = &'a str> {
    std::iter::from_fn(move || {
        if s.is_empty() {
            return None;
        }
        let original = s;
        let mut word = false;
        while let Some(c) = s.chars().next() {
            if !word && matches!(c, '\'' | '"' | '`') {
                let (_, tail) = quoted(s)?;
                s = tail;
                continue;
            }
            if delimiters.contains(c) {
                let piece = &original[..original.len() - s.len()];
                s = &s[c.len_utf8()..];
                return Some(piece.trim());
            }
            word = c.is_alphanumeric();
            s = &s[c.len_utf8()..];
        }
        Some(original.trim())
    })
}

fn head(s: &str) -> (&str, &str) {
    let (word, tail) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    (word, tail.trim())
}

fn listed(token: &str, vocabulary: &str) -> bool {
    vocabulary
        .split_ascii_whitespace()
        .any(|word| word == token)
}

fn symbol(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
        && s.chars().all(|c| c.is_alphanumeric() || "._-".contains(c))
}

impl Fields<'_> {
    fn put(&mut self, value: &str, kind: &'static str) {
        let v = value.trim();
        if v.is_empty()
            || v.chars().count() > 200
            || v.chars().any(char::is_control)
            || v.contains("://")
            || v.contains("[[")
            || v.contains("]]")
            || v.contains("%%")
            || v.contains('\\')
            || v.contains("<img:")
            || ["javascript:", "data:", "file:"]
                .iter()
                .any(|prefix| v.starts_with(prefix))
        {
            return;
        }
        if let Some(span) = self.line.as_bytes().subslice_range(v.as_bytes()) {
            self.spans.push((span.start, span.end, kind));
        }
    }

    fn scalar(&mut self, raw: &str, kind: &'static str) {
        let raw = raw.trim();
        if let Some((s, "")) = quoted(raw) {
            if s.contains(['<', '>']) {
                self.caption(s);
            } else {
                self.put(s, kind);
            }
        } else if raw.starts_with(['"', '\'', '`', '$', '%', '!'])
            || raw.contains(['{', '}', '[', ']', '<', '>'])
        {
            // An incomplete string or expression is not a plain scalar.
        } else if raw.parse::<f64>().is_ok_and(f64::is_finite) {
            self.put(raw, "number");
        } else if raw.starts_with('#') && symbol(&raw[1..]) {
            self.put(raw, "color");
        } else if matches!(raw, "true" | "false") {
            self.put(raw, "boolean");
        } else if !matches!(raw, "null" | "~" | "|" | ">") {
            self.put(raw, kind);
        }
    }

    fn caption(&mut self, raw: &str) {
        let raw = raw.trim();
        let raw = quoted(raw)
            .filter(|(_, tail)| tail.is_empty())
            .map_or(raw, |(value, _)| value);
        if raw.contains("://") || raw.contains("[[") || raw.contains("{{") || raw.contains('%') {
            return;
        }
        for line in raw.split("\\n") {
            let mut rest = line.trim();
            while !rest.is_empty() {
                let (before, tag) = rest.split_once('<').unwrap_or((rest, ""));
                if !before.contains(['>', '{', '}', '$']) {
                    let mut start = 0;
                    for (pos, ch) in before.char_indices() {
                        if pos >= start
                            && matches!(ch, '*' | '_' | '/' | '~' | '"' | '-' | '`')
                            && before[pos + 1..].starts_with(ch)
                        {
                            self.put(&before[start..pos], "label");
                            start = pos + 2;
                        }
                    }
                    self.put(before[start..].trim_matches('`'), "label");
                }
                let Some((tag, tail)) = tag.split_once('>') else {
                    break;
                };
                if let Some(icon) = tag.strip_prefix(':').and_then(|v| v.strip_suffix(':'))
                    && symbol(icon)
                {
                    self.put(icon, "icon");
                } else if let Some((_, scale)) = tag
                    .strip_prefix('$')
                    .and_then(|v| v.strip_suffix('}'))
                    .and_then(|v| v.split_once("{scale="))
                    && scale.parse::<f64>().is_ok_and(f64::is_finite)
                {
                    self.put(scale, "number");
                }
                rest = tail;
            }
        }
    }

    fn properties(&mut self, s: &str, data: bool) {
        for part in parts(s.trim_end_matches(';'), ",{}[]") {
            let mut pair = parts(part, if data { ":" } else { ":=" });
            let Some(first) = pair.next() else {
                continue;
            };
            match (pair.next(), pair.next()) {
                (Some(value), None) => {
                    if data {
                        self.scalar(first, "key");
                    }
                    self.scalar(value, if data { "value" } else { "property" });
                }
                (None, _) if data && part.ends_with(':') => self.scalar(first, "key"),
                (None, _) if data => self.scalar(first, "value"),
                _ => (),
            }
        }
    }

    fn strings(&mut self, mut text: &str) {
        while let Some(i) = text.find('"') {
            let Some((value, tail)) = quoted(&text[i..]) else {
                break;
            };
            self.caption(value);
            text = tail;
        }
    }

    fn finish(mut self, role: &'static str) -> Record {
        self.spans.sort_by_key(|v| v.0);
        let mut end = 0;
        self.spans.retain(|&(a, b, _)| {
            if a < end {
                return false;
            }
            end = b;
            true
        });
        (role, self.spans)
    }

    fn grammar(&mut self, mut text: &str) {
        if let Some((lhs, rhs)) = text.split_once('=').or_else(|| text.split_once("<-"))
            && symbol(lhs.trim())
        {
            self.put(lhs, "name");
            text = rhs;
        }
        while !text.is_empty() {
            if let Some(comment) = text.strip_prefix("(*") {
                let Some((_, tail)) = comment.split_once("*)") else {
                    return;
                };
                text = tail;
            } else if text.starts_with(['\'', '"']) {
                let Some((terminal, tail)) = quoted(text) else {
                    break;
                };
                self.put(terminal, "literal");
                text = tail;
            } else {
                let Some(next) = text.chars().next() else {
                    break;
                };
                text = &text[next.len_utf8()..];
            }
        }
    }

    fn pattern(&mut self, mut s: &str) {
        while let Some(c) = s.chars().next() {
            if let Some(after) = s.strip_prefix("\\Q") {
                let Some((literal, tail)) = after.split_once("\\E") else {
                    break;
                };
                self.put(literal, "literal");
                s = tail;
            } else if let Some(escape) = s.strip_prefix('\\') {
                let Some(kind) = escape.chars().next() else {
                    break;
                };
                s = &escape[kind.len_utf8()..];
                if matches!(kind, 'p' | 'P' | 'x' | 'u') && s.starts_with('{') {
                    let Some((_, tail)) = s.split_once('}') else {
                        break;
                    };
                    s = tail;
                } else if kind == 'u' || kind == 'x' || kind.is_ascii_digit() {
                    s = s.trim_start_matches(|c: char| c.is_ascii_hexdigit());
                }
            } else if let Some(inner) = s.strip_prefix('{') {
                let Some((range, tail)) = inner.split_once('}') else {
                    break;
                };
                for n in range
                    .split(',')
                    .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
                {
                    self.put(n, "number");
                }
                s = tail;
            } else if c.is_alphanumeric() {
                let tail = s.trim_start_matches(char::is_alphanumeric);
                self.put(&s[..s.len() - tail.len()], "literal");
                s = tail;
            } else {
                s = &s[c.len_utf8()..];
            }
        }
    }

    fn widget(&mut self, s: &str) {
        for raw in parts(s, "|") {
            let raw = raw
                .trim_start_matches(['{', '+', '='])
                .trim_end_matches('}')
                .trim();
            let raw = ["[X]", "[x]", "[]", "[ ]", "(X)", "(x)", "()", "( )"]
                .iter()
                .find_map(|p| raw.strip_prefix(p))
                .unwrap_or(raw)
                .trim();
            if let Some(items) = raw.strip_prefix('^').and_then(|v| v.strip_suffix('^')) {
                for item in items.split("^^") {
                    self.caption(item);
                }
            } else if let Some(button) = raw.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                self.caption(button);
            } else if let Some((value, "")) = quoted(raw) {
                self.put(value, "value");
            } else if raw.chars().any(char::is_alphanumeric) && !raw.starts_with(['#', '$']) {
                self.caption(raw);
            }
        }
    }

    fn tree(&mut self, s: &str) {
        let name = s
            .trim_start_matches(['│', '├', '└', '─', ' ', '\t', '*', '+', '-', '_', '#', ':'])
            .trim_start();
        let (name, tag) = name.split_once(" ##").unwrap_or((name, ""));
        self.caption(tag);
        let name = [" :::", " icon(", " <<", " as "]
            .iter()
            .filter_map(|t| name.find(t))
            .min()
            .map_or(name, |i| &name[..i]);
        let name = name.trim_end_matches(['/', ';']);
        if let Some(i) = name.find(['[', '(', '{'])
            && let Some((_, label, _)) = shaped(&name[i..])
        {
            self.caption(label);
        } else if let Some(value) = name.strip_prefix('/').and_then(|p| p.rsplit('/').next()) {
            self.caption(value);
        } else {
            self.caption(name);
        }
    }
}

fn relation(s: &str) -> bool {
    [
        "->", "<-", "--", "..>", "<..", "..|", "|..", "-left-", "-right-", "-up-", "-down-", "-[",
        " - ", "-1-", "-N-", "=N=", "-(", " .> ", " .up.", " .down.", "-//", "-\\\\", "==>",
    ]
    .iter()
    .any(|op| s.contains(op))
}

impl Fields<'_> {
    fn flow(&mut self, s: &str) {
        // Reuse the renderer's bracket handling, so a quoted ']' or arrow in a
        // name cannot turn into an extra shape or edge label.
        let mut rest = s;
        while let Some(i) = rest.find(['[', '(', '{', '|']) {
            let part = &rest[i..];
            if rest[..i].ends_with('@') && part.starts_with('{') {
                let Some((meta, tail)) = outside(&part[1..], "}") else {
                    break;
                };
                self.properties(meta, false);
                rest = tail;
            } else if let Some(after) = part.strip_prefix('|') {
                let Some((label, tail)) = outside(after, "|") else {
                    break;
                };
                self.caption(label);
                rest = tail;
            } else if let Some((_, label, tail)) = shaped(part) {
                if !matches!(label, "*" | "H" | "H+") && !rest[..i].ends_with("-") {
                    self.caption(label);
                }
                rest = tail;
            } else {
                break; // Unclosed shape. Do not scan the same tail again.
            }
        }
        for (start, end) in [("-- ", " -->"), ("-. ", " .->"), ("== ", " ==>")] {
            if let Some((_, rhs)) = outside(s, start)
                && let Some((caption, _)) = outside(rhs, end)
            {
                self.caption(caption);
            }
        }
    }

    fn declaration(&mut self, s: &str, mermaid: bool) {
        let mut s = s.trim_end_matches(['{', ';']).trim();
        if let Some((name, _)) = outside(s, ":::") {
            s = name.trim();
        }
        if let Some((prefix, meta)) = outside(s, "@{") {
            if let Some((args, tail)) = outside(meta, "}") {
                self.properties(args, false);
                if let Some(label) = tail.trim().strip_prefix("as ") {
                    self.caption(label);
                }
            }
            s = prefix;
        }
        if let Some((prefix, _)) = outside(s, "<<") {
            s = prefix.trim();
        }
        if let Some((left, right)) = outside(s, " as ") {
            if mermaid || right.trim().starts_with('"') {
                self.caption(right);
            } else {
                self.caption(left);
            }
        } else if let Some((name, _)) = quoted(s) {
            self.caption(name);
        } else if let Some(i) = s.find(['[', '('])
            && let Some((_, label, _)) = shaped(&s[i..])
        {
            if let Some(name) = label.strip_prefix('$').filter(|n| symbol(n)) {
                self.put(name, "name");
            } else {
                self.caption(label);
            }
        } else {
            let (name, rest) = head(s);
            let name = name.trim_matches(':');
            if symbol(name) && !name.is_empty() {
                self.put(name, "name");
            }
            if let Some(description) = rest.strip_prefix(':') {
                self.caption(description);
            }
        }
    }

    fn member(&mut self, s: &str) {
        let s = s.trim_start_matches(['+', '-', '#', '~', '*']).trim();
        let s = s.split_once("<<").map_or(s, |p| p.0).trim();
        let (base, args) = s.split_once('(').unwrap_or((s, ""));
        let (name, ty) = base.split_once(':').unwrap_or((base, ""));
        if let Some(field) = name.split_whitespace().last().filter(|x| symbol(x)) {
            self.put(field, "name");
        }
        if symbol(ty.trim()) {
            self.put(ty, "type");
        }
        if let Some((args, _)) = args.split_once(')') {
            for arg in args.split(',') {
                if let Some(value) = arg.split_whitespace().last().filter(|s| symbol(s)) {
                    self.put(value, "property");
                }
            }
        }
    }

    fn parse(&mut self, family: &str, s: &str) -> Option<&'static str> {
        let (word, tail) = head(s);
        let key = word.trim_end_matches([':', ';']).to_ascii_lowercase();
        let word = key.as_str();
        if s.is_empty()
            || s.chars()
                .all(|c| c.is_whitespace() || "{}[]();,|".contains(c))
            || s.contains(['\n', '\r'])
            || s == family
            || s.starts_with("@start")
            || s.starts_with("@end")
            || s.starts_with("%%")
            || s.starts_with("/'")
            || s.starts_with("'/")
            || (s.starts_with('\'') && family != "ebnf")
            || s.starts_with("// ")
            || matches!(
                s,
                "end"
                    | "stop"
                    | "start"
                    | "endif"
                    | "endwhile"
                    | "endfork"
                    | "repeat"
                    | "fork"
                    | "fork again"
                    | "split"
                    | "split again"
                    | "endnote"
                    | "endlegend"
                    | "@return"
                    | "@reply"
                    | "left to right direction"
                    | "top to bottom direction"
                    | "listsprite"
                    | "colors"
                    | "---"
                    | "end note"
                    | "end legend"
                    | "end title"
                    | "end box"
                    | "end fork"
                    | "end group"
                    | "end split"
                    | "end ref"
            )
            || listed(
                word,
                "direction flowchart graph block agentflow agentflow-beta swimlane-beta nwdiag \
                sprite url",
            )
            || s.starts_with('<') && s.ends_with('>') && !s.contains("->") && !s.contains("</")
            || (s.len() > 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        {
            return None;
        }
        if s.starts_with("<svg") || s.starts_with("</") || s.contains("<script") {
            return None;
        }
        if let Some(role) = self.common(s, word, tail) {
            return Some(role);
        }
        if s.starts_with('!') {
            return None;
        }
        if let Some(role) = self.data(family, s, word, tail) {
            return Some(role);
        }
        if !s.chars().any(char::is_alphanumeric) {
            return None;
        }
        self.behavior(family, s, word, tail)
            .or_else(|| self.relationship(family, s, word, tail))
            .or_else(|| self.element(family, s, word, tail))
    }

    fn common(&mut self, s: &str, word: &str, tail: &str) -> Option<&'static str> {
        if listed(
            word,
            "title caption header footer acctitle accdescr mainframe newpage",
        ) && tail != "{"
        {
            self.caption(tail);
            return Some("caption");
        }
        if s.starts_with('!') {
            if matches!(word, "!pragma" | "!option" | "!define" | "!theme") {
                let (key, value) = head(tail);
                if symbol(key) {
                    self.put(key, "key");
                }
                self.scalar(value, "property");
            } else if word.starts_with("!include") || word == "!import" {
                return Some("directive");
            } else if matches!(word, "!procedure" | "!function") {
                if let Some((_, params)) = tail.split_once('(')
                    && let Some((params, _)) = params.rsplit_once(')')
                {
                    for param in parts(params, ",") {
                        if let Some((_, value)) = param.split_once('=')
                            && quoted(value.trim()).is_some()
                        {
                            self.scalar(value, "value");
                        }
                    }
                }
            } else if let Some((_, rhs)) = s.split_once('=') {
                let value = rhs.trim();
                if symbol(value) || quoted(value).is_some() {
                    self.scalar(value, "value");
                }
            } else if matches!(
                word,
                "!return" | "!if" | "!else" | "!endif" | "!endfunction" | "!endprocedure"
            ) {
                // Directives are records but never expose code or resources as values.
            } else {
                return None;
            }
            return Some("directive");
        }
        if matches!(word, "note" | "hnote" | "rnote" | "floating" | "ref") {
            if let Some((_, label)) = outside(tail, ":") {
                self.caption(label);
            } else {
                self.strings(tail);
            }
            return Some("note");
        }
        if matches!(
            word,
            "skinparam" | "skinparamlocked" | "scale" | "colors" | "skin"
        ) {
            let (key, value) = head(tail);
            if matches!(word, "scale" | "colors") {
                self.scalar(key, "property");
            } else if value != "{" {
                self.scalar(value, "property");
            }
            return Some("style");
        }
        if matches!(word, "classdef" | "style" | "linkstyle") {
            let (_, props) = head(tail);
            self.properties(props, false);
            return Some("style");
        }
        if (word.ends_with("color")
            || word.ends_with("fontsize")
            || listed(
                word,
                "fontname fontstyle linethickness linestyle roundcorner padding margin \
                horizontalalignment shadowing minimumwidth maximumwidth fontsize \
                stereotypefontname nodesep ranksep",
            ))
            && !tail.is_empty()
            && tail != "{"
        {
            self.scalar(tail.trim_end_matches(';'), "property");
            return Some("style");
        }
        if matches!(word, "click" | "link" | "links" | "callback") {
            if let Some((_, tooltip)) = tail.rsplit_once(" \"")
                && let Some(label) = tooltip.strip_suffix('"')
                && !label.contains("://")
                && tail.matches('"').count() >= 4
            {
                self.caption(label);
            }
            return Some("link");
        }
        None
    }

    fn data(&mut self, family: &str, s: &str, word: &str, tail: &str) -> Option<&'static str> {
        if family == "json" || s.starts_with('"') && s.contains("\":") {
            if s.starts_with(['{', '[', '"', '-'])
                || s.as_bytes().first().is_some_and(u8::is_ascii_digit)
                || matches!(s.trim_end_matches(','), "true" | "false" | "null")
            {
                self.properties(s, true);
                return Some("json");
            }
            return None;
        }
        if family == "yaml" {
            let s = s.strip_prefix("- ").unwrap_or(s);
            self.properties(s.split_once(" #").map_or(s, |p| p.0), true);
            return Some("yaml");
        }
        if family == "regex" {
            self.pattern(s);
            return Some("pattern");
        }
        if family == "ebnf" || family.starts_with("railroad") {
            if s.starts_with("(*") && s.ends_with("*)") {
                return None;
            }
            self.grammar(s);
            return Some("production");
        }
        if matches!(family, "math" | "latex") || s.contains("<latex>") && s.contains("</latex>") {
            for n in s
                .split(|c: char| !c.is_ascii_digit())
                .filter(|n| !n.is_empty())
            {
                self.put(n, "number");
            }
            return Some("formula");
        }
        if !s.chars().any(char::is_alphanumeric) {
            return None;
        }
        if word == "emoji" && tail.bytes().all(|c| c.is_ascii_digit()) {
            self.put(tail, "number");
            return Some("emoji");
        }
        if family == "erDiagram"
            && let Some((label, "")) = quoted(s)
        {
            self.caption(label);
            return Some("entity");
        }
        if s.contains("<sub>") || s.contains("<sup>") {
            self.caption(s.trim_end_matches(';'));
            return Some("markup");
        }
        if family == "salt" {
            if s.starts_with('{') && !s.contains(['|', '"', '[']) {
                return None;
            }
            self.widget(s);
            return Some("widget");
        }
        if family == "files" && s.starts_with('/') {
            self.tree(s);
            return Some("file");
        }
        if matches!(word, "tf" | "timeframe" | "rf" | "readframe") && family == "eventmodeling" {
            let (index, tail) = head(tail);
            let (_, tail) = head(tail);
            let (name, attrs) = head(tail);
            self.scalar(index, "number");
            if symbol(name) {
                self.put(name, "name");
            }
            if attrs.starts_with('{') {
                self.properties(attrs, true);
            }
            return Some("event");
        }
        if family == "nwdiag" {
            if matches!(word, "network" | "group") {
                self.declaration(tail, false);
                return Some("network");
            }
            let (id, props) = s.split_once('[').unwrap_or(("", s));
            if symbol(id.trim()) {
                self.put(id, "name");
            }
            if props.contains('=') {
                self.properties(props, false);
            } else if symbol(s.trim_end_matches(';')) {
                self.put(s.trim_end_matches(';'), "name");
            }
            return Some("host");
        }
        if matches!(family, "creole" | "files")
            || (s.starts_with('|') || s.starts_with("<#"))
                && s.ends_with('|')
                && family != "activity"
        {
            if s.contains('|') {
                self.widget(s);
            } else {
                self.caption(s.trim_start_matches(['*', '#', '=']));
            }
            return Some("markup");
        }
        if matches!(
            family,
            "activity" | "sequence" | "usecase" | "component" | "class" | "state"
        ) && (s.starts_with(['*', '#']) && s.trim_start_matches(['*', '#']).starts_with(' ')
            || s.starts_with("<b>")
            || s.starts_with("<i>")
            || ["**", "__", "//", "~~", "\"\"", " <b>", " <i>", " <u>"]
                .iter()
                .any(|mark| s.contains(mark))
                && !s.contains("://")
                && !s.contains([':', '[', ']', '('])
                && !relation(s))
        {
            self.caption(s.trim_start_matches(['*', '#']));
            return Some("markup");
        }
        None
    }

    fn behavior(&mut self, family: &str, s: &str, word: &str, tail: &str) -> Option<&'static str> {
        let sequence = matches!(family, "sequence" | "sequenceDiagram" | "zenuml");
        if family == "zenuml" && word == "new" {
            let name = tail.split('(').next()?.trim();
            if symbol(name) {
                self.put(name, "name");
            }
            return Some("create");
        }
        if matches!(family, "block" | "block-beta")
            && !relation(s)
            && s.split_whitespace()
                .all(|id| symbol(id) || id.starts_with("space:"))
        {
            for id in s
                .split_whitespace()
                .filter(|id| *id != "space" && !id.starts_with("space:"))
            {
                self.put(id, "name");
            }
            return Some("block");
        }
        if matches!(
            word,
            "participant"
                | "actor"
                | "actor/"
                | "boundary"
                | "control"
                | "collections"
                | "entity"
                | "database"
                | "queue"
                | "create"
                | "@actor"
                | "@database"
        ) && sequence
        {
            let tail = if word == "create" { head(tail).1 } else { tail };
            self.declaration(tail, family != "sequence");
            return Some("participant");
        }
        if sequence
            && listed(
                word,
                "alt opt loop else par and break critical option group box rect return delay",
            )
        {
            let label = if tail.starts_with('#') {
                head(tail).1
            } else {
                tail
            };
            if let Some(channels) = label.strip_prefix("rgb(") {
                if let Some((rgb, _)) = channels.split_once(')') {
                    for n in rgb.split(',') {
                        self.scalar(n, "number");
                    }
                }
            } else {
                self.caption(label.trim_matches(['[', ']', '{']));
            }
            return Some("frame");
        }
        if sequence
            && matches!(
                word,
                "activate" | "deactivate" | "destroy" | "autonumber" | "hide" | "show"
            )
        {
            for item in tail
                .split_whitespace()
                .filter(|s| s.starts_with('#') || s.parse::<usize>().is_ok())
            {
                self.scalar(item, "value");
            }
            return Some("lifeline");
        }
        if sequence && s.starts_with("==") && s.ends_with("==") {
            self.caption(s.trim_matches('='));
            return Some("divider");
        }
        if family == "activity" || sequence && s.starts_with(':') && s.contains(';') {
            if let Some(body) = s
                .strip_prefix(':')
                .or_else(|| Some(s.strip_prefix('#')?.split_once(':')?.1))
            {
                self.caption(body.split_once(';').map_or(body, |p| p.0));
                return Some("action");
            }
            if s.starts_with('|') {
                for name in s.split('|').filter(|v| !v.starts_with('#')) {
                    self.caption(name);
                }
                return Some("lane");
            }
            if [
                "if ",
                "if(",
                "elseif",
                "else",
                "while",
                "repeat while",
                "switch",
                "case",
                "endwhile",
                "(no) elseif",
            ]
            .iter()
            .any(|k| s.starts_with(k))
            {
                let mut rest = s;
                while let Some((_, begin)) = rest.split_once('(') {
                    let Some((condition, tail)) = begin.split_once(')') else {
                        break;
                    };
                    if !condition.contains('(') {
                        self.caption(condition);
                    }
                    rest = tail;
                }
                if self.spans.is_empty() {
                    self.strings(s);
                }
                return Some("decision");
            }
        }
        None
    }

    fn relationship(
        &mut self,
        family: &str,
        s: &str,
        word: &str,
        tail: &str,
    ) -> Option<&'static str> {
        let sequence = matches!(family, "sequence" | "sequenceDiagram" | "zenuml");
        if let Some((name, args)) = s.split_once('(')
            && (family.starts_with("C4") || name.starts_with("Rel") || name.contains('_'))
            && symbol(name)
        {
            let relation = name.starts_with("Rel") || name.starts_with("BiRel");
            let args = args.rsplit_once(')').map_or(args, |p| p.0);
            for field in parts(args, ",").skip(if relation { 2 } else { 1 }) {
                self.scalar(field, "label");
            }
            return Some(if relation { "relation" } else { "component" });
        }
        if family == "architecture-beta" && matches!(word, "service" | "group" | "junction") {
            if let Some((_, label)) = tail.split_once('[')
                && let Some((label, _)) = label.split_once(']')
            {
                self.caption(label);
            }
            return Some("service");
        }
        if family == "object"
            && let Some((key, value)) = outside(s, "=")
            && symbol(key.trim())
            && !value.starts_with('>')
        {
            self.put(key, "key");
            self.scalar(value, "value");
            return Some("property");
        }
        if relation(s) {
            let flow = listed(
                family,
                "flowchart graph agentflow agentflow-beta block block-beta swimlane-beta",
            );
            let (pair, caption) = if flow || s.starts_with(':') {
                (s, "")
            } else {
                outside(s, ":").unwrap_or((s, ""))
            };
            if relation(pair) && family != "architecture-beta" && !caption.starts_with(':') {
                self.caption(caption);
            }
            if let Some((actor, _)) = pair.strip_prefix(':').and_then(|v| v.split_once(':')) {
                self.caption(actor);
            }
            if (!sequence || pair.contains('['))
                && !matches!(
                    family,
                    "entity" | "erDiagram" | "chen" | "architecture-beta"
                )
            {
                self.flow(pair);
                if self.spans.is_empty() {
                    self.strings(pair);
                }
            }
            if self.spans.is_empty()
                && !pair.contains("[[")
                && let Some((from, _, to)) = super::sequence::link(pair)
            {
                if symbol(from) {
                    self.put(from, "source");
                }
                if symbol(to) {
                    self.put(to, "target");
                }
            }
            return Some(if sequence { "message" } else { "relation" });
        }
        None
    }

    fn element(&mut self, family: &str, s: &str, word: &str, tail: &str) -> Option<&'static str> {
        let mermaid = matches!(
            family,
            "sequenceDiagram"
                | "zenuml"
                | "classDiagram"
                | "stateDiagram"
                | "stateDiagram-v2"
                | "usecase-beta"
        );
        if listed(
            word.trim_start_matches(['+', '-', '~', '#']),
            "class abstract interface enum namespace package object annotation actor \
                actor/ usecase usecase/ state entity relationship artifact component \
                rectangle folder file cloud node storage database queue agent person stack \
                card hexagon boundary control collections frame map partition group subgraph \
                flow data element requirement system archimate together json component_uml \
                circle label port action process",
        ) && !tail.is_empty()
            && !tail.starts_with('{')
        {
            self.declaration(tail, mermaid);
            return Some(match word {
                "subgraph" | "namespace" | "group" | "package" | "partition" | "frame" => "group",
                "class" | "abstract" | "interface" | "enum" => "class",
                "state" => "state",
                _ => "node",
            });
        }
        if s.contains(':')
            && !s.starts_with(':')
            && !s.contains(":::")
            && let Some((name, value)) = outside(s, ":")
            && symbol(name.trim())
        {
            if matches!(family, "state" | "stateDiagram" | "stateDiagram-v2")
                && !value.trim_start().starts_with('{')
            {
                self.caption(value);
                return Some("state");
            }
            if matches!(family, "class" | "classDiagram" | "entity" | "object")
                && value.trim().starts_with(['+', '-', '#', '~'])
            {
                self.member(value.trim());
                return Some("member");
            }
            if matches!(family, "class" | "entity" | "chen") && !value.trim().starts_with('{') {
                self.member(s);
                return Some("member");
            }
            if !value.is_empty() {
                self.properties(s, true);
            }
            return Some("property");
        }
        if family == "treeView-beta"
            || family == "treeView"
            || family == "ishikawa-beta"
            || matches!(family, "mindmap" | "wbs") && !s.ends_with('{')
        {
            self.tree(s);
            return Some("tree");
        }
        if matches!(
            family,
            "class"
                | "classDiagram"
                | "classDiagram-v2"
                | "object"
                | "entity"
                | "erDiagram"
                | "chen"
        ) && (s.starts_with(['+', '-', '~', '#', '*'])
            || s.contains('(')
            || symbol(s)
            || s.split_whitespace().count() == 2)
        {
            self.member(s);
            return Some("member");
        }
        if family == "zenuml" {
            if let Some((call, _)) = s.split_once('(')
                && let Some((_, method)) = call.rsplit_once('.')
                && symbol(method)
            {
                self.put(method, "name");
                return Some("message");
            }
            if symbol(s) || s.contains(" as ") {
                self.declaration(s, true);
                return Some("participant");
            }
        }
        if s.starts_with(':')
            && matches!(family, "usecase" | "usecase-beta" | "component")
            && let Some((name, _)) = s[1..].split_once(':')
        {
            self.caption(name);
            return Some("actor");
        }
        if listed(
            family,
            "flowchart graph block block-beta agentflow agentflow-beta swimlane-beta \
                kanban usecase usecase-beta component deployment",
        ) {
            if let Some((id, label)) = s.split_once('>')
                && symbol(id)
                && let Some(label) = label.strip_suffix(']')
            {
                self.caption(label);
                return Some("node");
            }
            if s.contains(['[', '(', '{']) {
                self.flow(s);
                return Some("node");
            }
            if symbol(s) || family == "kanban" {
                self.caption(s);
                return Some("node");
            }
        }
        None
    }
}

pub(super) fn classify(family: &str, text: &str) -> Option<Record> {
    if listed(
        family.trim_end_matches(':').trim_end_matches("-beta"),
        "chart gantt timing gitGraph xychart timeline journey sankey packet \
                quadrantChart pie treemap radar venn wardley cynefin",
    ) {
        return None;
    }
    let mut fields = Fields {
        line: text,
        spans: vec![],
    };
    let role = fields.parse(family, text.trim())?;
    Some(fields.finish(role))
}

#[cfg(test)]
mod tests {
    use super::classify;

    fn fields<'a>(family: &str, line: &'a str) -> (&'static str, Vec<&'a str>) {
        let (role, spans) = classify(family, line).unwrap_or(("none", vec![]));
        let mut end = 0;
        let mut items = vec![];
        for (a, b, kind) in spans {
            assert!(a >= end && b > a && !kind.is_empty(), "{line}");
            let value = &line[a..b];
            assert_eq!(value.trim(), value);
            items.push(value);
            end = b;
        }
        (role, items)
    }

    #[test]
    fn distinct_positions_even_for_equal_unicode_values() {
        assert_eq!(
            fields("sequenceDiagram", "  Alice-->>+Bob: 안녕하세요, 고객님"),
            ("message", vec!["안녕하세요, 고객님"])
        );
        assert_eq!(
            fields("sequence", "  alt #Pink 처리 실패"),
            ("frame", vec!["처리 실패"])
        );
        assert_eq!(
            fields(
                "sequence",
                "  participant \"팀장 (1차)\" as Manager <<role>>"
            ),
            ("participant", vec!["팀장 (1차)"])
        );
        assert_eq!(
            fields("sequence", " note over A,B: 휴식"),
            ("note", vec!["휴식"])
        );
        assert_eq!(
            fields("flowchart", "  A[\"검토\"] -->|검토| B(검토)"),
            ("relation", vec!["검토", "검토", "검토"])
        );
        assert_eq!(
            fields("activity", "  if (심사 통과?) then (예)"),
            ("decision", vec!["심사 통과?", "예"])
        );
        assert_eq!(
            fields("activity", "  :계약 검토; <<procedure>>"),
            ("action", vec!["계약 검토"])
        );
        assert_eq!(
            fields("classDiagram", "  +void save(String name)"),
            ("member", vec!["save", "name"])
        );
        assert_eq!(
            fields("classDiagram", "  class Animal:::styleClass"),
            ("class", vec!["Animal"])
        );
        assert_eq!(
            fields("class", "  foo -left-> dummyLeft"),
            ("relation", vec!["foo", "dummyLeft"])
        );
        assert_eq!(
            fields("state", "  등록 --> 종료 : 승인"),
            ("relation", vec!["승인"])
        );
        assert_eq!(
            fields("usecase", "  :actor: --> (승인 요청)"),
            ("relation", vec!["actor", "승인 요청"])
        );
        assert_eq!(
            fields("zenuml", "  new A2(with, parameters)"),
            ("create", vec!["A2"])
        );
        assert_eq!(
            fields("block", "  a space:2 b c"),
            ("block", vec!["a", "b", "c"])
        );
    }

    #[test]
    fn typed_data_strings_and_metadata_keep_separators() {
        assert_eq!(
            fields("json", r#" {"키": "값, 1:2", "목록": [true, false, 3]}"#),
            ("json", vec!["키", "값, 1:2", "목록", "true", "false", "3"])
        );
        assert_eq!(
            fields("yaml", " - name: '새 이름' # 주석"),
            ("yaml", vec!["name", "새 이름"])
        );
        assert_eq!(
            fields(
                "nwdiag",
                r#"   web [address="10.1.1.1, 10.1.1.2", description="앞단"];"#
            ),
            ("host", vec!["web", "10.1.1.1, 10.1.1.2", "앞단"])
        );
        assert_eq!(
            fields(
                "architecture-beta",
                "  service db(database)[고객 DB] in api"
            ),
            ("service", vec!["고객 DB"])
        );
        assert_eq!(
            fields("C4Component", r#"Rel(api, db, "조회", "SQL")"#),
            ("relation", vec!["조회", "SQL"])
        );
        assert_eq!(
            fields("flowchart", "   classDef hot fill:#fff,stroke-width:2px;"),
            ("style", vec!["#fff", "2px"])
        );
        assert_eq!(
            fields("sequence", " !option language ko"),
            ("directive", vec!["language", "ko"])
        );
        assert_eq!(
            fields("sequence", " !include https://example.invalid/library"),
            ("directive", vec![])
        );
        assert_eq!(
            fields(
                "eventmodeling",
                " tf 02 cmd AddItem { description: string }"
            ),
            ("event", vec!["02", "AddItem", "description", "string"])
        );
    }

    #[test]
    fn markup_grammars_and_tree_syntax_are_literal() {
        assert_eq!(
            fields("salt", r#"  Login | "MyName   " | [OK] | ^One^^Two^"#),
            ("widget", vec!["Login", "MyName", "OK", "One", "Two"])
        );
        assert_eq!(
            fields("creole", "**붉은색** <b>표시</b>"),
            ("markup", vec!["붉은색", "표시"])
        );
        assert_eq!(
            fields("sequence", "mainframe This is a **mainframe**"),
            ("caption", vec!["This is a", "mainframe"])
        );
        assert_eq!(
            fields("sequence", "  <#lightblue>|= Step |= Date |"),
            ("markup", vec!["Step", "Date"])
        );
        assert_eq!(
            fields("ebnf", r#" digit = "1" | '2' (* foo *);"#),
            ("production", vec!["digit", "1", "2"])
        );
        assert_eq!(
            fields("regex", r#"   \d{1,2}|\Q사과\E"#),
            ("pattern", vec!["1", "2", "사과"])
        );
        assert_eq!(fields("files", "  /src/도면.rs"), ("file", vec!["도면.rs"]));
        assert_eq!(
            fields(
                "treeView-beta",
                " │ ├── index.ts :::highlight icon(test) ## 안내"
            ),
            ("tree", vec!["index.ts", "안내"])
        );
        assert_eq!(fields("wbs", " **_ 검토 <<green>>"), ("tree", vec!["검토"]));
        for (family, line) in [
            ("chart", "title x"),
            ("sequence", "end note"),
            ("json", "}"),
            ("unknown", "%%% not a record"),
            ("salt", "{+"),
        ] {
            assert!(classify(family, line).is_none());
        }
        for line in [
            " ",
            "🌲 -> 도면",
            " \"닫지 않음",
            "⛵{",
            " 🐈|🚥|",
            ":>♣;",
            "→",
            "🌟 <",
            "\\u",
            " \"\\",
        ] {
            for family in [
                "flowchart",
                "regex",
                "json",
                "ebnf",
                "sequence",
                "class",
                "salt",
            ] {
                fields(family, line);
            }
        }
    }

    #[test]
    fn exceptional_shapes_and_markup_expose_the_content_only() {
        assert_eq!(fields("block", r#"id1>"Ready"]"#), ("node", vec!["Ready"]));
        assert_eq!(fields("block", r#"id2{{"복구"}}"#), ("node", vec!["복구"]));
        assert_eq!(
            fields("activity", ":click on <$printer> to print;"),
            ("action", vec!["click on", "to print"])
        );
        assert_eq!(
            fields("sequence", "Interface1 <-- [Component]"),
            ("message", vec!["Component"])
        );
        assert_eq!(
            fields("deployment", r#"rectangle "<$react{scale=0.2}>""#),
            ("node", vec!["0.2"])
        );
        assert_eq!(
            fields("activity", ":<:umbrella:>; <<icon>>"),
            ("action", vec!["umbrella"])
        );
        assert_eq!(
            fields(
                "sequence",
                r#"!procedure defaults($x, $y="DefaultY", $z="DefaultZ")"#
            ),
            ("directive", vec!["DefaultY", "DefaultZ"])
        );
        assert_eq!(fields("json", "true"), ("json", vec!["true"]));
        assert_eq!(
            fields("sequence", r#"click A "https://example.invalid" "안내""#),
            ("link", vec!["안내"])
        );
        assert!(
            fields("sequence", r#"!includeurl https://example.invalid/x?a=b"#)
                .1
                .is_empty()
        );
        assert!(
            fields("sequence", r##"<circle cx="120" fill="#222"/>"##)
                .1
                .is_empty()
        );
    }
}
