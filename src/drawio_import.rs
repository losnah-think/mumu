//! Local draw.io exchange. Never execute imported SVG or fetch linked content.
mod cells;
mod patch;
use crate::{drawio, parse, render};
use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Decompress, FlushDecompress, Status};
pub use patch::update;
use percent_encoding::percent_decode;
use quick_xml::{
    Reader,
    escape::escape,
    events::{BytesStart, Event},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write};

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
const SIZE: &str = "draw.io 파일 또는 전체 페이지의 압축 해제 크기가 8 MiB를 넘었습니다.";
const INVALID: &str = "draw.io XML 형식이 올바르지 않습니다.";
const COMPRESSED: &str = "draw.io 압축 페이지가 손상되었습니다.";
const EMPTY: &str =
    r#"<mxGraphModel><root><mxCell id="0"/><mxCell id="1" parent="0"/></root></mxGraphModel>"#;

#[derive(Debug, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    pub flow: String,
    #[serde(default)]
    pub warnings: Vec<String>,
}

fn model(xml: &str) -> &str {
    // Only called on our own drawio() output. All input labels are XML escaped.
    &xml[xml.find("<mxGraphModel").unwrap()..xml.find("</diagram>").unwrap()]
}

fn append(
    out: &mut String,
    name: &str,
    flow: &str,
    model: &str,
    index: usize,
) -> Result<(), String> {
    if name.trim().is_empty()
        || name.chars().count() > 200
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}'))
    {
        return Err("페이지 이름은 제어문자 없이 1~200자로 작성하세요.".into());
    }
    let id = if index == 0 {
        "flow".to_owned()
    } else {
        format!("flow-{}", index + 1)
    };
    write!(
        out,
        r#"<diagram id="{id}" name="{}" data-flow="{}">{model}</diagram>"#,
        escape(name),
        STANDARD.encode(flow)
    )
    .unwrap();
    if out.len() + "</mxfile>".len() > MAX_BYTES {
        return Err(SIZE.into());
    }
    Ok(())
}

