//! Extra indentation structures share the primary .flow model and source bindings.
use super::*;

impl<'a> Program<'a> {
    fn band(&mut self, row: Row<'a>, kind: &str, name: &str) -> Result<String, Error> {
        let name = name
            .strip_suffix(':')
            .ok_or_else(|| err(row.line, "구역 이름 뒤에 콜론이 필요합니다."))?
            .trim_end();
        self.require_child(row)?;
        let id = format!("{kind}{}", self.d.groups.len() + 1);
        if self.d.groups.len() >= 64
            || self.d.nodes.iter().any(|n| n.id == id)
            || self.d.groups.iter().any(|g| g.id == id)
        {
            return Err(err(
                row.line,
                format!("구역은 64개까지 허용하며 자동 식별자 ‘{id}’는 고유해야 합니다."),
            ));
        }
        self.d.groups.push(Group {
            id: id.clone(),
            kind: kind.into(),
            label: value(name, row.line)?,
        });
        Ok(id)
    }

    pub(super) fn graph(&mut self) -> Result<(), Error> {
        let mut stage = None;
        while let Some(&r) = self.rows.get(self.next) {
            self.next += 1;
            let (op, rest) = word(r.text);
            if r.depth == 1 {
                stage = None;
                if op == "stage" && self.d.kind == Kind::Dataflow && assignment(r.text).0.is_none()
                {
                    stage = Some(self.band(r, "stage", rest)?);
                    continue;
                }
            } else if r.depth != 2 || stage.is_none() {
                return Err(err(r.line, "stage 바로 아래의 노드만 한 단계 들여쓰세요."));
            }
            let previous = self.d.nodes.len();
            let (name, text) = assignment(r.text);
            if let Some(key) = name {
                let (ty, title) = word(text);
                if !vocabulary(self.d.kind)
                    .0
                    .split_whitespace()
                    .any(|w| w == ty)
                {
                    return Err(err(
                        r.line,
                        format!(
                            "노드 종류를 확인하세요. 허용 노드 · {}",
                            vocabulary(self.d.kind).0
                        ),
                    ));
                }
                self.add_node(r, Some(key), ty, title)?;
            } else {
                self.relation(r)?;
            }
            if let Some(stage) = &stage {
                let n = self
                    .d
                    .nodes
                    .get_mut(previous)
                    .filter(|n| n.group.is_none())
                    .ok_or_else(|| {
                        err(
                            r.line,
                            "stage 안에 노드만 선언하고, 연결과 부가 정보는 첫 깊이에 쓰세요.",
                        )
                    })?;
                n.group = Some(stage.clone());
            }
        }
        if self.d.groups.iter().any(|g| g.kind == "stage") {
            if self.d.groups.iter().any(|g| g.kind != "stage")
                || self.d.direction != "right" && !self.d.direction.is_empty()
            {
                return Err(err(
                    1,
                    "stage는 오른쪽 방향으로 그립니다. group, lane과 섞지 마세요.",
                ));
            }
            if let Some(n) = self.d.nodes.iter().find(|n| n.group.is_none()) {
                return Err(err(
                    n.line,
                    "stage를 사용하는 경우 모든 노드를 해당 stage 아래에 선언하세요.",
                ));
            }
        }
        Ok(())
    }

