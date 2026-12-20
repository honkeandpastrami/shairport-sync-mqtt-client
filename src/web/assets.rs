//! Static assets embedded in the binary, and the web app manifest.

use super::view::Ctx;

pub struct Asset {
    pub content_type: &'static str,
    pub data: &'static [u8],
}

macro_rules! asset {
    ($file:literal, $type:literal) => {
        Asset {
            content_type: $type,
            data: include_bytes!(concat!("../../assets/", $file)),
        }
    };
}

pub fn get(name: &str) -> Option<Asset> {
    Some(match name {
        "style.css" => asset!("style.css", "text/css; charset=utf-8"),
        "htmx.min.js" => asset!("vendor/htmx.min.js", "text/javascript; charset=utf-8"),
        "htmx-ext-sse.min.js" => asset!(
            "vendor/htmx-ext-sse.min.js",
            "text/javascript; charset=utf-8"
        ),
        "icon.svg" => asset!("icon.svg", "image/svg+xml"),
        "apple-touch-icon.png" => asset!("apple-touch-icon.png", "image/png"),
        "icon-192.png" => asset!("icon-192.png", "image/png"),
        "icon-512.png" => asset!("icon-512.png", "image/png"),
        _ => return None,
    })
}

pub fn manifest(ctx: &Ctx, name: &str) -> String {
    let start = format!("{}/", ctx.base);
    serde_json::json!({
        "name": name,
        "short_name": name,
        "start_url": start,
        "scope": start,
        "display": "standalone",
        "background_color": "#0d0e11",
        "theme_color": "#0d0e11",
        "icons": [
            { "src": ctx.asset("icon-192.png"), "sizes": "192x192", "type": "image/png" },
            { "src": ctx.asset("icon-512.png"), "sizes": "512x512", "type": "image/png" },
            { "src": ctx.asset("icon.svg"), "sizes": "any", "type": "image/svg+xml" },
        ],
    })
    .to_string()
}
