use flow_intelligence::standalone::render;

#[test]
fn chart_geometry_and_click_coordinates() {
    for (input, token) in [
        (
            "pie showData title 분포\n\"수입\": 30\n\"지출\": 70",
            "A156",
        ),
        ("timeline\n2025 : 요청\n : 검토\n2026 : 승인", ">승인<"),
        (
            "journey\nsection 결재\n준비: 2: 나\n확인: 4: 부서",
            "<circle",
        ),
        (
            "xychart-beta\nx-axis [Jan,Feb]\ny-axis 0 --> 10\nline [2,8]\nbar [3,1]",
            "<polyline",
        ),
        ("radar-beta\naxis A,B,C\ncurve a{1,2,3}", "<polygon"),
        ("quadrantChart\n문서: [0.3,0.8]", ">문서<"),
        ("packet-beta\n+8: \"길이\"\n8-15: \"유형\"", ">유형<"),
        ("sankey-beta\nA,\"B,C\",2\n\"B,C\",D,3", ">B,C<"),
        ("treemap-beta\n\"A\"\n  \"B\":3\n  \"C\":1", ">B<"),
        (
            "gantt\ndateFormat YYYY-MM-DD\n검토 :a,2024-02-28,2d\n승인 :after a,1d",
            "2024-03-02",
        ),
        (
            "@startchart\nh-axis [A,B]\nv-axis 0 --> 50\nbar [22,30] #ff2200\n@endchart",
            "#ff2200",
        ),
        (
            "@startgantt\nProject starts 2026-01-01\n[검토] lasts 3 days\n[승인] starts at [검토]'s end and requires 1 day\n@endgantt",
            "2026-01-05",
        ),
    ] {
        let lang = if input.starts_with('@') {
            "plantuml"
        } else {
            "mermaid"
        };
        let out = render(lang, input).unwrap_or_else(|e| panic!("{input}: {e}"));
        assert!(out.svg.contains(token), "{input} missing {token}");
        assert!(out.svg.contains("viewBox="));
        assert!(out.svg.contains("data-flow-box="));
        assert_eq!(
            out.svg.matches("<text ").count(),
            out.svg.matches("data-flow-box=").count()
        );
        assert!(!out.svg.contains("NaN"));
        assert!(out.unsupported.is_empty(), "{input} {:?}", out.unsupported);
    }
}

#[test]
fn malformed_charts_do_not_fall_back_to_a_picture() {
    assert!(render("plantuml", "@startgantt\n[단계] invalid\n@endgantt").is_err());
    for invalid in [
        "pie\n\"총계\": -2",
        "pie\n\"x\": NaN",
        "pie\n\"x\":0",
        "packet\n3-0: \"X\"",
        "xychart\nline [2,bad]",
        "journey\ntask: 9: me",
        "sankey\nA,B,2\nB,A,4",
        "gantt\na:after b,1d",
        "gantt\na:a1,2025-02-29,1d",
        "radar-beta\naxis A,B,C\ncurve x{1,2}",
        "quadrantChart\nQ: [1.01,0]",
    ] {
        assert!(render("mermaid", invalid).is_err(), "{invalid}")
    }
    let out = render(
        "mermaid",
        "xychart\nunknown foo\nx-axis [<script>, B]\nbar [10,5]",
    )
    .unwrap();
    assert!(!out.unsupported.is_empty());
    assert!(!out.svg.contains("<script>"));
    assert!(out.svg.contains("&lt;script&gt;"));
}

#[test]
fn wardley_uses_visibility_evolution_and_declared_links() {
    let source = "wardley-beta\ntitle 서비스\nanchor 고객 [1,0]\ncomponent API [0.5,0.5]\n고객 -> API\nevolve API 0.9\nnote \"전환\" [0.35, 0.7]";
    let result = render("mermaid", source).unwrap();
    assert!(result.unsupported.is_empty());
    for token in [
        "M88 71 L538 294",
        "stroke-dasharray",
        ">고객<",
        ">API<",
        ">전환<",
    ] {
        assert!(result.svg.contains(token), "{token} missing");
    }
    for bad in [
        "component API [0.1,1.2]",
        "component A [0.4,0.5]\nA -> B",
        "component A [NaN,0.7]",
    ] {
        assert!(render("mermaid", &format!("wardley-beta\n{bad}")).is_err());
    }
}

#[test]
fn venn_regions_keep_labels_and_nested_text() {
    let source = "venn-beta\nset A[\"영역 1\"]:10\ntext one[\"내용\"]\nset B[\"영역 2\"]\nunion B,A[\"접점\"]:3\ntext link[\"A & B\"]";
    let result = render("mermaid", source).unwrap();
    assert_eq!(result.svg.matches("<circle ").count(), 2);
    assert!(!result.unsupported.is_empty());
    for token in [">내용<", ">접점<", ">3<", "A &amp; B"] {
        assert!(result.svg.contains(token));
    }
    for bad in ["set A\nunion A,B", "set A\nset A", "set A:-2"] {
        assert!(render("mermaid", &format!("venn-beta\n{bad}")).is_err());
    }
}

#[test]
fn creole_emphasis_lists_code_and_cells_are_rendered_and_escaped() {
    let source = "@startcreole\n==업무 제목\n* **강조**\n* //기울임//\n<code>\nlet a = 1;\nlet b = 2;\n</code>\n<#ccc>|= 열1 |= 열2 |\n| <U+221E> | <U+0025>random() |\n<img:https://example.invalid/remote>\n@endcreole";
    let result = render("plantuml", source).unwrap();
    for token in [
        ">업무 제목<",
        "font-weight=\"bold\"",
        ">강조<",
        ">기울임<",
        "font-family=\"monospace\"",
        ">열1<",
        ">∞<",
        ">%random()<",
        "<rect ",
    ] {
        assert!(result.svg.contains(token), "missing {token}");
    }
    assert!(!result.svg.contains("example.invalid"));
    assert!(!result.svg.contains("**강조**"));
    assert!(!result.unsupported.is_empty());
}

