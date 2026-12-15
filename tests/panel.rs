use flow_intelligence::{source, standalone};
use serde_json::{Value, json};

fn range(text: &str, a: usize, b: usize, value: &str) -> Result<String, String> {
    source::edit(
        text,
        &format!("range:{}:{a}:{b}", source::revision(text)),
        value,
    )
}
#[test]
fn range_is_source_bound_and_preserves_original_endings() {
    let s = "\u{feff}flowchart TD\r\n  X --> Y\n  Y --> Z\r\n%% 메모\n";
    let next = range(s, 2, 3, "  X --> Y\n  X --> Z").unwrap();
    assert_eq!(next, s.replace("Y --> Z", "X --> Z"));
    assert_eq!(range(&next, 2, 3, "  X --> Y\n  Y --> Z").unwrap(), s);
    for (a, b, label) in [
        (0, 2, "A"),
        (1, 1, "@startuml"),
        (1, 3, "flowchart TD\nA -->"),
        (1, 99, "a"),
        (2, 1, "A"),
        (2, 2, "a\rb"),
    ] {
        assert!(range(s, a, b, label).is_err());
    }
    let old = format!("range:{}:2:3", source::revision(s));
    assert!(source::edit(&next, &old, "  A --> Z").is_err());
    assert!(
        range(
            "@startuml\nA -> B\n@enduml",
            2,
            2,
            "!includeurl https://example.invalid"
        )
        .is_err()
    );
}
#[test]
fn references_move_together_and_comments_and_display_names_are_opaque() {
    let s = "flowchart TD\r\n%% A\r\nA --> B[\"A\"]\r\nB --> A\r\n";
    let field = &source::inspect(s).unwrap()["fields"][0];
    let id = field["id"].as_str().unwrap();
    assert_eq!(
        source::edit(s, id, "접수").unwrap(),
        "flowchart TD\r\n%% A\r\n접수 --> B[\"A\"]\r\nB --> 접수\r\n"
    );
    for invalid in ["B", "A-->B", "end", "a b", "a\nb"] {
        assert!(source::edit(s, id, invalid).is_err());
    }
    assert!(source::edit(&s.replace("%% A", "%% X"), id, "접수").is_err());
}
#[test]
fn typed_values_and_branch_names() {
    let s = "@startjson\n{\"value\": [false, 5, \"false 5\"]}\n@endjson";
    let fields = source::inspect(s).unwrap()["fields"].clone();
    assert_eq!(fields.as_array().unwrap().len(), 2);
    let id = fields[0]["id"].as_str().unwrap();
    assert_eq!(
        source::edit(s, id, "true").unwrap(),
        s.replacen("false", "true", 1)
    );
    assert!(source::edit(s, id, "2").is_err());
    let id = fields[1]["id"].as_str().unwrap();
    assert!(source::edit(s, id, "NaN").is_err());
    assert_eq!(
        source::edit(s, id, "0.25").unwrap(),
        s.replacen('5', "0.25", 1)
    );
    let branch = "gitGraph\ncommit\nbranch feature\ncommit\ncheckout main\nmerge feature";
    let fields = source::inspect(branch).unwrap()["fields"].clone();
    let id = fields[0]["id"].as_str().unwrap();
    assert_eq!(
        source::edit(branch, id, "review").unwrap(),
        branch.replace("feature", "review")
    );
}
fn visible(svg: &str, label: &str) -> bool {
    svg.split("<text ")
        .skip(1)
        .filter_map(|s| s.split_once('>')?.1.split_once("</text>").map(|v| v.0))
        .collect::<String>()
        .contains(label)
}

