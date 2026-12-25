//! Opens other websites in the browser, because our window does not show the address.

use tauri::{webview::NewWindowResponse, Url};

/// Whether the music page may go to this address.
pub fn on_navigation(url: &Url) -> bool {
    // Linux also asks for frames in the page, such as ads.
    if !cfg!(windows) || stays_in_app(url) {
        return true;
    }
    open_in_browser(url);
    false
}

/// For links that ask for a new window.
pub fn on_new_window(url: &Url) -> NewWindowResponse<tauri::Wry> {
    open_in_browser(url);
    NewWindowResponse::Deny
}

/// Only YouTube, and Google for signing in.
fn stays_in_app(url: &Url) -> bool {
    if url.scheme() != "https" {
        return url.as_str() == "about:blank";
    }
    let host: Vec<_> = url.host_str().unwrap_or_default().split('.').collect();
    match host.as_slice() {
        // Anyone can make a page here.
        ["sites", "google", "com"] => false,
        [.., "youtube" | "google", "com"] => true,
        // Other countries, such as google.de and google.co.uk.
        [.., "google", country] | [.., "google", "co" | "com", country] => country.len() == 2,
        _ => false,
    }
}

/// Only web links, so the page cannot open other apps.
fn open_in_browser(url: &Url) {
    if !matches!(url.scheme(), "http" | "https") {
        return;
    }
    if let Err(e) = tauri_plugin_opener::open_url(url.as_str(), None::<&str>) {
        eprintln!("could not open the browser: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_youtube_and_google() {
        let stays = |url: &str| stays_in_app(&Url::parse(url).unwrap());
        for url in [
            "https://music.youtube.com/watch?v=a",
            "https://accounts.google.com/signin",
            "https://accounts.google.co.uk/",
            "https://accounts.google.de/",
            "about:blank",
        ] {
            assert!(stays(url), "{url}");
        }
        for url in [
            "https://example.com/",
            "http://music.youtube.com/",
            "https://notyoutube.com/",
            "https://youtube.com.example.com/",
            "https://music.youtube.com@example.com/",
            "https://google.example/",
            "https://sites.google.com/view/a",
            "file:///C:/Windows/",
            "data:text/html,a",
        ] {
            assert!(!stays(url), "{url}");
        }
    }
}