#[test]
fn formula_symbols_fractions_and_scripts_have_independent_positions() {
    for source in [
        "@startmath\nf(t)=(a_0)/2+sum_(n=1)^ooa_n\n@endmath",
        r"@startlatex
\frac{a_i}{2} + \sum_{i=0}^{n-1} (a_i + b_i^2)
@endlatex",
    ] {
        let result = render("plantuml", source).unwrap();
        assert!(result.svg.contains(">∑<"));
        assert!(result.svg.contains("<path "));
        assert!(!result.svg.contains("sum_"));
        assert_eq!(
            result.svg.matches("<text ").count(),
            result.svg.matches("data-flow-box=").count()
        );
    }
    assert!(render("plantuml", "@startlatex\n\\frac{a}\n@endlatex").is_err());
}

#[test]
fn calendar_skips_weekends_and_holidays_and_keeps_labels_off_task_rows() {
    let input = "@startgantt\nProject starts the 3rd of January 2025\nsaturday are closed\nsunday are closed\n2025-01-06 is closed\n[검토] as [A] requires 2 days and is colored in Lavender/LightBlue\n2025-01-06 to 2025-01-07 are named [심사 기간]\n2025-01-06 is colored in Salmon\n@endgantt";
    let result = render("plantuml", input).unwrap();
    assert!(result.unsupported.is_empty(), "{:?}", result.unsupported);
    for token in ["2025-01-08", "Lavender", "LightBlue", "Salmon", "심사 기간"] {
        assert!(result.svg.contains(token), "{token}")
    }
    let override_day = input.replace(
        "2025-01-06 is closed",
        "2025-01-06 is closed\n2025-01-04 is open",
    );
    let output = render("plantuml", &override_day).unwrap();
    assert!(output.svg.contains("2025-01-05"));
    let invalid = input.replace("Lavender", "url(malicious)");
    let result = render("plantuml", &invalid).unwrap();
    assert!(!result.unsupported.is_empty());
    assert!(!result.svg.contains("malicious"));
}

#[test]
fn person_days_and_axis_customizations_change_geometry() {
    let output = render(
        "plantuml",
        "@startgantt\nProject starts 2025-02-03\n[A] on {Kim:50%} requires 2 days\n@endgantt",
    )
    .unwrap();
    assert!(output.svg.contains("2025-02-07") && output.svg.contains("Kim 50%"));
    let output=render("plantuml","@startchart\nh-axis [A,B,C] grid\nv-axis 0 --> 100 spacing 25\nline [23,45,67]\nannotation \"기준\" at (B,45) <<arrow>>\n@endchart").unwrap();
    assert!(output.unsupported.is_empty());
    assert!(output.svg.contains(">25<") && output.svg.contains(">기준<"));
}

#[test]
fn calendar_window_expands_for_labels_and_respects_print_bounds() {
    let src = "@startgantt\nProject starts 2026-01-01\n2026/01/02 to 2026/01/04 are named [정기 휴무]\n2026/03/01 is colored in #fed\n[점검] happens 40 days after start\n@endgantt";
    let auto = render("plantuml", src).unwrap();
    for value in ["2026-01-01", "정기 휴무", "2026-03-02", "#fed", "점검"] {
        assert!(auto.svg.contains(value), "{value}");
    }
    let clipped = render(
        "plantuml",
        &src.replace(
            "@startgantt",
            "@startgantt\nPrint between 2026-02-01 and 2026-02-28",
        ),
    )
    .unwrap();
    assert!(!clipped.svg.contains("정기 휴무"));
    assert!(clipped.svg.contains("점검"));
}

#[test]
fn gantt_styles_arrows_and_shared_rows_render_real_schedule() {
    let source = r#"@startgantt
<style>
ganttDiagram {
 task {
  BackgroundColor GreenYellow
  LineColor Green
 }
 undone {
  BackgroundColor Red
 }
}
</style>
Project starts 2026-01-01
today is 5 days after start and is colored in #AAF
[작성] requires 2 days and is 50% completed
[작성] -[dotted]-> [검토]
[승인] starts 3 days after [검토]'s end with Blue bold link and lasts 3 days
[승인] displays on same row as [작성]
legend
|= Color |= Type |
|<#gray> | Ready |
end legend
@endgantt"#;
    let out = render("plantuml", source).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for attr in [
        "GreenYellow",
        "Red",
        "#AAF",
        "stroke=\"Blue\"",
        "stroke-dasharray=\"2 4\"",
        "검토",
        "Ready",
    ] {
        assert!(out.svg.contains(attr), "{attr}")
    }
    assert_eq!(out.svg.matches("class=\"dependency\"").count(), 2);
    assert!(
        !render("plantuml", &source.replace("GreenYellow", "url(bad)"))
            .unwrap()
            .unsupported
            .is_empty()
    );
}

#[test]
fn timeline_color_variables_and_wrapping() {
    let source = "---\nconfig:\n  theme: dark\n  themeVariables:\n    cScale0: '#ab1234'\n    cScaleLabel0: '#abcdef'\n---\ntimeline TD\nsection 준비 <br> 단계\n1차: 검토 <br> 완료";
    let out = render("mermaid", source).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for attr in ["#ab1234", "#abcdef", "#1f2637", ">검토<", ">완료<"] {
        assert!(out.svg.contains(attr), "{attr}")
    }
}
