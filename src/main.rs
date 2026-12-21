use flow_intelligence::{archify, check, drawio_import, parse, render, source, standalone};
use std::{
    env,
    error::Error,
    fs::File,
    io::{Read, Write},
};

mod mcp;
mod studio;

const HELP: &str = "MUMU
  mumu compile <파일.mumu> [--vars 입력.json] [-o 결과.flow]
  mumu render <파일.flow|mmd|puml|n8n.json> [-o 그림.svg]
  mumu inspect <파일.flow|mmd|puml|n8n.json> [-o 구조.json]
  mumu edit <파일.mmd|puml|구조.flow> <inspect의 편집 ID> <새 값> [-o 결과.mmd|puml|flow]
  mumu drawio <파일.flow> [-o 편집용.drawio]
  mumu drawio-svg <파일.flow> [-o 편집용.drawio.svg]
  mumu pages <파일.drawio|drawio.svg> [-o 페이지.json]
  mumu from-drawio <파일.drawio|drawio.svg> [페이지 번호] [-o 결과.flow]
  mumu book <파일.flow> ... [-o 여러페이지.drawio]
  mumu to-flow <원본.mmd|puml> [-o 결과.flow]
  mumu view-source <구조.flow> [-o 복원.mmd|puml]
  mumu from-n8n <파일.json|-> [-o 결과.flow]
  mumu from-archify <후보.json> [-o 결과.flow]
  mumu to-archify <파일.flow> [-o 후보.json]
  mumu update-archify <후보.json> <수정.flow> [-o 수정.json]
  mumu ir <파일.flow> [-o 모델.ir.json]
  mumu mermaid 입력.mmd [-o 출력.drawio]
  mumu plantuml 입력.puml [-o 출력.drawio]
    Rust가 읽은 그래프를 편집용 도형으로 변환합니다. 배치와 일부 표기는 달라질 수 있습니다.
  mumu check <파일.flow|mmd|puml|n8n.json>
  mumu diff <이전 파일> <현재 파일>
  mumu viewer <파일.flow> [-o 탐색.html]
  mumu audit <파일.flow|n8n.json> [standard|showcase] [-o 품질.json]
  mumu report <파일.flow> [-o 보고서.html]
  mumu mcp [폴더] [--port 포트] [--editor 편집기 주소]
기본 출력은 표준 출력입니다. -o는 새 파일만 만듭니다.";

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn read(path: &str, max: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?.take(max + 1).read_to_end(&mut data)?;
    if data.len() as u64 > max {
        return Err(format!("입력 크기 제한은 {} KiB입니다.", max / 1024).into());
    }
    Ok(data)
}

fn source_text(path: &str) -> Result<String> {
    Ok(String::from_utf8(read(path, 256 * 1024)?)?)
}

fn exchange_input(path: &str) -> Result<String> {
    Ok(String::from_utf8(read(
        path,
        drawio_import::MAX_BYTES as u64,
    )?)?)
}

fn page_text(p: drawio_import::Page) -> Result<String> {
    for warning in p.warnings {
        eprintln!("변환 주의 · {warning}");
    }
    if p.flow.trim().is_empty() {
        return Err("빈 페이지를 선택했습니다.".into());
    }
    Ok(p.flow)
}

fn original_svg(text: &str) -> Result<String> {
    let output = standalone::render(source::format(text), text)?;
    for limitation in output.unsupported {
        eprintln!("부분 지원 · {limitation}");
    }
    Ok(output.svg)
}

fn n8n_text(path: &str) -> Result<String> {
    let input = if path == "-" {
        let mut text = String::new();
        std::io::stdin()
            .take(drawio_import::MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)?;
        text
    } else {
        exchange_input(path)?
    };
    Ok(flow_intelligence::n8n::import(&input)?)
}

fn diagram_text(path: &str) -> Result<String> {
    if path.to_ascii_lowercase().ends_with(".json") {
        n8n_text(path)
    } else {
        source_text(path)
    }
}

fn diagram(path: &str) -> Result<flow_intelligence::Diagram> {
    Ok(parse(&diagram_text(path)?)?)
}

fn report(d: &flow_intelligence::Diagram) -> String {
    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }
    let mut body = format!(
        "<!doctype html><html lang=ko><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>업무 분석 보고서</title><style>body{{max-width:960px;margin:3em auto;padding:0 5%;font:16px/1.6 system-ui;color:#101D38}}svg{{display:block;margin:auto;max-width:100%;height:auto;max-height:85vh}} th,td{{padding:8px 16px;border-bottom:1px solid #DDE3ED;text-align:left}} table{{border-collapse:collapse;width:100%}}</style><body><b>MUMU · 검토용</b><h1>{}</h1>{}<h2>검토 사항</h2><ul>",
        escape(&d.title),
        render(d)
    );
    let warnings = check(d);
    if warnings.is_empty() {
        body.push_str("<li>규칙 검사에서 발견된 항목이 없습니다.</li>");
    }
    for w in warnings {
        body.push_str(&format!(
            "<li>문법 {}행 · {}</li>",
            w.line,
            escape(&w.message)
        ));
    }
    body.push_str("</ul><h2>원문 대조표</h2><table><tr><th>식별자</th><th>표시 이름</th><th>추출 원문 행</th></tr>");
    for n in &d.nodes {
        body.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td></tr>",
            escape(&n.id),
            escape(&n.label),
            n.source.map_or_else(|| "미지정".into(), |v| v.to_string())
        ));
    }
    body.push_str("</table><p>원문 행은 공백 정리 후의 순번입니다. 담당자가 실제 문서와 대조해 주세요.</p></body></html>");
    body
}

