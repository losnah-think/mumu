use flow_intelligence::standalone::render;

#[test]
fn open_iconic_gallery_includes_all_named_paths_and_license() {
    let page = render("plantuml", "@startuml\nlistopeniconic\n@enduml").unwrap();
    assert!(page.unsupported.is_empty());
    assert_eq!(page.svg.matches("data-open-iconic=").count(), 223);
    assert_eq!(page.svg.matches("<path d=").count(), 223);
    for name in [
        "wifi",
        "account-login",
        "person",
        "double-quote-serif-right",
    ] {
        assert!(page.svg.contains(&format!(">{name}</text>")));
    }
    assert!(page.svg.contains("Copyright (c) 2014 Waybury"));
    assert!(!page.svg.contains("<image"));
    assert!(!page.svg.contains("href="));
}
#[test]
fn salt_text_and_local_paths_are_interleaved() {
    let page=render("plantuml","@startsalt\n{\n로그인<&person> | [<&account-login> OK]\n<&key>암호<&lock-locked>\n}\n@endsalt").unwrap();
    assert_eq!(page.svg.matches("data-open-iconic=").count(), 4);
    assert_eq!(page.svg.matches("Copyright (c) 2014 Waybury").count(), 1);
    assert!(page.svg.contains("로그인"));
    assert!(!page.svg.contains("&lt;&amp;person"));
    assert!(page.svg.find(">key</title>").unwrap() < page.svg.find("암호").unwrap());
}
#[test]
fn unknown_tags_stay_escaped_and_sprites_are_distinct() {
    let page = render("plantuml", "@startsalt\n{\n<&unknown><script>\n}\n@endsalt").unwrap();
    assert!(page.svg.contains("&lt;&amp;unknown&gt;"));
    assert!(!page.svg.contains("<script>"));
    assert!(!page.svg.contains("data-open-iconic="));
    assert!(
        page.unsupported
            .iter()
            .any(|message| message.contains("Open Iconic"))
    );
    let gallery = render("plantuml", "@startuml\nlistsprite\n@enduml").unwrap();
    assert!(gallery.svg.contains("$oi-person"));
    assert_eq!(gallery.svg.matches("data-sprite=").count(), 223);
}
