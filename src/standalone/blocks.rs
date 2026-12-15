//! A block document owns its row/column placement. Reuse the flow parser
//! for node glyphs, classes and connectors, then place them in this grid.
use super::*;
use std::collections::{HashMap, HashSet};

const GAP: i32 = 28;
type Rect = (i32, i32, i32, i32);

#[derive(Default)]
struct Grid {
    columns: i32,
    cells: Vec<Cell>,
    width: i32,
    height: i32,
    rows: Vec<i32>,
}
struct Cell {
    id: String,
    span: i32,
    child: Option<Grid>,
}

fn number(value: &str) -> Result<i32, String> {
    value
        .parse()
        .ok()
        .filter(|n| (1..=2048).contains(n))
        .ok_or_else(|| "블록의 열 수와 너비는 1~2048 사이 정수로 지정하세요.".into())
}

impl Grid {
    fn measure(&mut self, sizes: &HashMap<String, Rect>) -> Result<(), String> {
        if self.columns == 0 {
            self.columns = self.cells.iter().map(|c| c.span).sum();
        }
        if self.columns == 0 || self.cells.is_empty() {
            return Err("빈 블록은 배치할 수 없습니다.".into());
        }
        let mut col = 0;
        let mut unit = 72;
        let mut row = 60;
        for cell in &mut self.cells {
            if cell.span > self.columns {
                return Err("병합하려는 셀이 열 수보다 넓습니다.".into());
            }
            if col + cell.span > self.columns {
                self.rows.push(row);
                row = 60;
                col = 0;
            }
            col += cell.span;
            let (w, h) = if let Some(nested) = &mut cell.child {
                nested.measure(sizes)?;
                (nested.width + GAP, nested.height + GAP)
            } else if cell.id.is_empty() {
                continue;
            } else {
                let (_, _, rx, ry) = sizes
                    .get(&cell.id)
                    .ok_or("블록에 정의되지 않은 도형이 있습니다.")?;
                (rx * 2, ry * 2)
            };
            unit = unit.max((w + GAP + cell.span - 1) / cell.span);
            row = row.max(h);
        }
        self.rows.push(row);
        let limit = 1_000_000;
        self.width = unit
            .checked_mul(self.columns)
            .filter(|v| *v <= limit)
            .ok_or("블록 배치 너비가 너무 큽니다.")?
            - GAP;
        self.height = self
            .rows
            .iter()
            .try_fold(-GAP, |h, &v| h.checked_add(v + GAP).filter(|r| *r <= limit))
            .ok_or("블록 배치 높이가 너무 큽니다.")?;
        Ok(())
    }

    fn place(&self, x: i32, mut y: i32, positions: &mut HashMap<String, Rect>) {
        let mut col = 0;
        let mut row = 0;
        let unit = (self.width + GAP) / self.columns;
        for cell in &self.cells {
            if col + cell.span > self.columns {
                y += self.rows[row] + GAP;
                row += 1;
                col = 0;
            }
            let w = cell.span * unit - GAP;
            let h = self.rows[row];
            let cx = x + col * unit + w / 2;
            let cy = y + h / 2;
            if let Some(nested) = &cell.child {
                nested.place(cx - nested.width / 2, cy - nested.height / 2, positions);
            }
            if let Some(rect) = positions.get_mut(&cell.id) {
                *rect = (cx, cy, w / 2, h / 2);
            }
            col += cell.span;
        }
    }
}

// Quoted labels may include spaces, percent signs, colons and arrow glyphs.
fn tokens(line: &str) -> Result<Vec<&str>, String> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut depth = 0_i32;
    let mut pos = 0;
    for (idx, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '[' | '(' | '{' => depth += 1,
            ']' | ')' | '}' => depth = (depth - 1).max(0),
            _ if c.is_whitespace() && depth == 0 => {
                if idx > pos {
                    parts.push(&line[pos..idx]);
                }
                pos = idx + c.len_utf8();
            }
            _ => {}
        }
    }
    if quoted || depth > 0 {
        return Err("블록의 괄호와 따옴표를 닫아 주세요.".into());
    }
    if pos < line.len() {
        parts.push(&line[pos..]);
    }
    Ok(parts)
}

fn span(token: &str) -> Result<(&str, i32), String> {
    if let Some((head, value)) = token.rsplit_once(':')
        && !head.ends_with(':')
        && value.chars().all(|c| c.is_ascii_digit())
    {
        return Ok((head, number(value)?));
    }
    Ok((token, 1))
}

