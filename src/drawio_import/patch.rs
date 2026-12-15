//! Patch only the source attributes that the importer mapped to Flow labels.
//! Rebuilding an mxGraphModel would discard geometry, extensions and links.
use super::{INVALID, MAX_BYTES, Page, SIZE, import, inflate, read};
use crate::{Diagram, parse};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::DeflateEncoder};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use quick_xml::{escape::escape, events::BytesStart};
use std::{io::Write, ops::Range};

const CONFLICT: &str = "원본 draw.io에는 일반 텍스트 이름만 반영할 수 있습니다. 페이지·구조·좌표·서식 변경은 .flow 또는 새 draw.io로 저장하세요.";
const AMBIGUOUS: &str = "복잡한 HTML·동적 문구·여러 라벨 또는 같은 경로의 연결은 수정 대상을 확정할 수 없습니다. 새 파일로 저장하세요.";

fn plain_html_text(text: &str) -> bool {
    !text.contains(['<', '>', '&', '%', '"', '\'', '{', '}', '$', '`', '\\'])
        && !text.contains("[[")
        && !text.contains("  ")
        && text.trim() == text
        && !text.chars().any(|c| c.is_whitespace() && c != ' ')
}

#[derive(Clone)]
pub(super) struct Slot {
    range: Range<usize>,
    insert: bool,
    html: bool,
}

impl Slot {
    // SliceReader borrows the raw attribute, including escaped entities,
    // directly from the XML. Never search by text, ID or label.
    pub(super) fn at(xml: &str, e: &BytesStart<'_>, key: &[u8]) -> Option<Self> {
        for attr in e.attributes().with_checks(false) {
            let attr = attr.ok()?;
            if attr.key.as_ref() == key {
                let range = xml.as_bytes().subslice_range(&attr.value)?;
                return Some(Self {
                    range: range.into(),
                    insert: false,
                    html: false,
                });
            }
        }
        let end = xml.as_bytes().subslice_range(e.as_ref())?.end;
        Some(Self {
            range: end..end,
            insert: true,
            html: false,
        })
    }

    // Match the raw XML, not the HTML-stripped preview. Only a literal text
    // run may be replaced, with the optional original wrapper left in place.
    pub(super) fn html(mut self, xml: &str, label: &str) -> Option<Self> {
        let raw = xml.get(self.range.clone())?;
        let text = [
            ("&lt;b&gt;", "&lt;/b&gt;"),
            ("&lt;div&gt;", "&lt;/div&gt;"),
            ("&lt;b>", "&lt;/b>"),
            ("&lt;div>", "&lt;/div>"),
        ]
        .into_iter()
        .find_map(|(open, close)| raw.strip_prefix(open)?.strip_suffix(close))
        .unwrap_or(raw);
        if text != label || !plain_html_text(text) {
            return None;
        }
        self.range = xml.as_bytes().subslice_range(text.as_bytes())?.into();
        self.html = true;
        Some(self)
    }
}

type Change = (Range<usize>, String);

fn rewrite(xml: &str, mut changes: Vec<Change>) -> Result<String, String> {
    changes.sort_unstable_by_key(|(span, _)| span.start);
    let mut result = String::with_capacity(xml.len());
    let mut end = 0;
    for (span, replacement) in changes {
        result.push_str(xml.get(end..span.start).ok_or(INVALID)?);
        result.push_str(&replacement);
        if result.len() > MAX_BYTES {
            return Err(SIZE.into());
        }
        end = span.end;
    }
    result.push_str(xml.get(end..).ok_or(INVALID)?);
    if result.len() > MAX_BYTES {
        return Err(SIZE.into());
    }
    Ok(result)
}

fn labels(diagram: &Diagram) -> impl Iterator<Item = &str> {
    diagram
        .groups
        .iter()
        .map(|g| g.label.as_str())
        .chain(diagram.nodes.iter().map(|n| n.label.as_str()))
        .chain(diagram.edges.iter().map(|e| e.label.as_str()))
}

fn graph(flow: &str) -> Result<Diagram, String> {
    let mut diagram = parse(flow).map_err(|e| e.to_string())?;
    for node in &mut diagram.nodes {
        node.line = 0;
    }
    for edge in &mut diagram.edges {
        edge.line = 0;
    }
    Ok(diagram)
}

pub(super) struct Edits<'a> {
    original: &'a str,
    pages: &'a [Page],
    changes: Vec<Change>,
    pub(super) svg: bool,
}

