use flow_intelligence::{exchange, formula::compile, parse};
use serde_json::json;

const SIMPLE: &str = include_str!("../examples/formulas/simple.mumu");
const PURCHASE: &str = include_str!("../examples/formulas/purchase.mumu");
const VALUES: &str = include_str!("../examples/formulas/inputs.json");

#[test]
fn everyday_words_and_keyboard_arrows_keep_both_branches() {
    let simple = compile(SIMPLE, "{}").unwrap();
    assert_eq!(simple, compile(&SIMPLE.replace('→', "->"), "{}").unwrap());
    let d = parse(&simple).unwrap();
    assert_eq!(d.nodes.len(), 5);
    assert_eq!(d.edges.len(), 5);
    for (a, b, guard) in [
        ("보완", "검토", ""),
        ("_n3", "발주", "승인"),
        ("_n3", "보완", "반려"),
    ] {
        assert!(
            d.edges
                .iter()
                .any(|e| e.from == a && e.to == b && e.label == guard)
        );
    }
    let line = compile(
        "\u{feff}# 설명\r\n흐름 신청\r\n시작 접수\r\n처리\r\n종료 완료",
        "{}",
    )
    .unwrap();
    assert_eq!(parse(&line).unwrap().edges.len(), 2);
}

#[test]
fn external_values_are_typed_local_and_escaped() {
    let flow = compile(PURCHASE, VALUES).unwrap();
    assert!(flow.contains("구매팀 구매 요청"));
    assert!(flow.contains("담당자 검토"));
    assert!(!flow.contains("80000"));
    let input = json!([PURCHASE, VALUES]).to_string();
    let result = exchange("formula", &input).unwrap();
    assert_eq!(result["content"], flow);
    assert_eq!(result["inputs"], json!({"금액":1200000,"요청자":"김무무"}));
    for (amount, role) in [(999999, "담당자"), (1000000, "팀장")] {
        let values = json!({"금액":amount,"요청자":"\" # -> 검토 { }"}).to_string();
        let d = parse(&compile(PURCHASE, &values).unwrap()).unwrap();
        assert_eq!(d.nodes[0].label, "\" # -> 검토 { } 구매 요청");
        assert_eq!(d.nodes[1].label, format!("{role} 검토"));
        assert_eq!((d.nodes.len(), d.edges.len()), (5, 5));
    }
    assert!(
        compile(PURCHASE, "{}")
            .unwrap()
            .contains("김무무 구매 요청")
    );
}

#[test]
fn explicit_connections_allow_many_starts_and_joins() {
    let source = r#"=흐름("정산")
=입력("금액",950)
=변수("합계",SUM(금액,100))
=시작("a","수기")
=시작("b","자동")
=조건("c",합계 & "원 확인")
=종료("d","완료")
=연결("a","c")
=연결("b","c")
=연결("c","a","보완")
=연결("c","d","진행")"#;
    let d = parse(&compile(source, "{}").unwrap()).unwrap();
    assert_eq!(d.nodes[2].label, "1050원 확인");
    assert_eq!(d.edges.len(), 4);
    assert_eq!(d.edges[1].from, "b");
    assert_eq!(d.edges[2].to, "a");
    assert!(compile(source, r#"{"합계":0}"#).is_err());
}

#[test]
fn invalid_inputs_and_missing_destinations_never_produce_partial_flow() {
    for input in [
        "[]",
        "null",
        "{}",
        r#"{"금액":"80000"}"#,
        r#"{"금액":1e30}"#,
        r#"{"금액":[]}"#,
        r#"{"이름":"신청자"}"#,
    ] {
        assert_eq!(compile(PURCHASE, input).is_ok(), input == "{}");
    }
    for row in [
        "=단계(미등록)",
        "=단계(\"과정\",\"완료\",\"없음\")",
        "확인? 승낙 → 신청 | 반려",
        "=입력(\"true\",1)",
        "=단계(1/0)",
        "=단계(IMPORTXML(\"x\"))",
        "=단계(\"유효하지 않은 ID\",\"단계\")",
        "=시작(\"a\",\"중복\")",
    ] {
        let e = compile(&format!("흐름 확인\n# 설명\n시작 a = 접수\n{row}"), "{}").unwrap_err();
        assert!(e.contains("4행"), "{e}");
    }
    assert!(
        compile(
            "흐름 신청\n=입력(\"금액\",1)\n=입력(\"금액\",2)\n종료 끝",
            "{}"
        )
        .is_err()
    );
    assert!(compile(&format!("흐름 테스트\n{}", "업무\n".repeat(257)), "{}").is_err());
}
