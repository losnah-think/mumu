//! Self-contained reader. Geometry and review results come from the same
//! engine as the editor. The browser only handles exploration and export.
use crate::{Diagram, check, render, render::xml};

pub fn html(d: &Diagram) -> String {
    // Script raw-text elements do not interpret entities. Encode '<' in JSON
    // itself so even a closing script tag or HTML comment remains data.
    let model = serde_json::to_string(&(d, check(d)))
        .expect("serializable diagram")
        .replace('<', "\\u003c");
    let title = xml(&d.title);
    format!(
        r#"<!doctype html>
<html lang="ko"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src blob: data:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>{title} · MUMU</title>
<style>{}{}</style></head><body>
{}
<main aria-label="다이어그램"><div id="viewport">{}</div>
<svg id="radar" aria-hidden="true"></svg>
</main>
<script type="application/json" id="model">{model}</script>
<script type="module">
{}
{}
</script></body></html>"#,
        include_str!("../web/src/dx.css"),
        include_str!("viewer/reader.css"),
        include_str!("viewer/controls.html").replace(
            "<!-- MUMU icon -->",
            include_str!("../web/public/mumu-icon.svg")
        ),
        render(d),
        include_str!("viewer/reader.js"),
        include_str!("viewer/export.js")
    )
}