impl Edits<'_> {
    pub(super) fn record(
        &mut self,
        index: usize,
        prior: &Page,
        body: &str,
        embedded: bool,
        slots: Vec<Option<Slot>>,
    ) -> Result<(), String> {
        let page = self.pages.get(index).ok_or(CONFLICT)?;
        if page.name != prior.name {
            return Err(CONFLICT.into());
        }
        if page.flow == prior.flow {
            return Ok(());
        }
        if embedded {
            return Err("내장 Flow가 있는 문서의 변경 내용은 새 draw.io로 저장하세요.".into());
        }
        if page.flow.is_empty() || prior.flow.is_empty() {
            return Err(CONFLICT.into());
        }
        let before = graph(&prior.flow)?;
        let after = graph(&page.flow)?;
        if before.groups.len() != after.groups.len()
            || before.nodes.len() != after.nodes.len()
            || before.edges.len() != after.edges.len()
            || slots.len() != labels(&after).count()
        {
            return Err(CONFLICT.into());
        }
        let mut changes = vec![];
        let first_edge = before.groups.len() + before.nodes.len();
        for (i, ((old, new), slot)) in labels(&before).zip(labels(&after)).zip(slots).enumerate() {
            if old == new {
                continue;
            }
            if i >= first_edge {
                let e = &before.edges[i - first_edge];
                if before
                    .edges
                    .iter()
                    .filter(|other| {
                        e.from == other.from && e.to == other.to && e.kind == other.kind
                    })
                    .count()
                    > 1
                {
                    return Err(AMBIGUOUS.into());
                }
            }
            let slot = slot.ok_or(AMBIGUOUS)?;
            if slot.html && !plain_html_text(new) {
                return Err(
                    "HTML 라벨에는 태그, 특수문자, 치환식이 없는 일반 문구만 반영할 수 있습니다."
                        .into(),
                );
            }
            let escaped = escape(new);
            let replacement = if slot.insert {
                format!(r#" value="{escaped}""#)
            } else {
                escaped.into_owned()
            };
            changes.push((slot.range, replacement));
        }
        if changes.is_empty() {
            return Err(CONFLICT.into());
        }
        let body = body.trim();
        let span = self
            .original
            .as_bytes()
            .subslice_range(body.as_bytes())
            .ok_or(INVALID)?;
        let replacement = if body.starts_with('<') {
            rewrite(body, changes)?
        } else {
            let mut remaining = MAX_BYTES;
            let (plain, encoded) = inflate(body, &mut remaining)?;
            let inner = plain.trim();
            let patched = rewrite(inner, changes)?;
            let range = plain
                .as_bytes()
                .subslice_range(inner.as_bytes())
                .ok_or(INVALID)?;
            let plain = rewrite(&plain, vec![(range.into(), patched)])?;
            let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
            if encoded {
                write!(encoder, "{}", utf8_percent_encode(&plain, NON_ALPHANUMERIC))
            } else {
                encoder.write_all(plain.as_bytes())
            }
            .map_err(|e| e.to_string())?;
            STANDARD.encode(encoder.finish().map_err(|e| e.to_string())?)
        };
        self.changes.push((span.into(), replacement));
        Ok(())
    }
}

/// Preserve the original file, including ignored cells and extension metadata.
/// Return nothing unless every page reimports as the complete requested graph.
pub fn update(original: &str, pages: &[Page]) -> Result<String, String> {
    let mut edits = Edits {
        original,
        pages,
        changes: vec![],
        svg: false,
    };
    let prior = read(original, true, false, Some(&mut edits))?;
    if prior.len() != pages.len() {
        return Err(CONFLICT.into());
    }
    if prior
        .iter()
        .zip(pages)
        .all(|(a, b)| a.name == b.name && a.flow == b.flow)
    {
        return Ok(original.to_owned());
    }
    if edits.svg {
        return Err(
            "원본 SVG의 표시 내용과 내장 XML이 달라질 수 있습니다. 새 파일로 저장하세요.".into(),
        );
    }
    let output = rewrite(original, edits.changes)?;
    let restored = import(&output)?;
    if restored.len() != pages.len() {
        return Err(CONFLICT.into());
    }
    for (saved, requested) in restored.iter().zip(pages) {
        if saved.name != requested.name
            || saved.flow != requested.flow
                && serde_json::to_value(graph(&saved.flow)?).unwrap()
                    != serde_json::to_value(graph(&requested.flow)?).unwrap()
        {
            return Err(CONFLICT.into());
        }
    }
    Ok(output)
}
