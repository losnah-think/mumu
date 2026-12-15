//! Parse branch tips and parents first so branch order and orientation can be
//! resolved without mutating earlier curves or depending on checkout order.
use super::*;

struct Branch<'a> {
    name: &'a str,
    order: usize,
    tip: Option<usize>,
}
struct Commit<'a> {
    branch: usize,
    step: usize,
    parents: Vec<usize>,
    label: String,
    tag: &'a str,
    kind: &'a str,
    pick: bool,
}
fn word(s: &str) -> Result<(&str, &str), String> {
    let s = s.trim();
    let (name, tail) = if let Some(v) = s.strip_prefix('"') {
        v.split_once('"').ok_or("Git 따옴표를 닫아 주세요.")?
    } else {
        s.split_once(char::is_whitespace).unwrap_or((s, ""))
    };
    if name.is_empty() {
        return Err("Git 이름을 입력하세요.".into());
    }
    Ok((name, tail.trim()))
}
fn px(s: &str) -> Option<i32> {
    s.trim_end_matches("px")
        .parse()
        .ok()
        .filter(|v| (8..=32).contains(v))
}

pub(super) fn draw(text: &str) -> ResultSvg {
    let mut title = "";
    let mut theme = "default";
    let mut main = "main";
    let (mut show_branch, mut show_id, mut rotate, mut parallel) = (true, true, false, false);
    let mut order = 0;
    let mut partial = false;
    let mut palette = HashMap::new();
    let mut label_size = 14;
    let mut tag_size = 14;
    let mut rows = text.lines().map(str::trim);
    let mut yaml = false;
    let direction = loop {
        let s = rows.next().ok_or("gitGraph 선언이 필요합니다.")?;
        if s == "---" {
            yaml = !yaml;
            continue;
        }
        if s.is_empty() || s.starts_with("%%") {
            partial |= s.starts_with("%%{");
            continue;
        }
        if !yaml && let Some(rest) = s.strip_prefix("gitGraph") {
            break rest.trim().trim_end_matches(':');
        }
        let Some((k, v)) = s.split_once(':') else {
            partial = true;
            continue;
        };
        let (k, v) = (
            k.trim_matches(['\'', '"']),
            v.trim().trim_matches(['\'', '"']),
        );
        match k {
            "title" => title = v,
            "theme" => theme = v,
            "mainBranchName" => main = v,
            "mainBranchOrder" => order = v.parse().map_err(|_| "기본 브랜치 순서 오류")?,
            "showBranches" | "showCommitLabel" | "rotateCommitLabel" | "parallelCommits" => {
                let value = v
                    .parse::<bool>()
                    .map_err(|_| "Git 설정에 true 또는 false를 입력하세요.")?;
                match k {
                    "showBranches" => show_branch = value,
                    "showCommitLabel" => show_id = value,
                    "rotateCommitLabel" => rotate = value,
                    _ => parallel = value,
                }
            }
            "commitLabelFontSize" | "tagLabelFontSize" => {
                let size = px(v).ok_or("Git 글자 크기는 8~32px입니다.")?;
                if k == "commitLabelFontSize" {
                    label_size = size;
                } else {
                    tag_size = size;
                }
            }
            "config" | "gitGraph" | "themeVariables" if v.is_empty() => {}
            "logLevel" => {}
            _ if (matches!(
                k,
                "tagLabelColor"
                    | "tagLabelBackground"
                    | "tagLabelBorder"
                    | "commitLabelColor"
                    | "commitLabelBackground"
            ) || ["git", "gitInv", "gitBranchLabel"].iter().any(|prefix| {
                k.strip_prefix(prefix)
                    .is_some_and(|n| n.parse::<u8>().is_ok())
            })) && paint(v).is_some() =>
            {
                palette.insert(k, v);
            }
            _ => partial = true,
        }
    };
    let vertical = matches!(direction, "TB" | "BT");
    partial |= !matches!(direction, "" | "LR" | "TB" | "BT");
    let theme_colors = match theme {
        "forest" => [
            "#2c6947", "#819a36", "#5c884e", "#885d28", "#1b7e76", "#506341",
        ],
        "neutral" => [
            "#374151", "#727783", "#536779", "#615a56", "#383f54", "#444444",
        ],
        "dark" => [
            "#75d8be", "#9fc5ff", "#ffd297", "#d5a4fa", "#f491a6", "#86cce4",
        ],
        "base" | "default" => PALETTE,
        _ => {
            partial = true;
            PALETTE
        }
    };
    let mut branches = vec![Branch {
        name: main,
        order,
        tip: None,
    }];
    let mut names = HashMap::from([(main, 0usize)]);
    let mut current = 0;
    let mut ids = HashMap::new();
    let mut ambiguous = std::collections::HashSet::new();
    let mut commits: Vec<Commit> = vec![];
    let mut steps = 0;
    for line in rows {
        if line.is_empty() || line.starts_with("%%") {
            continue;
        }
        let (op, mut rest) = word(line)?;
        let mut name = "";
        if matches!(op, "branch" | "checkout" | "switch" | "merge") {
            (name, rest) = word(rest)?;
        }
        let mut id = "";
        let mut tag = "";
        let mut kind = "NORMAL";
        let mut parent = "";
        let mut lane_order = usize::MAX;
        while !rest.is_empty() {
            let Some((key, args)) = rest.split_once(':') else {
                partial = true;
                break;
            };
            let (v, tail) = word(args)?;
            match key.trim() {
                "id" if matches!(op, "commit" | "merge" | "cherry-pick") => id = v,
                "tag" if matches!(op, "commit" | "merge" | "cherry-pick") => {
                    partial |= !tag.is_empty();
                    tag = v
                }
                "type" if matches!(op, "commit" | "merge") => {
                    kind = v;
                    partial |= !matches!(v, "NORMAL" | "REVERSE" | "HIGHLIGHT")
                }
                "parent" if op == "cherry-pick" => parent = v,
                "order" if op == "branch" => {
                    lane_order = v.parse().map_err(|_| "브랜치 순서 오류")?
                }
                _ => partial = true,
            }
            rest = tail;
        }
        match op {
            "branch" => {
                if names.insert(name, branches.len()).is_some() {
                    return Err("동일한 Git 브랜치가 이미 있습니다.".into());
                }
                let tip = branches[current].tip;
                current = branches.len();
                branches.push(Branch {
                    name,
                    order: lane_order,
                    tip,
                });
            }
            "checkout" | "switch" => {
                current = *names.get(name).ok_or("선언되지 않은 브랜치입니다.")?
            }
            "commit" | "merge" | "cherry-pick" => {
                let mut parents: Vec<_> = branches[current].tip.into_iter().collect();
                let pick = op == "cherry-pick";
                if op == "merge" {
                    let other = *names.get(name).ok_or("병합할 브랜치를 확인하세요.")?;
                    if current == other {
                        return Err("현재 브랜치를 자신과 병합할 수 없습니다.".into());
                    }
                    parents.push(branches[other].tip.ok_or("병합할 커밋이 없습니다.")?);
                } else if pick {
                    if ambiguous.contains(id) {
                        return Err("중복된 커밋 ID를 체리픽할 수 없습니다.".into());
                    }
                    let target: usize = *ids.get(id).ok_or("가져올 커밋 ID가 없습니다.")?;
                    if !parent.is_empty()
                        && !commits[target]
                            .parents
                            .iter()
                            .any(|&i| commits[i].label == parent)
                    {
                        return Err("체리픽 부모 커밋을 확인하세요.".into());
                    }
                    parents.push(target);
                }
                let label = if pick {
                    if parent.is_empty() {
                        format!("↳ {id}")
                    } else {
                        format!("↳ {id} · {parent}")
                    }
                } else if id.is_empty() {
                    format!("#{}", commits.len() + 1)
                } else {
                    id.into()
                };
                if !pick && ids.insert(label.clone(), commits.len()).is_some() {
                    ambiguous.insert(label.clone());
                    partial = true;
                }
                let step = if parallel {
                    parents
                        .iter()
                        .map(|&p| commits[p].step + 1)
                        .max()
                        .unwrap_or(0)
                } else {
                    commits.len()
                };
                steps = steps.max(step + 1);
                branches[current].tip = Some(commits.len());
                commits.push(Commit {
                    branch: current,
                    step,
                    parents,
                    label,
                    tag,
                    kind,
                    pick,
                });
            }
            _ => partial = true,
        }
    }
    if commits.is_empty() {
        return Err("커밋이 없습니다.".into());
    }
    let mut sorted: Vec<_> = (0..branches.len()).collect();
    sorted.sort_by_key(|&i| branches[i].order);
    let mut rank = vec![0; branches.len()];
    for (i, &b) in sorted.iter().enumerate() {
        rank[b] = i as i32;
    }
    let name_w = branches.iter().map(|b| measure(b.name)).max().unwrap_or(0);
    let mut tick = vec![78; steps];
    let mut max_commit = 0;
    for c in &commits {
        let label = if show_id {
            measure(&c.label) * label_size / 14
        } else {
            0
        };
        let span = (measure(c.tag) * tag_size / 14).max(label) + 44;
        max_commit = max_commit.max(span);
        if !vertical {
            tick[c.step] = tick[c.step].max(span);
        }
    }
    let pitch = if vertical {
        (max_commit * 2 + 28).max(name_w + 42).max(144)
    } else if rotate {
        max_commit + 74
    } else {
        108
    };
    let mut total = if vertical {
        88
    } else if show_branch {
        name_w + 70
    } else {
        44
    };
    for step in &mut tick {
        let w = *step;
        *step = total + w / 2;
        total += w;
    }
    if i64::from(pitch) * branches.len() as i64 > 95_000 || total > 95_000 {
        return Err("Git 그래프 범위를 초과했습니다.".into());
    }
    let point = |b: usize, t: i32| {
        if vertical {
            (
                24 + pitch / 2 + rank[b] * pitch,
                if direction == "BT" { total - t + 84 } else { t },
            )
        } else {
            (t, 88 + rank[b] * pitch)
        }
    };
    let mut p = Page::default();
    let (bg, ink) = if theme == "dark" {
        ("#192839", "#f2f5fe")
    } else {
        ("#ffffff", "#213954")
    };
    let (w, h) = if vertical {
        (pitch * branches.len() as i32 + 46, total + 22)
    } else {
        (total + 26, pitch * branches.len() as i32 + 56)
    };
    p.rect(2, 2, w, h, bg, bg);
    p.label(18, 27, title, ink);
    let color = |key: &str, b: usize| {
        palette
            .get(format!("{key}{}", rank[b] % 8).as_str())
            .copied()
            .unwrap_or(theme_colors[rank[b] as usize % 6])
    };
    if show_branch {
        for (b, lane) in branches.iter().enumerate() {
            let (x, y) = point(b, 0);
            let c = color("git", b);
            let (u, v) = if vertical {
                (x - measure(lane.name) / 2, 48)
            } else {
                (14, y - 14)
            };
            p.rect(u, v, measure(lane.name) + 22, 30, c, c);
            let fg = palette
                .get(format!("gitBranchLabel{}", rank[b] % 8).as_str())
                .copied()
                .unwrap_or(if theme == "dark" { bg } else { "#ffffff" });
            p.label(u + 9, v + 20, lane.name, fg);
            let (x1, y1, x2, y2) = if vertical {
                (x, 80, x, h - 6)
            } else {
                (name_w + 46, y, w - 10, y)
            };
            write!(p.body,r#"<path d="M{x1} {y1}L{x2} {y2}" stroke="{c}" stroke-dasharray="4 5" opacity=".5"/>"#).unwrap();
        }
    }
    for c in &commits {
        let (x, y) = point(c.branch, tick[c.step]);
        for (j, &source) in c.parents.iter().enumerate() {
            let prev = &commits[source];
            let (u, v) = point(prev.branch, tick[prev.step]);
            let col = color("git", c.branch);
            let dash = if c.pick && j + 1 == c.parents.len() {
                "4 4"
            } else {
                "none"
            };
            let (ax, ay, bx, by) = if vertical {
                (u, (y + v) / 2, x, (y + v) / 2)
            } else {
                ((x + u) / 2, v, (x + u) / 2, y)
            };
            write!(p.body,r#"<path data-parent="{source}" d="M{u} {v}C{ax} {ay} {bx} {by} {x} {y}" stroke="{col}" fill="none" stroke-width="3" stroke-dasharray="{dash}"/>"#).unwrap();
        }
    }
    for c in &commits {
        let (x, y) = point(c.branch, tick[c.step]);
        let col = color("git", c.branch);
        let inv = palette
            .get(format!("gitInv{}", rank[c.branch] % 8).as_str())
            .copied()
            .unwrap_or(bg);
        write!(
            p.body,
            r#"<g data-commit="{}" data-branch="{}" transform="translate({x} {y})">"#,
            escape(&c.label),
            escape(branches[c.branch].name)
        )
        .unwrap();
        write!(
            p.body,
            "<title>{} · {}</title>",
            escape(branches[c.branch].name),
            escape(&c.label)
        )
        .unwrap();
        p.labels += 1;
        if c.kind == "HIGHLIGHT" {
            p.body.push_str(&format!(r#"<rect x="-12" y="-12" width="24" height="24" fill="{col}" stroke="{inv}" stroke-width="3"/>"#));
        } else {
            write!(
                p.body,
                r#"<circle r="10" fill="{col}" stroke="{inv}" stroke-width="2"/>"#
            )
            .unwrap();
        }
        if c.kind == "REVERSE" {
            write!(
                p.body,
                r#"<path d="M-4 -4L4 4M-4 4L4 -4" stroke="{inv}" stroke-width="3"/>"#
            )
            .unwrap();
        } else if c.parents.len() > 1 || c.pick {
            write!(p.body, r#"<circle r="4" fill="{inv}"/>"#).unwrap();
        }
        p.body.push_str("</g>");
        for (is_tag, label, size) in [
            (false, c.label.as_str(), label_size),
            (true, c.tag, tag_size),
        ] {
            if label.is_empty() || (!is_tag && !show_id) {
                continue;
            }
            let col = |key, default| palette.get(key).copied().unwrap_or(default);
            let (fg, fill, border) = if is_tag {
                (
                    col("tagLabelColor", ink),
                    col("tagLabelBackground", bg),
                    col("tagLabelBorder", color("git", c.branch)),
                )
            } else {
                (
                    col("commitLabelColor", ink),
                    col("commitLabelBackground", bg),
                    "none",
                )
            };
            let width = measure(label) * size / 14 + 14;
            let (left, top) = if vertical {
                (
                    if is_tag { x - width - 18 } else { x + 18 },
                    y - size / 2 - 4,
                )
            } else {
                (x - width / 2, if is_tag { y - size - 29 } else { y + 18 })
            };
            if !is_tag && rotate {
                write!(p.body, r#"<g transform="rotate(40 {x} {top})">"#).unwrap();
            }
            p.rect(left, top, width, size + 10, fill, border);
            write!(p.body, r#"<g font-size="{size}">"#).unwrap();
            p.label(left + 7, top + size + 3, label, fg);
            p.body.push_str("</g>");
            if !is_tag && rotate {
                p.body.push_str("</g>");
            }
        }
    }
    p.finish(if partial {
        "일부 Git 옵션 또는 명령을 적용하지 못했습니다."
    } else {
        ""
    })
}
