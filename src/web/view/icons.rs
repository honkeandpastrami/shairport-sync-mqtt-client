//! Inline SVG icons drawn with `currentColor`.

use maud::{Html, html};

fn icon(size: u32, body: &str) -> Html {
    html! {
        svg width=(size) height=(size) viewBox="0 0 24 24" fill="currentColor" aria-hidden="true" focusable="false" {
            // XSS-SAFETY: `body` is a constant SVG fragment from this file.
            (Html::from_already_escaped(body.to_owned()))
        }
    }
}

pub fn previous() -> Html {
    icon(24, r#"<path d="M6 5h2v14H6zM20 5v14L9 12z"/>"#)
}

pub fn next() -> Html {
    icon(24, r#"<path d="M16 5h2v14h-2zM4 5v14l11-7z"/>"#)
}

pub fn play() -> Html {
    icon(28, r#"<path d="M7 4l13 8-13 8z"/>"#)
}

pub fn pause() -> Html {
    icon(28, r#"<path d="M6 5h4v14H6zM14 5h4v14h-4z"/>"#)
}

pub fn stop() -> Html {
    icon(20, r#"<rect x="5" y="5" width="14" height="14" rx="2"/>"#)
}

/// Fold marker of a foldable card. Points down, turned when open.
pub fn chevron() -> Html {
    icon(
        20,
        r#"<path d="M7.4 8.6 12 13.2l4.6-4.6L18 10l-6 6-6-6z"/>"#,
    )
}

/// Placeholder when there is no cover.
pub fn note() -> Html {
    icon(
        28,
        r#"<path d="M9 17.5a2.5 2.5 0 1 1-2-2.45V5l11-2v11.5a2.5 2.5 0 1 1-2-2.45V6.6l-7 1.27z"/>"#,
    )
}
