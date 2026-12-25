//! Lets plugins use the user's own server. The YouTube page never sees the password.

use std::{fs, io, path::PathBuf, thread, time::Duration};

use base64::{prelude::BASE64_STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use tauri::{
    http::{header, Request, Response},
    AppHandle, Manager, Url, UriSchemeContext, UriSchemeResponder,
};

use crate::{listen_along::http, plugins, secret};

/// The music page posts its requests here, see `plugin-api.js`.
pub const SCHEME: &str = "plugin-server";
#[cfg(windows)]
pub const URL: &str = "http://plugin-server.localhost/";
#[cfg(not(windows))]
pub const URL: &str = "plugin-server://localhost/";
const MUSIC_ORIGIN: &str = "https://music.youtube.com";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Long, because a server may look up a whole playlist first.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(180);
const MAX_ANSWER_BYTES: u64 = 1024 * 1024;

/// A plugin's private settings, such as its server and password.
pub type PluginSettings = Map<String, Value>;

#[derive(Deserialize)]
struct PluginRequest {
    plugin: String,
    path: String,
    body: Value,
}

/// Empty if there are none, or if they cannot be read.
pub fn load_settings(app: &AppHandle, id: &str) -> Result<PluginSettings, String> {
    let saved = fs::read(settings_file(app, id)?).and_then(|data| secret::decrypt(&data));
    Ok(saved.ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default())
}

pub fn save_settings(
    app: &AppHandle,
    id: &str,
    mut settings: PluginSettings,
) -> Result<(), String> {
    let server = text(&settings, "server");
    if !server.trim().is_empty() {
        settings.insert("server".into(), address(server)?.into());
    }
    let file = settings_file(app, id)?;
    let save = || -> io::Result<()> {
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(&file, secret::encrypt(&serde_json::to_vec(&settings)?)?)
    };
    save().map_err(|e| format!("could not save the settings: {e}"))
}

pub fn delete_settings(app: &AppHandle, id: &str) -> Result<(), String> {
    match fs::remove_file(settings_file(app, id)?) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            Err(format!("could not delete the settings: {e}"))
        }
        _ => Ok(()),
    }
}

/// Only for installed plugins, so the id is always a plain folder name.
fn settings_file(app: &AppHandle, id: &str) -> Result<PathBuf, String> {
    plugins::find(app, id).ok_or("this plugin is not installed")?;
    let folder = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(folder.join("plugin-settings").join(id))
}

/// Answers `aurplayer.send`.
pub fn serve(
    context: UriSchemeContext<'_, tauri::Wry>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let origin = request.headers().get(header::ORIGIN);
    let allowed = context.webview_label() == "music"
        && origin.is_some_and(|origin| origin.as_bytes() == MUSIC_ORIGIN.as_bytes());
    let app = context.app_handle().clone();
    // On its own thread, because it waits for the server.
    thread::spawn(move || {
        let result = if allowed {
            answer(&app, request.body())
        } else {
            Err("this page may not use plugins".into())
        };
        let json = match result {
            Ok(result) => json!({ "result": result }),
            Err(error) => json!({ "error": error }),
        };
        let response = Response::builder()
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::CACHE_CONTROL, "no-store")
            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, MUSIC_ORIGIN)
            .body(json.to_string().into_bytes())
            .unwrap();
        responder.respond(response);
    });
}

fn answer(app: &AppHandle, request: &[u8]) -> Result<Value, String> {
    let PluginRequest { plugin, path, body } =
        serde_json::from_slice(request).map_err(|_| "the plugin sent a bad request")?;
    plugins::check_server_path(app, &plugin, &path)?;
    send(&load_settings(app, &plugin)?, &path, &body)
}

/// Posts `body` as JSON, and returns the answer's `status` and `body`.
fn send(settings: &PluginSettings, path: &str, body: &Value) -> Result<Value, String> {
    let server = text(settings, "server");
    if server.trim().is_empty() {
        return Err("Add your server in the plugin's settings first".into());
    }
    let mut request = http()
        .post(format!("{}{path}", address(server)?))
        .config()
        .https_only(true)
        // Never takes the password to another address.
        .max_redirects(0)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(ANSWER_TIMEOUT))
        .build();
    let password = text(settings, "password");
    if !password.is_empty() {
        let login = BASE64_STANDARD.encode(format!("{}:{password}", text(settings, "username")));
        request = request.header(header::AUTHORIZATION, format!("Basic {login}"));
    }

    let mut answer = request.send_json(body).map_err(explain)?;
    let status = answer.status().as_u16();
    let body = answer.body_mut().with_config().limit(MAX_ANSWER_BYTES).lossy_utf8(true);
    Ok(json!({ "status": status, "body": body.read_to_string().map_err(explain)? }))
}

fn explain(error: ureq::Error) -> String {
    use ureq::Error;

    match error {
        Error::Timeout(_) => "The server took too long to answer",
        Error::NativeTls(_) | Error::Tls(_) => "Could not connect securely to the server",
        Error::BodyExceedsLimit(_) => "The server's answer is too big",
        _ => "Could not reach the server",
    }
    .into()
}

/// Checks the address that the user typed. Only HTTPS, to protect the password.
fn address(typed: &str) -> Result<String, String> {
    let typed = typed.trim();
    let full = if typed.contains("://") { typed.into() } else { format!("https://{typed}") };
    let url = Url::parse(&full).map_err(|_| "The server address is not valid")?;
    if url.scheme() != "https" {
        return Err("The server address must start with https://".into());
    }
    let has_login = !url.username().is_empty() || url.password().is_some();
    if has_login || url.query().is_some() || url.fragment().is_some() {
        return Err("The server address is not valid".into());
    }
    Ok(url.as_str().trim_end_matches('/').into())
}

fn text<'a>(settings: &'a PluginSettings, name: &str) -> &'a str {
    settings.get(name).and_then(Value::as_str).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_safe_addresses() {
        assert_eq!(address(" music.example.com/ ").unwrap(), "https://music.example.com");
        assert_eq!(address("https://example.com:81/a/").unwrap(), "https://example.com:81/a");
        for bad in [
            "http://example.com",
            "https://me:secret@example.com",
            "example.com?a=b",
            "https://",
            "ftp://a",
        ] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn needs_a_server() {
        let error = send(&PluginSettings::new(), "/api", &json!({})).unwrap_err();
        assert!(error.contains("Add your server"));
    }
}