fn run() -> Result<()> {
    let argv: Vec<_> = env::args().skip(1).collect();
    let mut args: Vec<_> = argv.iter().map(String::as_str).collect();
    if let ["mcp", rest @ ..] = args.as_slice() {
        return mcp::run(rest);
    }
    let output = if let [.., "-o", path] = args.as_slice() {
        let path = *path;
        args.truncate(args.len() - 2);
        Some(path)
    } else {
        None
    };
    let content = match args.as_slice() {
        [] | ["--help" | "-h"] if output.is_none() => HELP.to_string(),
        [cmd @ ("mermaid" | "plantuml"), path] => studio::import(cmd, path, output)?,
        ["audit", path, profile @ ..] if profile.len() <= 1 => {
            serde_json::to_string_pretty(&flow_intelligence::quality::audit(
                &diagram(path)?,
                profile.first().unwrap_or(&"standard"),
            )?)?
        }
        ["compile", path] | ["compile", path, "--vars", _] => {
            let values = args.get(3).map(|p| source_text(p)).transpose()?;
            flow_intelligence::formula::compile(
                &source_text(path)?,
                values.as_deref().unwrap_or("{}"),
            )?
        }
        ["ir", path] => flow_intelligence::ir(&diagram(path)?),
        ["drawio", path] => drawio_import::export(&source_text(path)?)?,
        ["drawio-svg", path] => drawio_import::svg(&source_text(path)?)?,
        ["book", paths @ ..] if !paths.is_empty() => {
            let pages = paths
                .iter()
                .map(|path| {
                    let flow = source_text(path)?;
                    let name = parse(&flow)?.title;
                    Ok(drawio_import::Page {
                        name,
                        flow,
                        warnings: vec![],
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            drawio_import::book(&pages)?
        }
        ["to-archify", path] => {
            let output = flow_intelligence::archify_export::export(&diagram(path)?)?;
            eprintln!(
                "Archify 편집용 초안입니다. 원문을 보존하고 좌표와 종류별 속성을 archify validate로 확인하세요."
            );
            output
        }
        ["update-archify", path, edited] => {
            archify::update(&exchange_input(path)?, &source_text(edited)?)?
        }
        ["view-source", path] => diagram(path)?
            .view
            .ok_or("구조화된 Flow 문법 필요")?
            .source()
            .to_owned(),
        ["to-flow", path] => page_text(flow_intelligence::foreign::to_flow(&source_text(path)?)?)?,
        ["from-n8n", path] => n8n_text(path)?,
        ["from-archify", path] => {
            let p = archify::import(&exchange_input(path)?)?;
            page_text(p)?
        }
        ["pages", path] => {
            serde_json::to_string_pretty(&drawio_import::import(&exchange_input(path)?)?)?
        }
        ["from-drawio", path, index @ ..] if index.len() <= 1 => {
            let pages = drawio_import::import(&exchange_input(path)?)?;
            if pages.len() > 1 && index.is_empty() {
                return Err(format!(
                    "총 {}페이지입니다. pages 명령으로 확인한 뒤 1부터 페이지 번호를 지정하세요.",
                    pages.len()
                )
                .into());
            }
            let n = index.first().unwrap_or(&"1").parse::<usize>()?;
            let p = n
                .checked_sub(1)
                .and_then(|i| pages.into_iter().nth(i))
                .ok_or("페이지 번호가 범위를 벗어났습니다.")?;
            page_text(p)?
        }
        [cmd @ ("render" | "check" | "inspect"), path] => {
            let text = diagram_text(path)?;
            if *cmd == "inspect" {
                serde_json::to_string_pretty(&source::inspect(&text)?)?
            } else if source::format(&text) == "flow" {
                let d = parse(&text)?;
                if *cmd == "render" {
                    render(&d)
                } else {
                    serde_json::to_string_pretty(&check(&d))?
                }
            } else {
                let svg = original_svg(&text)?;
                if *cmd == "render" {
                    svg
                } else {
                    serde_json::to_string_pretty(&source::inspect(&text)?["warnings"])?
                }
            }
        }
        ["edit", path, id, label] => {
            let text = source_text(path)?;
            let next = source::edit(&text, id, label)?;
            // The view editor already parsed and rendered the revised Flow.
            if source::format(&next) != "flow" {
                original_svg(&next)?;
            }
            next
        }
        ["diff", a, b] => {
            serde_json::to_string_pretty(&source::changes(&source_text(a)?, &source_text(b)?)?)?
        }
        ["viewer", path] => flow_intelligence::viewer::html(&diagram(path)?),
        ["report", path] => report(&diagram(path)?),
        _ => return Err(HELP.into()),
    };
    if let Some(path) = output {
        let mut opts = File::options();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        opts.open(path)?.write_all(content.as_bytes())?;
    } else if matches!(
        args.first(),
        Some(
            &"compile"
                | &"edit"
                | &"to-flow"
                | &"view-source"
                | &"from-drawio"
                | &"from-n8n"
                | &"from-archify"
                | &"update-archify"
        )
    ) {
        std::io::stdout().lock().write_all(content.as_bytes())?;
    } else {
        writeln!(std::io::stdout().lock(), "{content}")?;
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
