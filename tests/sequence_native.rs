use flow_intelligence::standalone::render;

#[test]
fn temporal_order_nested_frames_and_activation() {
    let out = render(
        "mermaid",
        r#"sequenceDiagram
    autonumber
    actor User as 신청자
    participant API as 업무 서버
    User->>+API: 승인 요청
    alt 유효
        loop 검증
            API->>API: 상태 확인
        end
    else 오류
        Note over User,API: <script>테스트</script>
    end
    API-->>-User: 처리 결과
    par 이메일
        API->>User: 확인
    and 문자
        API->>User: 알림
    end"#,
    )
    .unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    let svg = out.svg;
    assert_eq!(svg.matches("class=\"fragment\"").count(), 3);
    assert_eq!(svg.matches("class=\"activation\"").count(), 1);
    assert_eq!(svg.matches("class=\"message\"").count(), 5);
    assert_eq!(svg.matches("class=\"lifeline\"").count(), 2);
    assert_eq!(
        svg.matches("data-flow-box=").count(),
        svg.matches("<text ").count()
    );
    assert!(svg.contains(">5</text>"));
    assert!(svg.contains("stroke-dasharray="));
    assert!(!svg.contains("<script>"));
    assert!(svg.contains("&lt;script&gt;"));
    assert!(svg.find("상태 확인").unwrap() < svg.find("처리 결과").unwrap());
}

#[test]
fn plantuml_return_and_declaration() {
    let out = render(
        "plantuml",
        r#"@startuml
participant "서비스" as S
participant "승인부" as B
autonumber 3 2
S -> B ++ : review()
note right of B
검토 중
end note
return 완료
@enduml"#,
    )
    .unwrap();
    assert!(out.unsupported.is_empty());
    for word in [
        "서비스",
        "승인부",
        "검토 중",
        "완료",
        ">5</text>",
        "class=\"activation\"",
    ] {
        assert!(out.svg.contains(word), "{word}")
    }
}

#[test]
fn zen_call_stack_handles_conditional_returns() {
    let out = render(
        "mermaid",
        "zenuml\nClient->Service.pay() {\nDb.check() {\nif(valid) {\nreturn ok\n}\n}\n}",
    )
    .unwrap();
    assert_eq!(out.svg.matches("class=\"message\"").count(), 3);
    assert_eq!(out.svg.matches("class=\"activation\"").count(), 2);
    assert!(out.svg.contains(">ok</text>"));
}

#[test]
fn reject_incomplete_calls_and_warn_for_external_links() {
    for s in [
        "A ->> : test",
        "A -> B\nelse Invalid",
        "deactivate A",
        "alt open\nA->B: test",
        "unsupported free text",
    ] {
        assert!(
            render("mermaid", &format!("sequenceDiagram\n{s}")).is_err(),
            "{s}"
        )
    }
    assert!(render("mermaid", "zenuml\nA.one() {").is_err());
    let out = render(
        "mermaid",
        "sequenceDiagram\nA->B: ok\nlink A: Docs @ https://example.com",
    )
    .unwrap();
    assert!(!out.unsupported.is_empty());
    assert!(!out.svg.contains("https://example.com"));
}