    pub(super) fn timed(&mut self) -> Result<(), Error> {
        let timeline = self.d.kind == Kind::Timeline;
        let mut lane = None;
        let mut stack: Vec<(String, i64, i64)> = vec![];
        let (mut evidence, mut unit, mut dated) = (None, None, None);
        while let Some(&r) = self.rows.get(self.next) {
            self.next += 1;
            let (op, rest) = word(r.text);
            if r.depth == 1 {
                lane = None;
                stack.clear();
                match op {
                    _ if assignment(r.text).0.is_some() => (),
                    "lane" if timeline => {
                        lane = Some(self.band(r, "lane", rest)?);
                        continue;
                    }
                    "unit" if !timeline => {
                        if !self.d.nodes.is_empty()
                            || unit.is_some()
                            || !matches!(rest, "us" | "ms" | "s")
                        {
                            return Err(err(
                                r.line,
                                "unit은 첫 구간 앞에 us, ms, s 중 하나로 한 번만 지정하세요.",
                            ));
                        }
                        unit = Some(rest);
                        continue;
                    }
                    "evidence" => {
                        if !self.d.nodes.is_empty()
                            || evidence.is_some()
                            || !matches!(
                                (timeline, rest),
                                (_, "illustrative") | (true, "observed") | (false, "measured")
                            )
                        {
                            return Err(err(
                                r.line,
                                "처음 한 번만 evidence illustrative(예시), 타임라인은 observed(관측), 워터폴은 measured(측정)를 지정하세요.",
                            ));
                        }
                        evidence = Some(rest);
                        continue;
                    }
                    "theme" | "style" | "owner" | "source" | "field" | "property" => {
                        self.statement(r)?;
                        continue;
                    }
                    "position" | "direction" | "shape" | "icon" | "dimension"
                        if directive(r.text) =>
                    {
                        return Err(err(
                            r.line,
                            "시간 도표의 위치와 크기는 입력한 시간으로 결정됩니다.",
                        ));
                    }
                    _ => (),
                }
            }
            if timeline && (r.depth > 2 || r.depth == 2 && lane.is_none())
                || !timeline && r.depth > stack.len() + 1
            {
                return Err(err(
                    r.line,
                    "바로 위의 lane 또는 상위 구간 뒤에 콜론을 쓰고 한 단계 들여쓰세요.",
                ));
            }
            stack.truncate(r.depth - 1);
            let nested = r.text.ends_with(':');
            if nested {
                if timeline {
                    return Err(err(
                        r.line,
                        "시간 항목 아래에는 하위 항목을 쓸 수 없습니다.",
                    ));
                }
                self.require_child(r)?;
            }
            let (name, words) = assignment(r.text.strip_suffix(':').unwrap_or(r.text).trim_end());
            let (at, words) = word(words);
            let (tag, rest) = word(words);
            let (kind, title) = match (timeline, tag) {
                (true, "default" | "change" | "alert" | "action" | "recovery")
                | (false, "ok" | "error" | "cancelled" | "incomplete") => (tag, rest),
                (true, _) => ("default", words),
                (false, _) => ("span", words),
            };
            let id = self.add_node(r, name, kind, title)?;
            let node = self.d.nodes.last_mut().unwrap();
            let props = &mut node.properties;
            props.insert("flow.at".into(), at.into());
            props.insert(
                "flow.evidence".into(),
                evidence.unwrap_or("illustrative").into(),
            );
            if timeline {
                let time=clock(at).ok_or_else(||{
                    err(r.line,"시각은 HH:MM[:SS[.mmm]] 또는 UTC 오프셋을 포함한 ISO 8601 형식으로 작성하세요.")
                })?;
                let iso = at.contains('T');
                if dated.replace(iso).is_some_and(|previous| previous != iso) {
                    return Err(err(
                        r.line,
                        "날짜가 포함된 시각과 하루 안의 시각을 섞을 수 없습니다.",
                    ));
                }
                props.insert("flow.start".into(), time.to_string());
                node.group = lane.clone();
            } else {
                let (start,end)=span(at).ok_or_else(||{
                    err(r.line,"구간은 시작..종료 또는 시작+소요 형식으로, 0 이상 소수점 세 자리 이내로 작성하세요. 종료는 시작보다 빨라질 수 없습니다.")
                })?;
                if let Some((parent, lo, hi)) = stack.last() {
                    if start < *lo || end > *hi {
                        return Err(err(
                            r.line,
                            format!("‘{parent}’ 구간 밖에 하위 구간이 있습니다."),
                        ));
                    }
                    self.d.edges.push(Edge {
                        kind: "contains".into(),
                        from: parent.clone(),
                        to: id.clone(),
                        label: String::new(),
                        line: r.line,
                    });
                }
                if nested {
                    stack.push((id, start, end))
                }
                props.insert("flow.depth".into(), (r.depth - 1).to_string());
                props.insert("flow.unit".into(), unit.unwrap_or("ms").into());
                props.insert("flow.start".into(), decimal(start));
                props.insert("flow.end".into(), decimal(end));
                props.insert("flow.duration".into(), decimal(end - start));
            }
        }
        Ok(())
    }
}

// Whole thousandths prevent 0.1+0.2 from overshooting a parent's 0.3 boundary.
fn fixed(s: &str) -> Option<i64> {
    let (part, frac) = s.split_once('.').unwrap_or((s, "0"));
    if part.is_empty()
        || part.len() > 12
        || frac.is_empty()
        || frac.len() > 3
        || !part.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(
        part.parse::<i64>().ok()? * 1000
            + frac.parse::<i64>().ok()? * 10_i64.pow(3 - frac.len() as u32),
    )
}
fn decimal(s: i64) -> String {
    format!("{}.{:03}", s / 1000, s % 1000)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_string()
}
fn span(s: &str) -> Option<(i64, i64)> {
    let (a, b) = if let Some((a, b)) = s.split_once("..") {
        (fixed(a)?, fixed(b)?)
    } else {
        let (a, len) = s.split_once('+')?;
        let start = fixed(a)?;
        (start, start + fixed(len)?)
    };
    (a <= b).then_some((a, b))
}

fn hm(s: &str) -> Option<i64> {
    let (h, m) = s.split_once(':')?;
    if h.len() != 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m) = (h.parse::<i64>().ok()?, m.parse::<i64>().ok()?);
    (h < 24 && m < 60).then_some((60 * h + m) * 60_000)
}
fn clock(s: &str) -> Option<i64> {
    let (zero, time) = if let Some((date, ts)) = s.split_once('T') {
        if date.len() != 10
            || !date.bytes().enumerate().all(|(i, b)| {
                if i == 4 || i == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
        {
            return None;
        }
        let day = i64::from(day_index(date)?);
        let (time, offset) = if let Some(t) = ts.strip_suffix('Z') {
            (t, 0)
        } else {
            let sign = ts.find(['+', '-'])?;
            let delta = hm(&ts[sign + 1..])?;
            (
                &ts[..sign],
                if ts.as_bytes()[sign] == b'-' {
                    -delta
                } else {
                    delta
                },
            )
        };
        (day * 86_400_000 - offset, time)
    } else {
        (0, s)
    };
    let ms = hm(time.get(..5)?)?;
    let sec = match time.get(5..)? {
        "" => 0,
        more => {
            let seconds = more.strip_prefix(':')?;
            if seconds.split('.').next()?.len() != 2 {
                return None;
            }
            fixed(seconds)?
        }
    };
    (sec < 60000).then_some(zero + ms + sec)
}
