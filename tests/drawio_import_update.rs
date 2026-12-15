use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, read::DeflateDecoder, write::DeflateEncoder};
use flow_intelligence::drawio_import::{export, import, svg, update};
use percent_encoding::{NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use std::io::{Read, Write};

const MODEL: &str = r##"<mxGraphModel grid='0' dx='100' custom="원안">
  <preferences><flag key="value">원안</flag></preferences>
  <root>
    <mxCell id='0'/><mxCell id='1' parent='0' value='원안'/>
    <mxCell id="G" vertex="1" style="swimlane;" parent="1" value='영업'/>
    <mxCell id='a' parent='G' vertex='1' value = '원안' style='fillColor=#112233;'>
      <mxGeometry as="geometry" x="-12" y="44" width="40" height="70"/>
      <extra><field key="a">원안</field></extra>
    </mxCell>
    <UserObject id='b-2' label="검토 &amp; 승인" link="https://example.invalid/" custom="검토 &amp; 승인">
      <mxCell vertex="1" parent="G"><mxGeometry x="16" width="80" as="geometry"/></mxCell>
    </UserObject>
    <mxCell edge="1" id="e" source="a" target="b-2" value="전달" style="endArrow=none;startArrow=classic;">
      <mxGeometry relative="1"><Array as="points"><mxPoint x="100" y="30"/></Array></mxGeometry>
    </mxCell>
    <mxCell edge="1" id="e2" source="a" target="a"/>
    <mxCell vertex="1" id="l" parent="e2" value="재요청"/>
    <mxCell edge="1" id="e3" source="a" target="b-2"/>
    <mxCell edge="1" id="e4" source="a" target="missing" value="원안"/>
    <mxCell id="html" vertex="1" value="&lt;b&gt;&lt;i&gt;비고&lt;/i&gt;&lt;/b&gt;" style="html=1;"/>
    <custom flag="1"/>
  </root>
</mxGraphModel>"##;

fn pack(model: &str) -> String {
    let mut zip = DeflateEncoder::new(Vec::new(), Compression::fast());
    zip.write_all(model.as_bytes()).unwrap();
    STANDARD.encode(zip.finish().unwrap())
}

#[test]
fn patch_only_the_mapped_attribute_spans() {
    let xml = format!("\u{feff}<?xml version='1.0'?>\r\n<!--원안-->\r\n{MODEL}\r\n");
    let mut pages = import(&xml).unwrap();
    assert_eq!(update(&xml, &pages).unwrap(), xml);
    let flow = &mut pages[0].flow;
    *flow = flow
        .replace("영업", "관리")
        .replace("원안", r#"A & B < 'C' \"D\""#)
        .replace("검토 & 승인", "새 검토")
        .replace("전달", "발송")
        .replace("재요청", "보완")
        .replace("a -> cell1\n", "a -> cell1 \"추가\"\n");
    let expected = xml
        .replace("value='영업'", "value='관리'")
        .replace(
            "value = '원안'",
            "value = 'A &amp; B &lt; &apos;C&apos; &quot;D&quot;'",
        )
        .replace("label=\"검토 &amp; 승인\"", "label=\"새 검토\"")
        .replace("value=\"전달\"", "value=\"발송\"")
        .replace("value=\"재요청\"", "value=\"보완\"")
        .replace("target=\"b-2\"/>", "target=\"b-2\" value=\"추가\"/>");
    let actual = update(&xml, &pages).unwrap();
    assert_eq!(actual, expected);
    assert_eq!(import(&actual).unwrap()[0].flow, pages[0].flow);
}

#[test]
fn simple_next_html_changes_only_the_literal_run_and_keeps_existing_tags() {
    let xml = r#"<mxGraphModel><root>
      <mxCell id="0"/><mxCell id="1" parent="0"/>
      <mxCell id="a" vertex="1" value="문서 수신" style="rounded=1;whiteSpace=wrap;html=1;"><mxGeometry x="3" y="7"/></mxCell>
      <UserObject id="b" label="&lt;b&gt;문서 수신&lt;/b&gt;" link="https://example.invalid/">
        <mxCell vertex="1" style="html=1;"/>
      </UserObject>
      <mxCell id="c" vertex="1" style="html=1;" value="&lt;div>문서 수신&lt;/div>"/>
      <mxCell id="d" edge="1" source="a" target="b" style="html=1;" value="&lt;div&gt;문서 수신&lt;/div&gt;"/>
      <mxCell id="e" edge="1" source="b" target="c" style="html=1;"/>
      <mxCell id="f" vertex="1" style="html=1;" value="&lt;span&gt;문서 수신&lt;/span&gt;"/>
    </root></mxGraphModel>"#;
    let mut pages = import(xml).unwrap();
    pages[0].flow = pages[0]
        .flow
        .replace("task a \"문서 수신\"", "task a \"접수 1\"")
        .replace("task b \"문서 수신\"", "task b \"검토 2\"")
        .replace("task c \"문서 수신\"", "task c \"승인 3\"")
        .replace("a -> b \"문서 수신\"", "a -> b \"승인 대기\"")
        .replace("b -> c\n", "b -> c \"확인 완료\"\n");
    let actual = update(xml, &pages).unwrap();
    let expected = xml
        .replace("value=\"문서 수신\"", "value=\"접수 1\"")
        .replace("&lt;b&gt;문서 수신", "&lt;b&gt;검토 2")
        .replace("&lt;div>문서 수신", "&lt;div>승인 3")
        .replace("&lt;div&gt;문서 수신", "&lt;div&gt;승인 대기")
        .replace(
            "target=\"c\" style=\"html=1;\"/>",
            "target=\"c\" style=\"html=1;\" value=\"확인 완료\"/>",
        );
    assert_eq!(actual, expected);
    assert_eq!(import(&actual).unwrap()[0].flow, pages[0].flow);
}

#[test]
fn html_rejects_markup_entities_and_substitution_in_either_direction() {
    let make = |raw: &str| {
        format!(
            r#"<mxGraphModel><root><mxCell id="a" vertex="1" style="html=1;" value="{raw}"/></root></mxGraphModel>"#
        )
    };
    for value in [
        "&lt;b class='x'&gt;검토&lt;/b&gt;",
        "&lt;b&gt;검토&lt;/b&gt;&lt;b&gt;승인&lt;/b&gt;",
        "&lt;div&gt;&lt;b&gt;검토&lt;/b&gt;&lt;/div&gt;",
        "&lt;div&gt; A &lt;/div&gt;",
        "A  B",
        "A&amp;nbsp;B",
        "A&amp;amp;B",
        "A&#x41;B",
        "%team%",
        "{{name}}",
    ] {
        let xml = make(value);
        let mut pages = import(&xml).unwrap();
        assert_eq!(update(&xml, &pages).unwrap(), xml);
        pages[0].flow = "flow \"페이지 1\" {\n    task a \"대체\"\n}\n".into();
        assert!(update(&xml, &pages).is_err(), "{value}");
    }
    for existing in [
        "기존",
        "&lt;b&gt;기존&lt;/b&gt;",
        "&lt;div&gt;기존&lt;/div&gt;",
    ] {
        let xml = make(existing);
        let mut pages = import(&xml).unwrap();
        let flow = pages[0].flow.clone();
        for value in [
            "<b>수정</b>",
            "&amp;",
            "A & B",
            "%id%",
            "{{name}}",
            "$x$",
            "A  B",
        ] {
            pages[0].flow = flow.replace("기존", value);
            assert!(update(&xml, &pages).is_err(), "{existing} -> {value}");
        }
    }
}

#[test]
fn explicit_empty_labels_can_be_set_and_edges_cleared() {
    let xml = MODEL.replace("value = '원안'", "value = ''");
    let mut pages = import(&xml).unwrap();
    pages[0].flow = pages[0]
        .flow
        .replace("task a \"a\"", "task a \"변경\"")
        .replace(" \"전달\"", "");
    let actual = update(&xml, &pages).unwrap();
    assert_eq!(
        actual,
        xml.replace("value = ''", "value = '변경'")
            .replace("value=\"전달\"", "value=\"\"")
    );
}

#[test]
fn browser_exchange_accepts_only_the_requested_labels_and_retains_the_graph() {
    let flow = &import(MODEL).unwrap()[0].flow;
    let request = |new_flow: &str| {
        let body = serde_json::json!([MODEL, [{"name": "페이지 1", "flow": new_flow}]]);
        flow_intelligence::exchange("drawio-update", &body.to_string())
    };
    let changed = flow.replace("원안", "승인");
    let result = request(&changed).unwrap();
    assert_eq!(
        result["content"],
        MODEL.replace("value = '원안'", "value = '승인'")
    );
    let moved = changed.replace('}', "    position a 10 10\n}");
    assert_eq!(
        flow_intelligence::parse(&moved).unwrap().nodes[0].pos,
        Some((10, 10))
    );
    assert!(request(&moved).is_err());
}

#[test]
fn only_changed_pages_are_rewritten_and_compression_is_retained() {
    let raw = format!("\n  {MODEL}\r\n");
    let standard = pack(&utf8_percent_encode(&raw, NON_ALPHANUMERIC).to_string());
    let legacy = pack(&raw);
    let prefix = format!(
        "<mxfile host='desktop'><data k='原'/><diagram name='A'>{standard}</diagram><diagram/>"
    );
    let xml = format!(
        "{prefix}<diagram id='other'>\n{standard}\n</diagram><diagram>{legacy}</diagram><diagram> {MODEL} </diagram></mxfile> "
    );
    let mut pages = import(&xml).unwrap();
    assert_eq!(update(&xml, &pages).unwrap(), xml);
    for (i, p) in pages.iter_mut().enumerate().skip(2) {
        p.flow = p.flow.replace("원안", &format!("수정{i}%20"));
    }
    let out = update(&xml, &pages).unwrap();
    assert!(out.starts_with(&prefix));
    assert!(out.ends_with(&format!(
        "<diagram> {} </diagram></mxfile> ",
        MODEL.replace("value = '원안'", "value = '수정4%20'")
    )));
    for (i, fragment) in out.split("<diagram").enumerate().skip(3).take(2) {
        let body = fragment
            .split_once('>')
            .unwrap()
            .1
            .split_once('<')
            .unwrap()
            .0
            .trim();
        let bytes = STANDARD.decode(body).unwrap();
        let mut plain = String::new();
        DeflateDecoder::new(bytes.as_slice())
            .read_to_string(&mut plain)
            .unwrap();
        if i == 3 {
            assert!(plain.starts_with('%'));
            plain = percent_decode_str(&plain)
                .decode_utf8()
                .unwrap()
                .into_owned();
        }
        assert_eq!(
            plain,
            raw.replace("value = '원안'", &format!("value = '수정{}%20'", i - 1))
        );
    }
}

#[test]
fn no_partial_save_for_structural_style_page_or_ambiguous_changes() {
    let xml =
        format!("<mxfile><diagram>{MODEL}</diagram><diagram name='B'>{MODEL}</diagram></mxfile>");
    let mut pages = import(&xml).unwrap();
    pages[0].flow = pages[0].flow.replace("원안", "정상");
    let second = &pages[1].flow.clone();
    for change in [
        second.replace("비고", "다른 내용"),
        second.replace("원안", "여러  공백"),
        second
            .replace("원안", "새 이름")
            .replace("#112233", "#112244"),
        second
            .replace("원안", "새 이름")
            .replace("a -> a", "cell1 -> a"),
        second
            .replace("원안", "새 이름")
            .replace("task a", "decision a"),
        second.replace("원안", "새 이름").replace(" in G", ""),
        second
            .replace("원안", "새 이름")
            .replace('}', "    task X \"추가\"\n}"),
        second
            .replace("원안", "새 이름")
            .replace("flow \"B\"", "flow \"C\""),
        String::new(),
        String::from("bad"),
    ] {
        pages[1].flow = change;
        assert!(update(&xml, &pages).is_err(), "{}", pages[1].flow);
    }
    pages[1].flow = second.clone();
    pages[1].name = String::from("C");
    assert!(update(&xml, &pages).is_err());
    assert!(update(&xml, &pages[..1]).is_err());
    for ambiguous in [
        MODEL.replace("parent='G'", "parent='G' placeholders='1'"),
        MODEL.replace("fillColor=", "html=1;placeholders=1;fillColor="),
        MODEL.replace("id=\"e2\"", "id=\"e2\" value=\"설명\""),
        MODEL.replace(
            "id=\"e3\" source=\"a\" target=\"b-2\"",
            "id=\"e3\" source=\"a\" target=\"a\"",
        ),
    ] {
        let mut pages = import(&ambiguous).unwrap();
        pages[0].flow = pages[0]
            .flow
            .replace("원안", "수정")
            .replace("재요청", "다시");
        assert!(update(&ambiguous, &pages).is_err());
    }
}

#[test]
fn validation_precedes_no_op_and_read_only_formats_do_not_diverge() {
    let flow = "flow \"A\" {\n    task a \"수정전\"\n}\n";
    for xml in [export(flow).unwrap(), svg(flow).unwrap()] {
        let mut pages = import(&xml).unwrap();
        assert_eq!(update(&xml, &pages).unwrap(), xml);
        pages[0].flow = flow.replace("수정전", "수정후");
        assert!(update(&xml, &pages).is_err());
    }
    let pages = import(MODEL).unwrap();
    for malformed in [
        MODEL.replace("id='a'", "id='G'"),
        MODEL.replace("value = '원안'", "value='원안' value='둘'"),
        MODEL.replace("value = '원안'", "value='원<안'"),
        MODEL.replace("key=\"value\"", "key=\"a\" key=\"b\""),
        MODEL.replace("원안</flag>", "&unknown;</flag>"),
        MODEL.replace("<custom flag=\"1\"/>", "<custom><mxCell id='a'/></custom>"),
        format!("<mxfile><data><diagram/></data><diagram>{MODEL}</diagram></mxfile>"),
        MODEL.replace("</root>", ""),
        format!("<mxfile><diagram>{MODEL}</diagram><diagram>!</diagram></mxfile>"),
        String::from("<mxfile/>"),
    ] {
        assert!(update(&malformed, &pages).is_err());
    }
}