#[test]
fn plantuml_decorations_are_text_only() {
    let out = render(
        "plantuml",
        r#"@startuml
header
공통 머리말
endheader
sprite mark <svg>
<script>alert(1)</script>
</svg>
actor User [[https://example.org]]
User -> Service : 확인 <$mark>
return 처리됨
legend top
내용
end legend
caption 회신 절차
@enduml"#,
    )
    .unwrap();
    for s in ["공통 머리말", "확인", "처리됨", "내용", "회신 절차"] {
        assert!(out.svg.contains(s));
    }
    assert!(!out.svg.contains("example.org"));
    assert!(!out.svg.contains("alert("));
    assert!(!out.unsupported.is_empty());
}

#[test]
fn plantuml_timing_uses_shared_axis_and_rejects_invalid_values() {
    let out = render(
        "plantuml",
        r#"@startuml
clock clk with period 2
binary "신호" as D
analog "전압" as V
concise "상태" as S
@0
D is low
V is 0
S is 준비
@clk*2 as :active
D is high
V is 1
S is 진행
@:active+1
D is low
D -> S : 완료
@enduml"#,
    )
    .unwrap();
    assert_eq!(out.svg.matches("class=\"waveform\"").count(), 3);
    assert!(out.svg.contains("진행"));
    assert!(out.svg.contains("완료"));
    assert_eq!(
        out.svg.matches("data-flow-box=").count(),
        out.svg.matches("<text ").count()
    );
    for t in ["NaN", "@1.2.3", "@2026/02/31", ":bad"] {
        assert!(
            render(
                "plantuml",
                &format!("@startuml\nbinary D\n@{t}\nD is high\n@enduml")
            )
            .is_err(),
            "{t}"
        )
    }
}

#[test]
fn sequence_semantic_styles_and_timed_messages() {
    let annotated = render(
        "plantuml",
        r#"@startuml
skinparam sequenceArrowThickness 3
box "업무 그룹" #LightBlue
participant A #Lavender
actor B
end box
A -[#red]> B : 요청
activate B #Gold
hnote over B #Aqua : 처리중
B -->(35) A : 응답
deactivate B
@enduml"#,
    )
    .unwrap();
    assert!(
        annotated.unsupported.is_empty(),
        "{:?}",
        annotated.unsupported
    );
    for token in [
        "업무 그룹",
        "LightBlue",
        "Lavender",
        "Aqua",
        "Gold",
        "stroke=\"red\"",
        "stroke-width=\"3\"",
        "<path class=\"note\"",
    ] {
        assert!(annotated.svg.contains(token), "missing {token}");
    }
    let delayed = render("plantuml", "@startuml\nA ->(25) B: 전달\n@enduml").unwrap();
    let instant = render("plantuml", "@startuml\nA -> B: 전달\n@enduml").unwrap();
    assert_ne!(instant.svg, delayed.svg);
    let invalid = render(
        "plantuml",
        "@startuml\nparticipant A #url(abc)\nA -> B: safe\n@enduml",
    )
    .unwrap();
    assert!(!invalid.unsupported.is_empty());
    assert!(!invalid.svg.contains("url(abc)"));
}

#[test]
fn frame_and_delay_styles_affect_only_their_scope() {
    let source = "@startuml\n<style>\nlifeLine {\nLineStyle 0\n}\ndelay {\nLineStyle 1-4\n}\n</style>\nmainframe **검토** __처리__\nalt#Gold #LightBlue 성공\nA->B: 요청\n... 대기 ...\nelse #Pink 오류\nA<-B: 재시도\nend\n@enduml";
    let out = render("plantuml", source).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for token in [
        "stroke-dasharray=\"none\"",
        "stroke-dasharray=\"1 4\"",
        "Gold",
        "LightBlue",
        "Pink",
        "text-decoration=\"underline\"",
        "font-weight=\"700\"",
        "대기",
    ] {
        assert!(out.svg.contains(token), "{token}");
    }
    let mm = render(
        "mermaid",
        "sequenceDiagram\nrect rgb(200, 20, 30)\nA->>B: 전송\nend",
    )
    .unwrap();
    assert!(mm.svg.contains("fill=\"#c8141e\""));
    assert!(mm.unsupported.is_empty());
}

#[test]
fn numbered_messages_formats_resume_and_nested_counters() {
    let out = render(
        "plantuml",
        r#"@startuml
autonumber 8 2 "<b>[000]"
A -> B: request
autonumber stop
B --> A: pause
autonumber resume 5 "<font color=red><b>message 0"
A -> B: one
B --> A: two
autonumber 1.2.3
A -> B: %autonumber%
autonumber inc A
A -> B: request
autonumber inc B
B --> A: response
note left: Current **%autonumber%** and <U+0025>
@enduml"#,
    )
    .unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for value in [
        ">[008]<",
        "message 10",
        "message 15",
        "1.2.3",
        "2.1.1",
        "2.2.1",
        "fill=\"red\"",
        "and %",
    ] {
        assert!(out.svg.contains(value), "{value}")
    }
    assert_eq!(out.svg.matches("class=\"autonumber\"").count(), 6);
    assert!(
        render(
            "plantuml",
            "@startuml\nautonumber 1.1\nautonumber inc Z\nA -> B\n@enduml"
        )
        .is_err()
    );
}

#[test]
fn teoz_duration_anchors_and_synchronized_rows() {
    let src = "@startuml\n!pragma teoz true\n{first} A ->(10) B: request\\nwith second line\n& B ->(10) C: log\n{last} B --> A: response\n{first} <-> {last}: elapsed\n@enduml";
    let out = render("plantuml", src).unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    assert!(out.svg.contains("class=\"duration\""));
    let times = out
        .svg
        .split("class=\"message\"")
        .skip(1)
        .map(|s| {
            s.split_once("<path d=\"M")
                .unwrap()
                .1
                .split_once(' ')
                .unwrap()
                .1
                .split_once('L')
                .unwrap()
                .0
        })
        .collect::<Vec<_>>();
    assert_eq!(times[0], times[1]);
    assert_ne!(times[1], times[2]);
    assert!(render("plantuml", &src.replace("<-> {last}", "<-> {missing}")).is_err());
}

#[test]
fn sequence_scoped_styles_are_applied_to_the_requested_objects() {
    let out = render(
        "plantuml",
        r#"@startuml
<style>
/* root properties */
document { BackgroundColor: darkblue; }
root { FontColor #?black:white; LineColor white; }
sequenceDiagram {
  .primary {FontColor: darkred; FontSize: 24; FontStyle: italic; BackGroundColor: #ffe6e6;}
  arrow {LineColor: #ff6600; FontColor: #0000ff;}
}
</style>
participant "개발" as A <<primary>>
participant B
A -> B: 요청
@enduml"#,
    )
    .unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for attr in [
        "fill=\"darkred\"",
        "font-size=\"24\"",
        "font-style=\"italic\"",
        "fill=\"#ffe6e6\"",
        "fill=\"#0000ff\"",
        "stroke=\"#ff6600\"",
        "fill=\"white\"",
        "fill=\"darkblue\"",
    ] {
        assert!(out.svg.contains(attr), "{attr}");
    }
    assert!(out.svg.contains("fill=\"white\" data-flow-box="));
}

#[test]
fn sequence_layout_uses_safe_title_actor_lifeline_and_dynamic_creation_styles() {
    let out = render(
        "plantuml",
        r#"@startuml
skinparam titleBorderThickness 3
skinparam titleBorderColor red
skinparam titleBackgroundColor Aqua-CadetBlue
skinparam sequence {
LifeLineBorderColor blue
LifeLineBackgroundColor #A9DCDF
ParticipantFontSize 19
ParticipantFontName Impact
}
title 검토
actor A #red/yellow
A -> B: start
activate B
B --> A: finish
deactivate B
@enduml"#,
    )
    .unwrap();
    assert!(out.unsupported.is_empty(), "{:?}", out.unsupported);
    for attr in [
        "<linearGradient",
        "stroke=\"blue\"",
        "stroke-width=\"3\"",
        "fill=\"#A9DCDF\"",
        "font-size=\"19\"",
        "font-family=\"Impact, sans-serif\"",
    ] {
        assert!(out.svg.contains(attr), "{attr}");
    }
    let zen = render("mermaid", "zenuml\n// first message\nnew Service()").unwrap();
    assert!(zen.unsupported.is_empty());
    assert!(zen.svg.contains("first message"));
    let malicious=render("plantuml","@startuml\n<style>\nparticipant {FontName: A\" onmouseover=\"x; FontColor: url(https://bad); Unknown: bad;}\n</style>\nA -> B: safe\n@enduml").unwrap();
    assert!(!malicious.unsupported.is_empty());
    assert!(!malicious.svg.contains("onmouseover") && !malicious.svg.contains("https://bad"));
}
