use flow_intelligence::{exchange, formula::compile, parse};
use serde_json::json;

const JS: &str = include_str!("../examples/formulas/javascript.mumu");
const FORMULA: &str = include_str!("../examples/formulas/purchase.mumu");

#[test]
fn object_and_spreadsheet_share_inputs_nodes_and_return_paths() {
    for input in [
        "{}",
        r#"{"금액":999999,"요청자":"김 \"팀장\""}"#,
        r#"{"금액":1000000}"#,
    ] {
        let compiled = compile(JS, input).unwrap();
        assert_eq!(compiled, compile(FORMULA, input).unwrap());
        let result = exchange("formula", &json!([JS, input]).to_string()).unwrap();
        assert_eq!(result["content"], compiled);
        assert_eq!(result["inputs"], json!({"금액":1200000,"요청자":"김무무"}));
    }
    let literal = r#"{"요청자":"${금액} // ' -> \"다음\""}"#;
    let d = parse(&compile(JS, literal).unwrap()).unwrap();
    assert_eq!(d.nodes[0].label, "${금액} // ' -> \"다음\" 구매 요청");
    assert_eq!(d.edges.len(), 5);
    assert!(d.edges.iter().any(|e| e.from == "보완" && e.to == "검토"));
}

#[test]
fn strict_json_and_loose_objects_respect_variable_and_branch_order() {
    let source = r#"
      // 제목에 있는 주석 기호는 문자열로 남는다.
      { steps:[
        {start:"여기",next:'gate'},
        {id:'gate',decision:'검토?',branches:{"승인":'done',반려:'gate',보류:'done',},},
        {id:'done',end:'${a}'},
      ],
      vars:{ z:'=total * 2', a:'=IF(enabled, z, 0)' },
      /* 외부 값 */ inputs:{ total: 1.25, enabled:true, },
      title:'Kim\'s /*팀*/ // \uD83D\uDC4B',
    }; "#;
    let flow = compile(source, "{}").unwrap();
    let d = parse(&flow).unwrap();
    assert_eq!(d.nodes[2].label, "2.5");
    assert_eq!(d.title, "Kim's /*팀*/ // 👋");
    assert!(flow.find("\"승인\"").unwrap() < flow.find("\"반려\"").unwrap());
    assert_eq!(d.edges.len(), 4);
    let strict = r#"{"title":"검토","steps":[{"start":"${who}"},{"task":"검토"},{"end":"끝"}],"inputs":{"who":"신청"}} "#;
    let d = parse(&compile(strict, r#"{"who":"팀장"}"#).unwrap()).unwrap();
    assert_eq!(d.nodes[0].label, "팀장");
    assert_eq!(d.edges.len(), 2);
}

#[test]
fn objects_reject_code_unknown_names_invalid_graphs_and_excessive_data() {
    for invalid in [
        "{title:'x',steps:[{task:fetch('url')}]}",
        "{title:'x',steps:[{task:'${fetch(1)}'}]}",
        "{title:'x',steps:[{task:'=fetch(1)'}]}",
        "{title:'x',steps:[{task:'x'}]}; alert(1)",
        "{title:'x',title:'z',steps:[{end:'done'}]}",
        "{title:'x',steps:[{start:'x',task:'y'}]}",
        "{title:'x',steps:[{task:'x',branches:{yes:'x',no:'y'}}]}",
        "{title:'x',steps:[{task:'x',next:'missing'}]}",
        "{title:'x',steps:[{end:'x',next:'missing'}]}",
        "{title:'x',steps:[{task:'x',typo:'y'}]}",
        "{title:'x',steps:[{decision:'x',branches:{yes:'y'}}]}",
        "{title:'x',steps:[{decision:'x'}]}",
        "{title:'x',steps:[{end:'foo'}],inputs:{a:null}}",
        "{title:'x',steps:[{end:'foo'}],inputs:{a:[]}}",
        "{title:'x',steps:[{end:'foo'}],inputs:{a:1e30}}",
        "{title:'x',steps:[{end:'foo'}],vars:{a:'=1,2'}}",
        "{title:'x',steps:[{end:'foo'}],vars:{a:'=1/0'}}",
        "{title:'x',steps:[{end:'foo'}],vars:{a:'${b}'}}",
        "{title:'x',steps:[{end:'foo'}],vars:{a:'${b'}}",
        "{ /*",
    ] {
        assert!(compile(invalid, "{}").is_err(), "{invalid}");
    }
    for input in [
        r#"{"금액":"0"}"#,
        r#"{"검토자":"허용"}"#,
        r#"{"요청자":[]}"#,
    ] {
        assert!(compile(JS, input).is_err());
    }
    let unknown = compile(JS, r#"{"세금":0}"#).unwrap_err();
    assert!(unknown.contains("inputs") && unknown.contains("세금"));
    let too_many = format!("{{title:'길이',steps:[{}]}}", "{task:'a'},".repeat(257));
    assert!(compile(&too_many, "{}").unwrap_err().contains("256"));
    let missing = JS.replace("next: '검토'", "next: '잘못된단계'");
    assert!(compile(&missing, "{}").unwrap_err().contains("9행"));
}

#[test]
fn explicit_links_keep_multiple_starts_joins_and_return_paths_in_order() {
    let object = r#"{
      links: [
        {from:'a',to:'c'}, {from:'b',to:'c'},
        {from:'c',to:'a',when:'보완'}, {from:'c',to:'d',when:'진행'},
      ],
      title:'정산',
      steps:[
        {id:'a',start:'수기'}, {id:'b',start:'자동'},
        {id:'c',decision:'확인'}, {id:'d',end:'완료'},
      ],
    }"#;
    let functions = r#"=흐름("정산")
=시작("a","수기")
=시작("b","자동")
=조건("c","확인")
=종료("d","완료")
=연결("a","c")
=연결("b","c")
=연결("c","a","보완")
=연결("c","d","진행")"#;
    assert_eq!(
        compile(object, "{}").unwrap(),
        compile(functions, "{}").unwrap()
    );
    let missing = object.replace("to:'a'", "to:'없음'");
    assert!(compile(&missing, "{}").unwrap_err().contains("4행"));
    for invalid in [
        object.replace("start:'수기'", "start:'수기',next:'c'"),
        object.replace(
            "decision:'확인'",
            "decision:'확인',branches:{보완:'a',진행:'d'}",
        ),
        object.replace("when:'보완'", "when:' '"),
        object.replace("from:'b'", "from:fetch(1)"),
        object.replace("to:'c'", "typo:'c'"),
        object.replace("to:'c'", "to:'bad id'"),
        object.replace("from:'b',", ""),
        object.replace("from:'b',", "to:'d',"),
        "{title:'x',steps:[{end:'종료'}],links:[]}".to_owned(),
    ] {
        assert!(compile(&invalid, "{}").is_err(), "{invalid}");
    }
}
