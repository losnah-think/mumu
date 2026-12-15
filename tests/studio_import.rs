// CLI import must work with no desktop draw.io, Java, Python or Node on PATH.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn run(lang: &str, input: &Path, output: Option<&Path>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mumu"));
    cmd.env("PATH", "").arg(lang).arg(input);
    if let Some(dest) = output {
        cmd.arg("-o").arg(dest);
    }
    cmd.output().unwrap()
}

#[test]
fn imports_both_graph_languages_as_native_cells() {
    for (command, path, nodes, edges) in [
        ("mermaid", "examples/compat/order.mmd", 3, 3),
        ("plantuml", "examples/compat/order.puml", 6, 6),
        ("mermaid", "examples/compat/review.mmd", 2, 3),
        ("plantuml", "examples/compat/review.puml", 2, 3),
    ] {
        let out = run(command, Path::new(path), None);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let xml = String::from_utf8(out.stdout).unwrap();
        assert!(xml.starts_with("<mxfile ") && xml.contains("구매 요청"));
        assert_eq!(xml.matches(" vertex=\"1\"").count(), nodes);
        assert_eq!(xml.matches(" edge=\"1\"").count(), edges);
        assert!(!xml.contains("data:image"));
        assert!(String::from_utf8_lossy(&out.stderr).contains("손실"));
        if path.contains("review") {
            assert!(xml.contains("shape=umlLifeline;"));
        } else {
            assert!(xml.contains("rhombus;") && xml.contains("반려"));
        }
    }
}

#[test]
fn refuses_invalid_or_unsupported_input_without_clobbering_files() {
    let dir = std::env::temp_dir().join(format!("flow-import-check-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let dest = dir.join("result.drawio");
    for (lang, path, text) in [
        ("mermaid", "wrong.mmd", "@startuml\nA->B: test\n@enduml"),
        ("mermaid", "syntax.mmd", "flowchart TB\nA -->"),
        ("mermaid", "pie.mmd", "pie\n \"Yes\": 50\n \"No\": 50"),
        ("plantuml", "incomplete.puml", "@startuml\nstart\n:review;"),
        (
            "plantuml",
            "more.puml",
            "@startuml\nA -> B : open\nnewpage\nA -> B : next\n@enduml",
        ),
        (
            "plantuml",
            "macro.puml",
            "@startuml\n!include other.puml\nA -> B : open\n@enduml",
        ),
        (
            "plantuml",
            "invalid.puml",
            "@startuml\nA -> B : \u{1}\n@enduml",
        ),
    ] {
        let input = dir.join(path);
        fs::write(&input, text).unwrap();
        let out = run(lang, &input, Some(&dest));
        assert!(!out.status.success() && !out.stderr.is_empty(), "{path}");
        assert!(!dest.exists());
        assert_eq!(fs::read_to_string(input).unwrap(), text);
    }
    let input = dir.join("reserved.mmd");
    fs::write(
        &input,
        "flowchart LR\n 0[\"A & B\"] --> 1@{shape: diam, label: \"결정\"}\n _source_0 --> 1",
    )
    .unwrap();
    assert!(run("mermaid", &input, Some(&dest)).status.success());
    let xml = fs::read_to_string(&dest).unwrap();
    assert!(xml.contains("value=\"A &amp; B\"") && xml.contains("rhombus;"));
    assert_eq!(xml.matches(" id=\"0\"").count(), 1);
    assert_eq!(xml.matches(" id=\"1\"").count(), 1);
    assert!(xml.contains("source=\"_source_0_\" target=\"_source_1\""));
    assert!(!run("mermaid", &input, Some(&dest)).status.success());
    assert_eq!(fs::read_to_string(&dest).unwrap(), xml);
    fs::remove_dir_all(dir).unwrap();
}
