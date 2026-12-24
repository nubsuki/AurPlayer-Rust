//! Shows the current song on the user's Discord profile.

use std::{
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use discord_rich_presence::{
    activity::{Activity, ActivityType, Assets, Button, Timestamps},
    error::Error,
    DiscordIpc, DiscordIpcClient,
};
use serde::Deserialize;
use tauri::{AppHandle, Manager};

use crate::{settings::SettingsStore, window};

/// The AurPlayer app on Discord. This is public, not a secret.
const CLIENT_ID: &str = "1332344236015878314";
const APP_URL: &str = "https://github.com/nubsuki/AurPlayer-Rust";
/// Discord allows five changes every 20 seconds.
const CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// Sends the same song again this often, to notice when Discord was restarted.
const RESEND_INTERVAL: Duration = Duration::from_secs(30);
/// Discord rejects longer image addresses.
const MAX_IMAGE_LENGTH: usize = 256;

#[derive(Deserialize)]
struct Song {
    title: String,
    artist: String,
    image: String,
    url: String,
    /// When the song started, in seconds since 1970.
    started: i64,
    /// In seconds, or 0 if unknown.
    duration: i64,
}

impl Song {
    /// Whether this is the same song, without a pause or skip in between.
    fn continues(&self, other: &Song) -> bool {
        self.url == other.url
            && self.title == other.title
            && self.duration == other.duration
            && (self.started - other.started).abs() <= 2
    }
}

/// An open connection to Discord, and the song it shows (`None` while paused).
struct Connection {
    client: DiscordIpcClient,
    shown: Option<Song>,
    sent: Instant,
}

/// Keeps Discord up to date in the background while the setting is on.
pub fn start(app: AppHandle) {
    let app_started = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    thread::spawn(move || {
        let mut connection = None;
        loop {
            if app.state::<SettingsStore>().get().discord_status {
                // Fails while Discord is closed. The next round tries again.
                connection = update(&app, connection, app_started as i64).ok();
            } else if let Some(Connection { mut client, .. }) = connection.take() {
                let _ = client.close();
            }
            thread::sleep(CHECK_INTERVAL);
        }
    });
}

fn update(
    app: &AppHandle,
    connection: Option<Connection>,
    app_started: i64,
) -> Result<Connection, Error> {
    let mut connection = match connection {
        Some(connection) => connection,
        None => {
            let mut client = DiscordIpcClient::new(CLIENT_ID);
            client.connect()?;
            show(&mut client, None, app_started)?;
            Connection { client, shown: None, sent: Instant::now() }
        }
    };

    // No answer means that the page is still loading.
    let Ok(Some(song)) = window::eval_music::<Option<Song>>(app, include_str!("current-song.js"))
    else {
        return Ok(connection);
    };
    let unchanged = match (&song, &connection.shown) {
        (Some(song), Some(shown)) => song.continues(shown),
        (None, None) => true,
        _ => false,
    };
    if !unchanged || connection.sent.elapsed() >= RESEND_INTERVAL {
        show(&mut connection.client, song.as_ref(), app_started)?;
        connection.shown = song;
        connection.sent = Instant::now();
    }
    Ok(connection)
}

fn show(client: &mut DiscordIpcClient, song: Option<&Song>, app_started: i64) -> Result<(), Error> {
    let get_app = Button::new("Get App", APP_URL);
    let activity = Activity::new().activity_type(ActivityType::Listening);

    let activity = if let Some(song) = song {
        let mut assets = Assets::new().large_text("AurPlayer");
        if song.image.starts_with("https://") && song.image.len() <= MAX_IMAGE_LENGTH {
            assets = assets.large_image(&song.image);
        }
        let mut timestamps = Timestamps::new().start(song.started);
        if song.duration > 0 {
            timestamps = timestamps.end(song.started + song.duration);
        }
        activity
            // Discord needs 2 to 128 characters: fills up with an invisible one.
            .details(format!("{:\u{3164}<2.128}", song.title))
            .state(format!("{:.128}", format!("by {}", song.artist)))
            .assets(assets)
            .timestamps(timestamps)
            .buttons(vec![Button::new("Listen on YouTube Music", &song.url), get_app])
    } else {
        activity
            .details("AurPlayer by nubsuki")
            .timestamps(Timestamps::new().start(app_started))
            .buttons(vec![get_app])
    };

    client.set_activity(activity)?;
    client.recv()?;
    Ok(())
}
