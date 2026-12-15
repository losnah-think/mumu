use std::path::Path;

pub fn import(lang: &str, input: &str, output: Option<&str>) -> super::Result<String> {
    use flow_intelligence::{drawio, foreign, source, standalone};
    let ext = Path::new(input).extension().and_then(|s| s.to_str());
    if !matches!(
        (lang, ext),
        ("mermaid", Some("mmd" | "mermaid")) | ("plantuml", Some("puml" | "plantuml" | "pu"))
    ) {
        return Err(
            "Mermaid는 .mmd 또는 .mermaid, PlantUML은 .puml, .plantuml 또는 .pu 파일을 지정하세요."
                .into(),
        );
    }
    if output.is_some_and(|s| Path::new(s).extension().is_none_or(|ext| ext != "drawio")) {
        return Err("편집용 출력 파일의 확장자는 .drawio여야 합니다.".into());
    }
    let text = super::source_text(input)?;
    if source::format(&text) != lang || text.trim().is_empty() {
        return Err(format!("{lang} 입력 문법과 명령이 일치하지 않습니다.").into());
    }
    if text.chars().any(|c| {
        matches!(c, '\u{fffe}' | '\u{ffff}') || c < ' ' && !matches!(c, '\t' | '\r' | '\n')
    }) {
        return Err("draw.io XML에서 지원하지 않는 문자가 있습니다.".into());
    }
    if lang == "plantuml" {
        let mut pages = 0;
        for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
            if line.starts_with("@start") {
                pages += 1;
            }
            if pages > 1 || line.split_whitespace().next() == Some("newpage") {
                return Err("draw.io 변환은 한 페이지씩 지원합니다.".into());
            }
            if line.starts_with('!') && !line.starts_with("!theme ") {
                return Err(
                    "전처리가 필요한 PlantUML은 편집용 draw.io 변환을 지원하지 않습니다.".into(),
                );
            }
        }
    }
    let mut d=foreign::model(lang,&text)?.ok_or("이 원문은 draw.io로 변환할 수 있는 그래프 구조가 없습니다. 원문 문법을 확인하거나 mumu render로 SVG를 출력하세요.")?;
    let checked = standalone::render(lang, &text)?;
    for warning in checked.unsupported {
        eprintln!("부분 지원 · {warning}");
    }

    // mxGraph reserves 0 and 1 for its root and default layer. Remap the
    // XML cell references together, retaining the original source identifier.
    for id in ["0", "1"] {
        if let Some(index) = d.nodes.iter().position(|n| n.id == id) {
            let mut cell = format!("_source_{id}");
            while d.nodes.iter().any(|n| n.id == cell) {
                cell.push('_');
            }
            let node = &mut d.nodes[index];
            node.properties.insert("source.id".into(), id.into());
            node.id = cell.clone();
            for edge in &mut d.edges {
                if edge.from == id {
                    edge.from = cell.clone();
                }
                if edge.to == id {
                    edge.to = cell.clone();
                }
            }
        }
    }
    // Mermaid shape names are not draw.io stencil IDs. Use the normalized
    // node kind for the native shape and preserve its original name as metadata.
    for node in &mut d.nodes {
        if let Some(shape) = node.shape.take() {
            node.properties.insert("source.shape".into(), shape);
        }
    }
    eprintln!(
        "변환 주의 · 편집 가능한 도형 {}개와 연결 {}개를 생성합니다. 배치·스타일·주석·시퀀스 분기 등 일부 정보가 손실될 수 있으므로 원문을 보관하세요.",
        d.nodes.len(),
        d.edges.len()
    );
    Ok(drawio(&d))
}
