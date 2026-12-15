use super::*;

pub(super) fn declaration(s: &str, mermaid: bool) -> (&str, Option<&str>) {
    if let Some((a, b)) = s.split_once(" as ") {
        return if mermaid || b.starts_with('"') {
            (a.trim(), Some(b.trim()))
        } else {
            (b.split_whitespace().next().unwrap_or(""), Some(a.trim()))
        };
    }
    if let Some((id, label)) = s.split_once('[')
        && let Some(label) = label.strip_suffix(']')
    {
        return (id.trim(), Some(label));
    }
    (s.split_whitespace().next().unwrap_or(""), None)
}

pub(super) fn note<'a>(a: &mut Analysis<'a>, s: &'a str) -> bool {
    if s.split_whitespace()
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("note") || matches!(word, "hnote" | "rnote"))
    {
        if let Some((_, text)) = s.split_once(':') {
            a.slot("note", "주석", text, ";")
        }
        a.block("note", s);
        return true;
    }
    false
}

pub(super) fn line<'a>(a: &mut Analysis<'a>, s: &'a str) {
    let s = s.trim_end_matches(';').trim_end();
    // In ZenUML the opening brace belongs to the block or call, never its label.
    let zen = a.family == "zenuml";
    let s = if zen {
        s.strip_suffix('{').unwrap_or(s).trim_end()
    } else {
        s
    };
    let reserved = if zen { ";{}" } else { ";" };
    if note(a, s) {
        return;
    }
    let (tag, tail) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    let tail = tail.trim();
    match tag {
        "actor" | "boundary" | "control" | "entity" | "database" | "collections" | "queue"
        | "participant" => {
            let (id, label) = declaration(tail, a.mermaid);
            if let Some(label) = label {
                a.slot("node", id, label, "\";")
            }
            a.node(id, if tag == "actor" { "actor" } else { "object" }, label);
            if !matches!(tag, "actor" | "participant") {
                a.partial = true
            }
        }
        "alt" | "else" | "loop" | "opt" | "par" | "and" | "break" | "critical" | "option"
        | "group" | "ref" | "parallel" => {
            let label = if tag == "ref" {
                tail.split_once(':').map_or("", |(_, v)| v.trim())
            } else {
                tail
            };
            if let Some(v) = label.strip_prefix('[').and_then(|v| v.strip_suffix(']')) {
                a.slot("condition", tag, v, if zen { "[];{}" } else { "[];" });
            } else {
                a.slot("condition", tag, label, reserved);
            }
            a.block(tag, tail)
        }
        "box" | "rect" | "end" | "activate" | "deactivate" | "autonumber" | "destroy"
        | "create" | "return" | "newpage" => a.block(tag, tail),
        _ => {
            let (pair, caption) = s.split_once(':').unwrap_or((s, ""));
            let Some((from, arrow, to)) = link(pair) else {
                a.partial = true;
                return;
            };
            let (from, to) = if arrow.starts_with('<') && !arrow.ends_with('>') {
                (to, from)
            } else {
                (from, to)
            };
            if !valid_id(from) || !valid_id(to) {
                a.partial = true;
                return;
            }
            a.node(from, "object", None);
            a.node(to, "object", None);
            let ty = if arrow.contains("--") || arrow.contains("..") {
                "return"
            } else if arrow.contains(')') || !a.mermaid && arrow.contains(">>") {
                "async"
            } else {
                "sync"
            };
            a.slot("message", &format!("{from} → {to}"), caption, reserved);
            if arrow.contains(['+', '-'])
                && (arrow.ends_with('+') || arrow.ends_with('-') && arrow.contains('>'))
            {
                a.block(
                    if arrow.ends_with('+') {
                        "activate"
                    } else {
                        "deactivate"
                    },
                    to,
                )
            }
            a.edge(from, to, ty, caption);
        }
    }
}

// Keep the arrow token for direction, cardinality and relationship inspection.
pub(super) fn link(pair: &str) -> Option<(&str, &str, &str)> {
    let pair = pair.trim();
    let left = pair.find(|c: char| !c.is_alphanumeric() && !"_.$".contains(c))?;
    let right = pair.rfind(|c: char| !c.is_alphanumeric() && !"_.$".contains(c))? + 1;
    let from = pair[..left].trim();
    let to = pair.get(right..)?.trim();
    let arrow = pair.get(left..right)?.trim();
    if !valid_id(from) || !valid_id(to) || !arrow.contains(['-', '.', '=']) {
        return None;
    }
    Some((from, arrow, to))
}