fn typed(src: &str, before: &str, info: &Value) -> Option<(String, String, String, String)> {
    for slot in ["edits", "fields"]
        .iter()
        .flat_map(|k| info[*k].as_array().unwrap())
    {
        let orig = slot["label"].as_str()?;
        let val = match slot["kind"].as_str()? {
            "number" => "735",
            "boolean" if orig == "true" => "false",
            "boolean" => "true",
            _ => "ReviewX",
        };
        let id = slot["id"].as_str()?;
        let Ok(next) = source::edit(src, id, val) else {
            continue;
        };
        let Ok(out) = standalone::render(source::format(src), &next) else {
            continue;
        };
        if before == out.svg || !visible(&out.svg, val) {
            continue;
        }
        let updated = source::inspect(&next).unwrap();
        let back = ["fields", "edits"]
            .iter()
            .flat_map(|k| updated[*k].as_array().unwrap())
            .any(|s| {
                s["label"] == val
                    && source::edit(&next, s["id"].as_str().unwrap(), orig).is_ok_and(|v| v == src)
            });
        if back {
            return Some((id.into(), val.into(), next, slot["kind"].as_str()?.into()));
        }
    }
    None
}

type Trial = (String, String, String, String);

fn range_trial(src: &str, before: Option<&str>, pair: &Value) -> Option<Trial> {
    let pattern = pair[0].as_str()?;
    let value = pair[1].as_str()?;
    let from = src.find(pattern)?;
    let to = src.rfind(pattern)? + pattern.len();
    let first = 1 + src[..from].matches('\n').count();
    let last = 1 + src[..to].matches('\n').count();
    let old = src
        .lines()
        .skip(first - 1)
        .take(last - first + 1)
        .collect::<Vec<_>>()
        .join("\n");
    let change = old.replace(pattern, value);
    let id = format!("range:{}:{first}:{last}", source::revision(src));
    let next = source::edit(src, &id, &change).ok()?;
    if next != src.replace(pattern, value) {
        return None;
    }
    let out = source::original_preview(&next, "").ok()?;
    let svg = out["svg"].as_str()?;
    let mode = if let Some(before) = before {
        if svg == before
            || range(&next, first, first + change.matches('\n').count(), &old).ok()? != src
        {
            return None;
        }
        if value.contains("ReviewX") && !visible(svg, "ReviewX") {
            return None;
        }
        "range"
    } else {
        "repair"
    };
    Some((id, change, next, mode.into()))
}

#[test]
#[ignore = "requires public corpus"]
fn side_panel_corpus() {
    use std::fs;
    let cases: Vec<Value> =
        serde_json::from_slice(&fs::read(".tools/corpus/examples.json").unwrap()).unwrap();
    let previous: Value = serde_json::from_str(include_str!("round1-baseline.json")).unwrap();
    let mut report = vec![];
    let ranges: Value = serde_json::from_str(include_str!("panel-ranges.json")).unwrap();
    fs::create_dir_all("target/panel-svg").unwrap();
    for (i, case) in cases.iter().enumerate() {
        let src = case["source"].as_str().unwrap();
        let key = format!(
            "{}/{}/{}",
            case["format"].as_str().unwrap(),
            case["page"].as_str().unwrap(),
            case["number"]
        );
        assert_eq!(previous[&key][0], case["sha256"]);
        if previous[&key][2] != 0 {
            continue;
        }
        let info = source::inspect(src).unwrap();
        let before = standalone::render(source::format(src), src)
            .ok()
            .map(|out| out.svg);
        let trial = before
            .as_ref()
            .and_then(|svg| typed(src, svg, &info))
            .or_else(|| range_trial(src, before.as_deref(), &ranges[&key]));
        if let Some((_, _, ref next, _)) = trial {
            let out = standalone::render(source::format(src), next).unwrap();
            fs::write(format!("target/panel-svg/{i}.svg"), out.svg).unwrap();
        }
        let preview = source::original_preview(src, "").ok();
        if before.is_some() {
            assert!(preview.is_some(), "{key}");
        }
        report.push(json!({"index":i,"key":key,"strict":before.is_some(),"rendered":preview.is_some(),"sha256":case["sha256"],"trial":trial,"fields":info["fields"].as_array().unwrap().len()}));
    }
    fs::write(
        "target/panel-results.json",
        serde_json::to_vec(&report).unwrap(),
    )
    .unwrap();
    let missing: Vec<_> = report
        .iter()
        .filter(|v| !v["trial"].is_array())
        .map(|v| &v["key"])
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
    assert_eq!(report.len(), 342);
}