pub fn book(pages: &[Page]) -> Result<String, String> {
    if pages.is_empty() {
        return Err("페이지가 하나 이상 필요합니다.".into());
    }
    let mut out = String::from(r#"<mxfile host="MUMU">"#);
    for (index, page) in pages.iter().enumerate() {
        let xml;
        let body = if page.flow.is_empty() {
            EMPTY
        } else {
            let diagram = parse(&page.flow).map_err(|e| format!("{}페이지 · {e}", index + 1))?;
            xml = drawio(&diagram);
            model(&xml)
        };
        append(&mut out, &page.name, &page.flow, body, index)?;
    }
    out.push_str("</mxfile>");
    Ok(out)
}

fn single(flow: &str, editable_svg: bool) -> Result<String, String> {
    let diagram = parse(flow).map_err(|e| e.to_string())?;
    let mut out = String::from(r#"<mxfile host="MUMU">"#);
    append(&mut out, &diagram.title, flow, model(&drawio(&diagram)), 0)?;
    out.push_str("</mxfile>");
    if editable_svg {
        out = render(&diagram).replacen("<svg ", &format!(r#"<svg content="{}" "#, escape(out)), 1);
        if out.len() > MAX_BYTES {
            return Err(SIZE.into());
        }
    }
    Ok(out)
}

pub fn export(flow: &str) -> Result<String, String> {
    single(flow, false)
}
pub fn svg(flow: &str) -> Result<String, String> {
    single(flow, true)
}

fn attrs(e: &BytesStart<'_>) -> Result<BTreeMap<Vec<u8>, String>, String> {
    let mut values = BTreeMap::new();
    for item in e.attributes().with_checks(false) {
        let a = item.map_err(|_| INVALID)?;
        if a.value.contains(&b'<') {
            return Err(INVALID.into());
        }
        let value = a.unescape_value().map_err(|_| INVALID)?.into_owned();
        if values.insert(a.key.0.to_vec(), value).is_some() {
            return Err(INVALID.into());
        }
    }
    Ok(values)
}

fn reader(xml: &str) -> Reader<&[u8]> {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(true);
    r.config_mut().check_comments = true;
    r.config_mut().expand_empty_elements = true;
    r
}

// Unknown extensions can be preserved verbatim, but never treat a hidden
// diagram, cell or malformed subtree as opaque metadata.
fn extension(reader: &mut Reader<&[u8]>) -> Result<(), String> {
    let mut depth = 1;
    while depth > 0 {
        match reader.read_event().map_err(|_| INVALID)? {
            Event::Start(e)
                if !matches!(
                    e.local_name().as_ref(),
                    b"mxfile" | b"diagram" | b"mxGraphModel" | b"root" | b"mxCell"
                ) =>
            {
                attrs(&e)?;
                depth += 1;
            }
            Event::End(_) => depth -= 1,
            Event::Text(_) | Event::CData(_) | Event::Comment(_) | Event::PI(_) => (),
            Event::GeneralRef(e)
                if matches!(e.as_ref(), b"amp" | b"lt" | b"gt" | b"quot" | b"apos")
                    || e.resolve_char_ref().is_ok_and(|v| v.is_some()) => {}
            _ => return Err(INVALID.into()),
        }
    }
    Ok(())
}

// Desktop changes canvas preferences and XML formatting during SVG export.
// Compare every cell, style, label, endpoint and geometry in document order.
fn same_model(expected: &str, actual: &str) -> Result<bool, String> {
    if expected == actual {
        return Ok(true);
    }
    let (mut old, mut new) = (reader(expected), reader(actual));
    loop {
        match (old.read_event(), new.read_event()) {
            (Ok(Event::Start(a)), Ok(Event::Start(b))) if a.name() == b.name() => {
                if a.name().as_ref() != b"mxGraphModel" && attrs(&a)? != attrs(&b)? {
                    return Ok(false);
                }
            }
            (Ok(Event::End(a)), Ok(Event::End(b))) if a.name() == b.name() => (),
            (Ok(Event::Eof), Ok(Event::Eof)) => return Ok(true),
            _ => return Ok(false),
        }
    }
}

fn inflate(body: &str, remaining: &mut usize) -> Result<(String, bool), String> {
    let invalid = COMPRESSED;
    let raw = STANDARD
        .decode(body.split_ascii_whitespace().collect::<String>())
        .map_err(|_| invalid)?;
    // Raw DEFLATE on URI-encoded UTF-8, without a zlib header. Require an
    // actual end marker, rather than accepting a truncated stream at EOF.
    let mut decoder = Decompress::new(false);
    let mut decoded = vec![];
    let mut buf = [0; 16384];
    loop {
        let start = decoder.total_in() as usize;
        let status = decoder
            .decompress(&raw[start..], &mut buf, FlushDecompress::None)
            .map_err(|_| invalid)?;
        let written = decoder.total_out() as usize - decoded.len();
        *remaining = remaining.checked_sub(written).ok_or(SIZE)?;
        decoded.extend_from_slice(&buf[..written]);
        if status == Status::StreamEnd {
            if decoder.total_in() as usize != raw.len() {
                return Err(invalid.into());
            }
            break;
        }
        if written == 0 && decoder.total_in() as usize == start {
            return Err(invalid.into());
        }
    }
    let text = String::from_utf8(decoded).map_err(|_| invalid)?;
    // Older writers compress plain XML. Do not decode literal % sequences.
    if text.trim_start().starts_with('<') {
        return Ok((text, false));
    }
    percent_decode(text.as_bytes())
        .decode_utf8()
        .map(|s| (s.into_owned(), true))
        .map_err(|_| invalid.into())
}

fn page(
    name: String,
    body: &str,
    embedded: Option<String>,
    remaining: &mut usize,
    recover: bool,
) -> Result<(Page, Vec<Option<patch::Slot>>), String> {
    let mut page = Page {
        name,
        flow: String::new(),
        warnings: vec![],
    };
    match project(&mut page, body, embedded, remaining, recover) {
        Ok(slots) => Ok((page, slots)),
        Err(error) if recover && error != SIZE => {
            let cause = match error.as_str() {
                COMPRESSED => "압축 해제 실패",
                INVALID => "페이지 XML 오류",
                cells::LIMIT => "페이지 도형·연결 한도 초과",
                _ => "Flow 변환 불가",
            };
            page.flow.clear();
            page.warnings.push(format!("{cause} · 원본 보존"));
            Ok((page, vec![]))
        }
        Err(error) => Err(error),
    }
}

fn project(
    page: &mut Page,
    body: &str,
    embedded: Option<String>,
    remaining: &mut usize,
    recover: bool,
) -> Result<Vec<Option<patch::Slot>>, String> {
    let mut body = body.trim();
    let inflated;
    if body.is_empty() {
        body = EMPTY;
    } else if body.starts_with('<') {
        *remaining = remaining.checked_sub(body.len()).ok_or(SIZE)?;
    } else {
        inflated = inflate(body, remaining)?.0;
        body = inflated.trim();
    }
    if let Some(encoded) = embedded.filter(|s| !s.is_empty()) {
        // Never trust an embedded source over a modified graph. Recreate the
        // complete model, including geometry, style, references and IDs.
        if let Ok(bytes) = STANDARD.decode(encoded)
            && let Ok(flow) = String::from_utf8(bytes)
            && let Ok(diagram) = parse(&flow)
            && (same_model(model(&drawio(&diagram)), body)?
                || (body.contains("id=\"view\"")
                    && diagram.view.as_ref().is_some_and(|v| {
                        same_model(model(&v.legacy(&diagram.title)), body).unwrap_or(false)
                    })))
        {
            page.flow = flow;
            return Ok(vec![]);
        }
        page.warnings
            .push("내장 Flow 불일치 · 현재 XML 기준 변환".into());
    }
    let wrapped;
    if recover && let Ok(Event::Start(e)) = reader(body).read_event() {
        let fragment = match e.local_name().as_ref() {
            b"root" => Some(format!("<mxGraphModel>{body}</mxGraphModel>")),
            b"mxCell" | b"object" | b"UserObject" | b"userObject" => {
                Some(format!("<mxGraphModel><root>{body}</root></mxGraphModel>"))
            }
            _ => None,
        };
        if let Some(xml) = fragment {
            if xml.len() > MAX_BYTES {
                return Err(SIZE.into());
            }
            wrapped = xml;
            body = &wrapped;
            page.warnings.push("XML 조각 복구 · 원본 보존".into());
        }
    }
    cells::convert(page, body, recover)
}

pub fn import(xml: &str) -> Result<Vec<Page>, String> {
    read(xml, true, false, None)
}

/// Preview damaged pages independently. The caller keeps the original bytes.
/// Only strict import can authorize a write back to the source format.
pub fn recover(xml: &str) -> Result<Vec<Page>, String> {
    read(xml, true, true, None)
}

fn read(
    xml: &str,
    allow_svg: bool,
    recover: bool,
    mut edits: Option<&mut patch::Edits<'_>>,
) -> Result<Vec<Page>, String> {
    if xml.len() > MAX_BYTES {
        return Err(SIZE.into());
    }
    let xml = xml.trim_start_matches('\u{feff}').trim();
    let mut remaining = MAX_BYTES;
    let mut r = reader(xml);
    let mut pages = vec![];
    let mut opened = false;
    let mut closed = false;
    loop {
        let pos = r.buffer_position() as usize;
        match r.read_event().map_err(|_| INVALID)? {
            Event::Decl(_) if pos == 0 && !opened && !closed => (),
            Event::Comment(_) => (),
            Event::DocType(doc) if !opened && !closed && !doc.contains(&b'[') => (),
            Event::Start(e) if !opened && !closed => match e.local_name().as_ref() {
                b"svg" if allow_svg => {
                    let content = attrs(&e)?
                        .remove("content".as_bytes())
                        .filter(|s| !s.trim().is_empty())
                        .ok_or("이 SVG에는 편집 가능한 draw.io 원본이 없습니다.")?;
                    // Content is data. Do not render or evaluate the SVG body.
                    pages = read(&content, false, recover, None)?;
                    if let Some(edits) = &mut edits {
                        edits.svg = true;
                    }
                    r.read_to_end(e.name()).map_err(|_| INVALID)?;
                    closed = true;
                }
                b"mxGraphModel" => {
                    r.read_to_end(e.name()).map_err(|_| INVALID)?;
                    let body = &xml[pos..r.buffer_position() as usize];
                    let (p, slots) = page("페이지 1".into(), body, None, &mut remaining, recover)?;
                    if let Some(edits) = &mut edits {
                        edits.record(0, &p, body, false, slots)?;
                    }
                    pages.push(p);
                    closed = true;
                }
                b"mxfile" => {
                    attrs(&e)?;
                    if recover {
                        // Find page boundaries even when a cell's closing tag
                        // is broken. Each body still gets a strict XML reader.
                        r.config_mut().check_end_names = false;
                        r.config_mut().allow_unmatched_ends = true;
                    }
                    opened = true;
                }
                b"diagram" if recover => {
                    let fragment = format!("<mxfile>{}</mxfile>", &xml[pos..]);
                    let mut parts = read(&fragment, false, true, None)?;
                    for part in &mut parts {
                        part.warnings.push("페이지 조각 복구 · 원본 보존".into());
                    }
                    return Ok(parts);
                }
                b"root" | b"mxCell" | b"object" | b"UserObject" | b"userObject" if recover => {
                    let (p, _) = page("페이지 1".into(), &xml[pos..], None, &mut remaining, true)?;
                    return Ok(vec![p]);
                }
                _ => {
                    return Err(
                        "mxfile, mxGraphModel 또는 편집 가능한 draw.io SVG가 필요합니다.".into(),
                    );
                }
            },
            Event::Start(e) if opened && e.local_name().as_ref() == b"diagram" => {
                let number = pages.len() + 1;
                let mut values = attrs(&e)?;
                let name = values
                    .remove("name".as_bytes())
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| format!("페이지 {number}"));
                let span = r.read_to_end(e.name()).map_err(|_| INVALID)?;
                let body = xml
                    .get(span.start as usize..span.end as usize)
                    .ok_or(INVALID)?;
                let source = values.remove("data-flow".as_bytes());
                let embedded = source.is_some();
                let (p, slots) = page(name, body, source, &mut remaining, recover)
                    .map_err(|e| format!("{number}페이지 · {e}"))?;
                if let Some(edits) = &mut edits {
                    edits
                        .record(number - 1, &p, body, embedded, slots)
                        .map_err(|e| format!("{number}페이지 · {e}"))?;
                }
                pages.push(p);
            }
            Event::Start(e)
                if opened
                    && !matches!(
                        e.local_name().as_ref(),
                        b"mxfile" | b"mxGraphModel" | b"mxCell" | b"root"
                    ) =>
            {
                // Preserve extension metadata outside draw.io's diagram elements.
                attrs(&e)?;
                extension(&mut r)?;
            }
            Event::End(e) if opened && e.local_name().as_ref() == b"mxfile" => {
                opened = false;
                closed = true;
            }
            Event::Eof if closed && !pages.is_empty() => return Ok(pages),
            _ => return Err(INVALID.into()),
        }
    }
}
