//! Preserve path separators, inline metadata, quoted values and record keys.
//! These are display edits only. No graph relationships are inferred.
use super::*;

pub(super) fn line<'a>(a: &mut Analysis<'a>, s: &'a str) {
    match a.family {
        "eventmodeling" => {
            let mut words = s.split_whitespace();
            if matches!(words.next(), Some("tf" | "timeframe" | "rf" | "readframe"))
                && let Some(index) = words.next()
                && index.chars().all(|c| c.is_ascii_digit())
                && words.next().is_some()
                && let Some(name) = words.next()
                && let Some(label) = name.rsplit('.').next()
                && valid_id(label)
            {
                a.slot("node", "이벤트 모델", label, " \t.{}[]<>;:,\"/");
            }
        }
        "treeView-beta" | "treeView" => {
            let name = s.trim_start_matches(['│', '├', '└', '─', ' ', '\t']);
            let end = [" :::", " icon(", " ##"]
                .iter()
                .filter_map(|key| name.find(key))
                .min()
                .unwrap_or(name.len());
            let label = name[..end].trim_end().trim_end_matches('/');
            if !label.starts_with('#') && !label.starts_with("classDef ") {
                a.slot("literal", "트리 항목", label, "/:#\"<>(){}");
            }
        }
        "files" if s.starts_with('/') => {
            if let Some((_, name)) = s.rsplit_once('/')
                && valid_id(name)
                && !matches!(name, "." | "..")
            {
                a.slot("literal", "파일 이름", name, "/\\<>:?\"*|");
            }
        }
        "yaml" => {
            let item = s.strip_prefix("- ").unwrap_or(s);
            let value = if let Some((_, v)) = item.split_once(':') {
                v.trim()
            } else if item != s {
                item
            } else {
                return;
            };
            let value = unquote(value);
            if value.chars().next().is_some_and(char::is_alphabetic)
                && !matches!(
                    value.to_ascii_lowercase().as_str(),
                    "true" | "false" | "null" | "yes" | "no" | "on" | "off"
                )
            {
                a.slot("literal", "YAML 값", value, "\"'#![]{}&*|%:,<>");
            }
        }
        "json" => {
            // Exclude keys, escaped strings, styles and non-string primitives.
            if !s.starts_with(['{', '[', '"', ']', '}']) {
                return;
            }
            let mut escaped = false;
            let mut start = None;
            for (i, c) in s.char_indices() {
                if escaped {
                    escaped = false;
                    continue;
                }
                if c == '\\' {
                    escaped = true;
                    continue;
                }
                if c != '"' {
                    continue;
                }
                if let Some(pos) = start.take() {
                    let value = &s[pos..i];
                    let tail = s[i + 1..].trim_start();
                    if !tail.starts_with(':')
                        && !value.contains(['\\', '<', '>', '*', '~'])
                        && !value.contains("//")
                    {
                        a.slot("literal", "JSON 문자열", value, "\"\\<>");
                    }
                } else {
                    start = Some(i + 1);
                }
            }
        }
        _ => {}
    }
}