pub(super) fn render(text: &str) -> Result<Output, String> {
    let mut stack = vec![Grid::default()];
    let mut placed = HashSet::new();
    let mut groups = HashSet::new();
    let mut arrows = HashMap::new();
    let mut styles = String::new();
    let mut graph = String::from("flowchart TD\n");
    let mut warnings = vec![];
    let mut header = false;
    let mut count = 0;
    for (idx, raw) in text.lines().enumerate() {
        let line = raw.trim().trim_end_matches(';').trim();
        if line.starts_with("%%{") {
            warnings.push("블록 초기화 설정은 적용되지 않았습니다.".into());
        }
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        if !header {
            if matches!(line, "block" | "block-beta") {
                header = true;
            } else {
                warnings.push("블록의 머리말 설정은 적용되지 않았습니다.".into());
            }
            continue;
        }
        if line == "end" {
            if stack.len() < 2 {
                return Err("열리지 않은 블록이 종료되었습니다.".into());
            }
            let child = stack.pop().unwrap();
            stack.last_mut().unwrap().cells.last_mut().unwrap().child = Some(child);
            continue;
        }
        let current = stack.last_mut().unwrap();
        if let Some(cols) = line.strip_prefix("columns ") {
            current.columns = if cols.trim() == "auto" {
                0
            } else {
                number(cols.trim())?
            };
            continue;
        }
        if matches!(
            line.split_whitespace().next(),
            Some("style" | "class" | "classDef")
        ) {
            writeln!(styles, "{line}").unwrap();
            continue;
        }
        if line == "block" || line.starts_with("block:") {
            if stack.len() >= 32 {
                return Err("블록 중첩이 너무 깊습니다.".into());
            }
            let (id, width) = if let Some(rest) = line.strip_prefix("block:") {
                let (id, width) = span(rest)?;
                (id.to_owned(), width)
            } else {
                (format!("_grid_group_{idx}"), 1)
            };
            if !placed.insert(id.clone()) {
                return Err("블록 ID가 중복되었습니다.".into());
            }
            groups.insert(id.clone());
            writeln!(graph, "{id}").unwrap();
            stack.last_mut().unwrap().cells.push(Cell {
                id,
                span: width,
                child: None,
            });
            stack.push(Grid::default());
            continue;
        }
        if line
            .split('"')
            .step_by(2)
            .any(|s| ["--", "==", "-.", "~~~"].iter().any(|op| s.contains(op)))
        {
            writeln!(graph, "{line}").unwrap();
            continue;
        }
        for token in tokens(line)? {
            count += 1;
            if count > 4096 {
                return Err("블록 셀이 너무 많습니다.".into());
            }
            let (token, width) = span(token)?;
            let id = token
                .split(['[', '(', '{', '>', '<', ':'])
                .next()
                .unwrap_or("");
            if id.is_empty() {
                return Err("블록 ID를 확인하세요.".into());
            }
            let id = if id == "space" { "" } else { id };
            if !id.is_empty() {
                if !placed.insert(id.to_owned()) {
                    return Err(format!("블록 ID {id}가 중복되었습니다."));
                }
                if let Some((name, body)) = token.split_once("<[") {
                    let (label, dirs) = body
                        .strip_suffix(')')
                        .and_then(|v| v.rsplit_once("]>("))
                        .ok_or("블록 화살표의 방향을 확인하세요.")?;
                    let mut marks = String::new();
                    for dir in dirs.split(',').map(str::trim) {
                        marks.push_str(match dir {
                            "right" => "r",
                            "left" => "l",
                            "up" => "u",
                            "down" => "d",
                            "x" => "lr",
                            "y" => "ud",
                            _ => return Err("지원하지 않는 블록 화살표 방향입니다.".into()),
                        });
                    }
                    arrows.insert(id.to_owned(), marks);
                    writeln!(graph, "{name}[{}]", label.replace("&nbsp;", " ")).unwrap();
                } else {
                    writeln!(graph, "{token}").unwrap();
                }
            }
            current.cells.push(Cell {
                id: id.to_owned(),
                span: width,
                child: None,
            });
        }
    }
    if stack.len() != 1 {
        return Err("블록을 end로 닫아 주세요.".into());
    }
    let mut grid = stack.pop().unwrap();
    graph.push_str(&styles);
    let mut diagram =
        foreign::model("mermaid", &graph)?.ok_or("블록의 노드를 해석할 수 없습니다.")?;
    if foreign::inspect("mermaid", &graph)?["partial"] == true {
        warnings.push("블록의 일부 도형, 연결 또는 스타일 속성을 해석하지 못했습니다.".into());
    }
    diagram.title = "block".into();
    for n in &mut diagram.nodes {
        if groups.contains(&n.id) {
            n.label.clear();
            n.properties
                .insert("uml.symbol".into(), "grid-group".into());
        } else if let Some(dirs) = arrows.get(&n.id) {
            n.properties
                .insert("uml.symbol".into(), "grid-arrow".into());
            n.properties.insert("grid.arrow".into(), dirs.to_owned());
        } else if !placed.contains(&n.id) {
            grid.cells.push(Cell {
                id: n.id.clone(),
                span: 1,
                child: None,
            });
        }
    }
    let mut sizes: HashMap<_, _> = diagram
        .nodes
        .iter()
        .map(|n| n.id.clone())
        .zip(crate::render::geometry(&diagram))
        .collect();
    grid.measure(&sizes)?;
    grid.place(0, 0, &mut sizes);
    let mut positions = Vec::new();
    for n in &diagram.nodes {
        let mut rect = sizes[&n.id];
        if matches!(
            n.shape.as_deref(),
            Some("circle" | "dbl-circ" | "sm-circ" | "fr-circ" | "f-circ")
        ) {
            rect.2 = rect.2.min(rect.3);
            rect.3 = rect.2;
        }
        positions.push(rect);
    }
    Ok(Output {
        svg: crate::render::block_grid(&diagram, &positions, grid.width, grid.height),
        unsupported: warnings,
    })
}
