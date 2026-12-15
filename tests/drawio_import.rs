use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::DeflateEncoder};
use flow_intelligence::{
    drawio_import::{MAX_BYTES, Page, book, export, import, svg},
    parse, render,
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use std::io::Write;

const FLOW: &str = include_str!("../examples/easy/first.flow");
const MODEL: &str = r##"<mxGraphModel><root>
   <mxCell id="0"/><mxCell id="1" parent="0"/>
   <mxCell id="G1" style="swimlane;" value="내부" vertex="1" parent="1"/>
   <object id="한글" label="&lt;b&gt;승인&lt;/b&gt;&lt;br/&gt;A &amp;amp; B"><mxCell vertex="1" style="rhombus;html=1;fillColor=#ffcc00;" parent="G1"/></object>
   <mxCell id="2-9" vertex="1" value="외부 &quot;#2&quot;" style="shape=mxgraph.aws4.lambda;" parent="1"/>
   <mxCell id="cell1" vertex="1" value="DB" style="shape=cylinder;" parent="1"/>
   <mxCell id="5" edge="1" source="한글" target="2-9"><mxGeometry relative="1"/></mxCell>
   <mxCell id="label" vertex="1" parent="5" value="승인 시"/>
   <mxCell id="6" edge="1" source="2-9" target="cell1" value="저장"/>
   <mxCell id="7" edge="1" source="cell1" target="missing"/>
</root></mxGraphModel>"##;

fn deflate(text: &str) -> String {
    let mut writer = DeflateEncoder::new(Vec::new(), Compression::fast());
    writer.write_all(text.as_bytes()).unwrap();
    STANDARD.encode(writer.finish().unwrap())
}

#[test]
fn own_sources_round_trip_exactly_in_file_and_editable_svg() {
    for source in [
        FLOW,
        include_str!("../examples/presets/architecture.flow"),
        include_str!("../examples/sequence.flow"),
        include_str!("../examples/system.flow"),
        "\u{feff}# comment\r\nflow \"A & B\":\r\n    \"</script> #1\"\r\n",
    ] {
        for out in [export(source).unwrap(), svg(source).unwrap()] {
            assert!(!out.contains("</script>"));
            let pages = import(&out).unwrap();
            assert_eq!(pages.len(), 1);
            assert_eq!(pages[0].flow, source);
            assert!(pages[0].warnings.is_empty());
        }
    }
    assert!(svg(FLOW).unwrap().contains("<svg content=\"&lt;mxfile"));
    assert!(export("bad").is_err());
}

#[test]
fn named_book_keeps_order_names_and_blank_pages() {
    let entries: Vec<Page> = ["첫 & \"과정\"", "비어 있음", "<셋>"]
        .iter()
        .enumerate()
        .map(|(i, s)| Page {
            name: s.to_string(),
            flow: if i == 1 {
                String::new()
            } else {
                FLOW.to_owned()
            },
            warnings: vec![],
        })
        .collect();
    let xml = book(&entries).unwrap();
    assert!(xml.contains("id=\"flow-2\""));
    let restored = import(&xml).unwrap();
    assert_eq!(restored.len(), entries.len());
    for (a, b) in entries.iter().zip(&restored) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.flow, b.flow);
    }
    assert!(!restored[1].warnings.is_empty());
    assert!(book(&[]).is_err());
    for raw in ["<diagram/>", "<diagram></diagram>"] {
        assert!(
            import(&format!("<mxfile>{raw}</mxfile>")).unwrap()[0]
                .flow
                .is_empty()
        );
    }
}

#[test]
fn external_changes_win_over_embedded_source() {
    let initial = export(FLOW).unwrap();
    let xml = initial
        .replace("value=\"구매팀 검토\"", "value=\"2팀 검토\"")
        .replacen("target=\"n2\"", "target=\"n3\"", 1);
    let changed = &import(&xml).unwrap()[0];
    assert!(!changed.warnings.is_empty());
    let d = parse(&changed.flow).unwrap();
    assert_eq!(d.nodes[1].label, "2팀 검토");
    assert_eq!(d.edges[0].to, "n3");
    assert!(!changed.flow.contains("구매팀 검토"));
}

#[test]
fn foreign_models_and_compressed_pages_keep_references() {
    let zip = deflate(&utf8_percent_encode(MODEL, NON_ALPHANUMERIC).to_string());
    let legacy = deflate(&MODEL.replace("DB", "DB%20"));
    let xml = format!(
        "\u{feff}<?xml version='1.0'?><!--meta--><mxfile><diagram name='일반'>\n{MODEL}\n</diagram><diagram name='압축'>{zip}</diagram><diagram>{legacy}</diagram></mxfile>"
    );
    let pages = import(&xml).unwrap();
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[1].name, "압축");
    assert!(pages[2].flow.contains("DB%20"));
    for page in pages.iter().chain(&import(MODEL).unwrap()) {
        let diagram = parse(&page.flow).unwrap();
        assert_eq!(diagram.groups[0].kind, "lane");
        assert_eq!(diagram.nodes.len(), 3);
        assert_eq!(diagram.nodes[0].group.as_deref(), Some("G1"));
        assert_eq!(diagram.nodes[0].label, "승인 A & B");
        assert_eq!(diagram.nodes[0].kind, "decision");
        assert_eq!(
            diagram.nodes[1].shape.as_deref(),
            Some("mxgraph.aws4.lambda")
        );
        assert_eq!(diagram.nodes[1].label, "외부 \"#2\"");
        assert_eq!(diagram.nodes[2].kind, "database");
        assert_eq!(diagram.edges.len(), 2);
        assert_eq!(diagram.edges[0].label, "승인 시");
        assert_eq!(diagram.edges[0].to, diagram.nodes[1].id);
        assert_eq!(diagram.edges[1].to, "cell1");
        assert!(render(&diagram).contains("#ffcc00"));
        assert!(page.warnings.iter().any(|s| s.contains("선 1개")));
    }
}

#[test]
fn invalid_structure_and_expanding_data_fail_closed() {
    let truncated = deflate(MODEL);
    for xml in [
        "<svg/>",
        "<mxfile/>",
        "<mxfile><diagram>",
        "<mxfile><diagram>not-encoded</diagram></mxfile>",
        "<mxfile><diagram><mxGraphModel><root/></mxGraphModel></diagram></mxfile><mxfile/>",
        "<mxfile><diagram><mxGraphModel/></diagram></mxfile>",
        "<!DOCTYPE mxfile [<!ENTITY x 'x'>]><mxfile><diagram/></mxfile>",
        &MODEL.replace("id=\"2-9\"", "id=\"cell1\""),
        &format!(
            "<mxfile><diagram>{}</diagram></mxfile>",
            &truncated[..truncated.len() - 4]
        ),
    ] {
        assert!(import(xml).is_err(), "{xml}");
    }
    let zip = deflate(&"A".repeat(MAX_BYTES + 1));
    assert!(
        import(&format!("<mxfile><diagram>{zip}</diagram></mxfile>"))
            .unwrap_err()
            .contains("8 MiB")
    );
}

#[test]
fn desktop_canvas_preferences_do_not_clear_source() {
    let desktop = export(FLOW)
        .unwrap()
        .replace("grid=\"1\"", "grid=\"0\" arrows=\"1\"")
        .replace("><", ">\n    <");
    assert_eq!(import(&desktop).unwrap()[0].flow, FLOW);
    let changed = desktop.replacen("height=\"", "height=\"1", 1);
    assert_ne!(import(&changed).unwrap()[0].flow, FLOW);
}
