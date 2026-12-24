//! Plugin panels: small pages on a plugin's card. They are sandboxed, and can only
//! connect to the sites listed in `plugin.json`.

use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use tauri::{
    http::{header, Request, Response, StatusCode},
    AppHandle, UriSchemeContext,
};

use crate::plugins;

/// Panels load from `plugin://localhost/<plugin id>/<file>`.
pub const SCHEME: &str = "plugin";
/// Gives panels their `aurplayer` object.
const API_FILE: &str = "aurplayer.js";
const API: &str = include_str!("panel-api.js");

pub fn serve(
    context: UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    // Only our own page may load panels, not YouTube Music.
    let file = (context.webview_label() == "shell")
        .then(|| find(context.app_handle(), request.uri().path()))
        .flatten();
    let Some(File { name, content, policy }) = file else {
        return Response::builder().status(StatusCode::NOT_FOUND).body(Vec::new()).unwrap();
    };
    Response::builder()
        .header(header::CONTENT_TYPE, content_type(&name))
        .header(header::CONTENT_SECURITY_POLICY, policy)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        // No cache, so nothing is left after an uninstall.
        .header(header::CACHE_CONTROL, "no-store")
        // Sandboxed pages need this to load their own files.
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(content)
        .unwrap()
}

struct File {
    name: String,
    content: Vec<u8>,
    policy: String,
}

fn find(app: &AppHandle, url_path: &str) -> Option<File> {
    let (id, name) = url_path.strip_prefix('/')?.split_once('/')?;
    let id = percent_decode_str(id).decode_utf8().ok()?;
    let name = percent_decode_str(name).decode_utf8().ok()?.into_owned();

    let hosts = plugins::hosts(app, &id)?;
    let content = if name == API_FILE {
        API.into()
    } else {
        plugins::read_file(app, &id, &name)?
    };
    Some(File { name, content, policy: policy(&id, &hosts) })
}

/// The browser rules that limit what a panel can load.
fn policy(id: &str, hosts: &[String]) -> String {
    let id = utf8_percent_encode(id, NON_ALPHANUMERIC);
    let own = format!("{SCHEME}://localhost/{id}/ http://{SCHEME}.localhost/{id}/");
    let hosts: String = hosts.iter().map(|host| format!(" https://{host}")).collect();
    format!(
        "default-src 'none'; script-src {own} 'wasm-unsafe-eval'; style-src {own} 'unsafe-inline'; \
         img-src {own}; connect-src {own}{hosts}"
    )
}

fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}
