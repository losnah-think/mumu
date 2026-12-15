//! Open Iconic SVG paths bundled at compile time for native and WASM builds.
//! Input can select an icon by name. It cannot supply geometry or SVG markup.
use super::{Page, ResultSvg};
use std::fmt::Write;

pub(in crate::standalone) const ICONS: &[(&str, &str)] = include!("../assets/open-iconic.rs");
pub(in crate::standalone) const LICENSE: &str = concat!(
    "<metadata>Open Iconic 1.1.1 · https://github.com/iconic/open-iconic\n",
    include_str!("../assets/ICON-LICENSE"),
    "</metadata>"
);

// Run once for measurement and again for drawing. Splitting on ASCII
// delimiters keeps a linear scan even for a long string of incomplete tags.
pub(super) fn inline(mut s: &str, mut emit: impl FnMut(&str, Option<&'static str>)) {
    while let Some((left, tail)) = s.split_once("<&") {
        if !left.is_empty() {
            emit(left, None)
        }
        let Some((key, right)) = tail.split_once('>') else {
            emit(&s[left.len()..], None);
            return;
        };
        if let Ok(i) = ICONS.binary_search_by_key(&key, |&(k, _)| k) {
            emit(key, Some(ICONS[i].1));
        } else {
            emit(&s[left.len()..s.len() - right.len()], None);
        }
        s = right
    }
    if !s.is_empty() {
        emit(s, None)
    }
}

impl Page {
    pub(super) fn icon(&mut self, x: i32, y: i32, name: &str, path: &str, color: &str) {
        self.has_icons = true;
        self.bound(x + 16, y + 16);
        self.labels += 1;
        if self.body.len() <= 8 * 1024 * 1024 {
            write!(self.body,r#"<g data-open-iconic="{name}" transform="translate({x} {y}) scale(2)" fill="{color}"><title>{name}</title>{path}</g>"#).unwrap();
        }
    }
}

pub(super) fn gallery() -> ResultSvg {
    let mut page = Page::default();
    page.label(22, 32, &format!("Open Iconic · {}", ICONS.len()), "#15354c");
    for (i, &(name, path)) in ICONS.iter().enumerate() {
        let x = 18 + (i as i32 % 5) * 265;
        let y = 50 + (i as i32 / 5) * 38;
        page.rect(
            x,
            y,
            257,
            32,
            if i / 5 % 2 == 0 { "#eef5fa" } else { "#f8fafb" },
            "#dbe6ee",
        );
        page.icon(x + 10, y + 8, name, path, "#126968");
        page.label(x + 34, y + 21, name, "#1c3651");
    }
    page.finish("")
}
