//! Listen Along: host a party, or join someone else's.

use std::{
    env,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
        Mutex,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, Url};

use crate::{
    mini_player::{self, PlayerState},
    settings::SettingsStore,
    socket_io::{Event, Socket},
    window,
};

const SERVER: &str = "https://aurplayer.nubsuki.xyz";
/// Set this to test with another server.
const SERVER_VARIABLE: &str = "AURPLAYER_SERVER";
const STATUS_EVENT: &str = "listen-along";

const SONG_CHECK_INTERVAL: Duration = Duration::from_secs(1);
/// How often guests hear from the host, even when nothing changed.
const PLAYING_INTERVAL: Duration = Duration::from_secs(2);
const PAUSED_INTERVAL: Duration = Duration::from_secs(10);
/// A bigger jump means that the host skipped.
const SKIP_SECONDS: f64 = 1.5;
const OPEN_SONG_TIME: Duration = Duration::from_secs(8);

const FIRST_RETRY: Duration = Duration::from_secs(3);
const MAX_RETRY: Duration = Duration::from_secs(60);
const GUEST_RETRIES: u32 = 5;
const EXIT_TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenParty {
    id: String,
    host_name: String,
    member_count: u32,
    state: OpenPartySong,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct OpenPartySong {
    song: String,
    artist: String,
    thumbnail: String,
    is_playing: bool,
}

#[derive(Clone, Serialize)]
pub struct Party {
    code: String,
    host_name: String,
    hosting: bool,
    members: Vec<String>,
}

#[derive(Clone, Default, Serialize)]
pub struct Status {
    connecting: bool,
    party: Option<Party>,
    /// Why something failed or ended.
    message: String,
}

enum Command {
    Host,
    Join(String),
    /// Closes our own party, or leaves someone else's.
    Stop,
    Quit,
}

pub struct ListenAlong {
    commands: Sender<Command>,
    status: Mutex<Status>,
}

pub fn start(app: AppHandle) {
    let (sender, receiver) = mpsc::channel();
    app.manage(ListenAlong { commands: sender, status: Mutex::default() });
    thread::spawn(move || run(&app, &receiver));
}

pub fn status(app: &AppHandle) -> Status {
    app.state::<ListenAlong>().status.lock().unwrap().clone()
}

/// Whether the host of another party controls our player.
pub fn is_guest(app: &AppHandle) -> bool {
    status(app).party.is_some_and(|party| !party.hosting)
}

pub fn host(app: &AppHandle) -> Result<(), String> {
    username(app)?;
    send(app, Command::Host)
}

pub fn stop(app: &AppHandle) -> Result<(), String> {
    send(app, Command::Stop)
}

/// Leaves the party and then quits the app. Returns false if there is no party.
/// Without this, the server waits for the host to come back.
pub fn leave_before_exit(app: &AppHandle) -> bool {
    if status(app).party.is_none() || send(app, Command::Quit).is_err() {
        return false;
    }
    let app = app.clone();
    thread::spawn(move || {
        let started = Instant::now();
        while status(&app).party.is_some() && started.elapsed() < EXIT_TIMEOUT {
            thread::sleep(Duration::from_millis(20));
        }
        set_status(&app, |status| status.party = None);
        app.exit(0);
    });
    true
}

/// Checks the code first, so a wrong one does not close our own party.
pub fn join(app: &AppHandle, code: &str) -> Result<(), String> {
    username(app)?;
    let code = check_code(code)?;
    if status(app).party.is_some_and(|party| party.code == code) {
        return Err("You are already in this party.".into());
    }
    request(http().get(server_url(&format!("api/party/{code}"))?.as_str()).call())?;
    send(app, Command::Join(code))
}

pub fn open_parties() -> Result<Vec<OpenParty>, String> {
    let parties = request(http().get(server_url("api/parties")?.as_str()).call())?;
    serde_json::from_value(parties).map_err(|e| e.to_string())
}

pub fn members(code: &str) -> Result<Vec<String>, String> {
    let code = check_code(code)?;
    let party = request(http().get(server_url(&format!("api/party/{code}"))?.as_str()).call())?;
    Ok(member_names(&party).unwrap_or_default())
}

/// Same rules as on the server.
pub fn check_username(name: &str) -> Result<String, String> {
    let name = name.trim();
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, ' ' | '_' | '-');
    if !(3..=24).contains(&name.len()) || !name.chars().all(allowed) {
        return Err("Use 3 to 24 letters, numbers, spaces, hyphens or underscores.".into());
    }
    Ok(name.to_owned())
}

fn check_code(code: &str) -> Result<String, String> {
    let code = code.trim().to_uppercase();
    if code.is_empty() || !code.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("This is not a party code.".into());
    }
    Ok(code)
}

fn username(app: &AppHandle) -> Result<String, String> {
    check_username(&app.state::<SettingsStore>().get().username)
        .map_err(|_| "Choose a username first.".into())
}

fn send(app: &AppHandle, command: Command) -> Result<(), String> {
    app.state::<ListenAlong>().commands.send(command).map_err(|e| e.to_string())
}

fn set_status(app: &AppHandle, change: impl FnOnce(&mut Status)) {
    let state = app.state::<ListenAlong>();
    let mut status = state.status.lock().unwrap();
    change(&mut status);
    if let Err(e) = app.emit_to("shell", STATUS_EVENT, &*status) {
        eprintln!("could not send the party status: {e}");
    }
}

fn run(app: &AppHandle, commands: &Receiver<Command>) {
    let auto_host = || app.state::<SettingsStore>().get().auto_host && username(app).is_ok();
    // Stopped by hand, so auto host must not start it again.
    let mut stopped = false;
    let mut next = auto_host().then_some(Command::Host);

    loop {
        let command = match next.take() {
            Some(command) => command,
            None => match commands.recv() {
                Ok(command) => {
                    set_status(app, |status| status.message.clear());
                    command
                }
                Err(_) => return,
            },
        };
        match command {
            Command::Stop => stopped = true,
            Command::Quit => return set_status(app, |status| *status = Status::default()),
            Command::Host => {
                stopped = false;
                next = Some(host_party(app, commands));
            }
            Command::Join(code) => {
                next = match join_party(app, commands, &code) {
                    Some(Command::Stop) | None => (auto_host() && !stopped).then_some(Command::Host),
                    command => command,
                };
                unlock_player(app);
            }
        }
        set_status(app, |status| {
            status.connecting = false;
            status.party = None;
        });
    }
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HostedParty {
    party_id: String,
    host_token: String,
}

/// Hosts until the user wants something else, and returns that.
fn host_party(app: &AppHandle, commands: &Receiver<Command>) -> Command {
    let mut party = None;
    let mut delay = FIRST_RETRY;
    loop {
        set_status(app, |status| status.connecting = true);
        let started = Instant::now();
        let error = match host_once(app, commands, &mut party) {
            Ok(command) => return command,
            Err(e) => e,
        };
        if started.elapsed() > MAX_RETRY {
            delay = FIRST_RETRY;
        }
        set_status(app, |status| {
            status.connecting = true;
            status.party = None;
            status.message = format!("Could not host: {error}. Trying again.");
        });
        match commands.recv_timeout(delay) {
            Ok(Command::Host) | Err(RecvTimeoutError::Timeout) => {}
            Ok(command) => return command,
            Err(RecvTimeoutError::Disconnected) => return Command::Stop,
        }
        delay = (delay * 2).min(MAX_RETRY);
    }
}

fn host_once(
    app: &AppHandle,
    commands: &Receiver<Command>,
    party: &mut Option<HostedParty>,
) -> Result<Command, String> {
    // After a lost connection, the party may still be there.
    if let Some(old) = party {
        let url = server_url(&format!("api/party/{}", old.party_id))?;
        if request(http().get(url.as_str()).call()).is_err() {
            *party = None;
        }
    }
    let host_name = username(app)?;
    let hosted = match party {
        Some(party) => party.clone(),
        None => {
            let url = server_url("api/party/create")?;
            let answer = http().post(url.as_str()).send_json(json!({ "hostName": host_name }));
            let created = serde_json::from_value(request(answer)?).map_err(|e| e.to_string())?;
            party.insert(created).clone()
        }
    };
    let (code, token) = (&hosted.party_id, &hosted.host_token);

    let mut socket = Socket::connect(&server_url("")?)?;
    let clock = Clock::sync(&mut socket)?;
    socket.emit("party:host-connect", json!({ "partyId": code, "hostToken": token }))?;

    let mut ready = false;
    let mut last_check = Instant::now();
    let mut sent: Option<Sent> = None;
    loop {
        match commands.try_recv() {
            Ok(Command::Host) | Err(_) => {}
            Ok(command) => {
                socket.close();
                return Ok(command);
            }
        }
        if let Some(Event { name, data }) = socket.read()? {
            match name.as_str() {
                "party:host-ready" => {
                    ready = true;
                    set_status(app, |status| {
                        *status = Status {
                            party: Some(Party {
                                code: code.clone(),
                                host_name: host_name.clone(),
                                hosting: true,
                                members: Vec::new(),
                            }),
                            ..Default::default()
                        };
                    });
                }
                "party:error" | "party:closed" => {
                    *party = None;
                    return Err("the party was closed".into());
                }
                _ => update_members(app, &data),
            }
        }
        if !ready || last_check.elapsed() < SONG_CHECK_INTERVAL {
            continue;
        }
        last_check = Instant::now();
        if let Some(song) = song_to_send(mini_player::state(app).ok().flatten(), sent.as_ref()) {
            let state = json!({
                "song": song.title,
                "artist": song.artist,
                "url": format!("https://music.youtube.com/watch?v={}", song.id),
                "thumbnail": song.image,
                "isPlaying": song.playing,
                "currentTime": song.position,
                "duration": song.duration,
                "serverTimestamp": clock.now(),
            });
            let message = json!({ "partyId": code, "hostToken": token, "state": state });
            socket.emit("party:state-update", message)?;
            sent = Some(Sent { song, at: Instant::now() });
        }
    }
}

struct Sent {
    song: PlayerState,
    at: Instant,
}

/// Returns `None` if the guests are up to date.
fn song_to_send(song: Option<PlayerState>, sent: Option<&Sent>) -> Option<PlayerState> {
    let mut song = song?;
    if song.ad {
        // Guests wait until the ad is over.
        song = sent?.song.clone();
        song.playing = false;
    } else if song.id.is_empty() {
        return None;
    }
    let Some(Sent { song: last, at }) = sent else { return Some(song) };

    let elapsed = if last.playing { at.elapsed().as_secs_f64() } else { 0.0 };
    let changed = song.id != last.id
        || song.playing != last.playing
        || (song.position - last.position - elapsed).abs() > SKIP_SECONDS;
    let interval = if song.playing { PLAYING_INTERVAL } else { PAUSED_INTERVAL };
    (changed || at.elapsed() >= interval).then_some(song)
}

enum Left {
    Command(Command),
    Ended(String),
}

/// Follows a party until it ends, or until the user wants something else.
fn join_party(app: &AppHandle, commands: &Receiver<Command>, code: &str) -> Option<Command> {
    set_status(app, |status| status.connecting = true);
    let mut retries = 0;
    loop {
        let mut joined = false;
        let message = match join_once(app, commands, code, &mut joined) {
            Ok(Left::Command(command)) => return Some(command),
            Ok(Left::Ended(message)) => message,
            Err(e) => {
                retries = if joined { 1 } else { retries + 1 };
                if retries <= GUEST_RETRIES {
                    set_status(app, |status| {
                        status.connecting = true;
                        status.message = "Connection lost. Trying again.".into();
                    });
                    match commands.recv_timeout(FIRST_RETRY) {
                        Ok(command) => return Some(command),
                        Err(_) => continue,
                    }
                }
                format!("You left the party: {e}.")
            }
        };
        set_status(app, |status| status.message = message);
        return None;
    }
}

fn join_once(
    app: &AppHandle,
    commands: &Receiver<Command>,
    code: &str,
    joined: &mut bool,
) -> Result<Left, String> {
    let mut socket = Socket::connect(&server_url("")?)?;
    let clock = Clock::sync(&mut socket)?;
    socket.emit("party:join", json!({ "partyId": code, "displayName": username(app)? }))?;

    let mut follower = Follower::default();
    loop {
        if let Ok(command) = commands.try_recv() {
            socket.close();
            return Ok(Left::Command(command));
        }
        let Some(Event { name, data }) = socket.read()? else { continue };
        match name.as_str() {
            "party:joined" => {
                *joined = true;
                set_status(app, |status| {
                    *status = Status {
                        party: Some(Party {
                            code: code.to_owned(),
                            host_name: text(&data["hostName"]),
                            hosting: false,
                            members: Vec::new(),
                        }),
                        ..Default::default()
                    };
                });
                update_members(app, &data);
                follower.follow(app, &data["state"], &clock);
            }
            "party:sync" => {
                update_members(app, &data);
                follower.follow(app, &data, &clock);
            }
            "party:closed" => return Ok(Left::Ended("The party has ended.".into())),
            "party:error" => return Ok(Left::Ended(text(&data["message"]))),
            _ => update_members(app, &data),
        }
    }
}

#[derive(Default)]
struct Follower {
    id: String,
    tries: usize,
    last_try: Option<Instant>,
}

impl Follower {
    fn follow(&mut self, app: &AppHandle, state: &Value, clock: &Clock) {
        // Best first, see `guest-sync.js`.
        const WAYS: [&str; 3] = ["app", "page", "video"];

        let Some(id) = video_id(state["url"].as_str().unwrap_or_default()) else { return };
        if id != self.id {
            *self = Self { id, ..Default::default() };
        }
        let playing = state["isPlaying"] == true;
        let mut position = state["currentTime"].as_f64().unwrap_or_default();
        if playing {
            // Add the time that the message took.
            let age = clock.now() - state["serverTimestamp"].as_i64().unwrap_or_default();
            if (0..10_000).contains(&age) {
                position += age as f64 / 1000.0;
            }
        }
        let wait = self.last_try.is_some_and(|last| last.elapsed() < OPEN_SONG_TIME);
        let way = WAYS.get(self.tries).filter(|_| !wait);

        let wanted = json!({ "id": self.id, "position": position, "playing": playing, "way": way });
        let code = format!("({})({wanted})", include_str!("guest-sync.js"));
        match window::eval_music::<String>(app, &code) {
            Ok(Some(result)) if result == "opening" => {
                self.tries += 1;
                self.last_try = Some(Instant::now());
            }
            Ok(Some(result)) if result == "asleep" => {
                if let Err(e) = window::wake_music(app) {
                    eprintln!("could not wake the player: {e}");
                }
            }
            Ok(_) => {}
            Err(e) => eprintln!("could not follow the host: {e}"),
        }
    }
}

fn unlock_player(app: &AppHandle) {
    if let Err(e) = window::run_in_music(app, "window.__aurplayerUnlock?.()") {
        eprintln!("could not unlock the player: {e}");
    }
}

fn video_id(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let (_, id) = url.query_pairs().find(|(name, _)| name == "v")?;
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    (id.len() == 11 && id.chars().all(valid)).then(|| id.into_owned())
}

/// The server's time, because every computer's clock is a bit off.
struct Clock {
    offset: i64,
}

impl Clock {
    fn sync(socket: &mut Socket) -> Result<Self, String> {
        let mut best = (i64::MAX, 0);
        for _ in 0..5 {
            let sent = unix_millis();
            socket.ask("clock:ping", json!({ "t1": sent }))?;
            while unix_millis() - sent < 2000 {
                let Some(event) = socket.read()? else { continue };
                if let Some(server) = event.data["t2"].as_i64() {
                    // The fastest answer is the most accurate.
                    let trip = unix_millis() - sent;
                    best = best.min((trip, server - sent - trip / 2));
                    break;
                }
            }
        }
        Ok(Self { offset: best.1 })
    }

    fn now(&self) -> i64 {
        unix_millis() + self.offset
    }
}

fn unix_millis() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as i64
}

fn update_members(app: &AppHandle, data: &Value) {
    let Some(members) = member_names(data) else { return };
    let changed = status(app).party.is_some_and(|party| party.members != members);
    if changed {
        set_status(app, |status| {
            if let Some(party) = &mut status.party {
                party.members = members;
            }
        });
    }
}

fn member_names(data: &Value) -> Option<Vec<String>> {
    let members = data["members"].as_array()?;
    Some(members.iter().map(|member| text(&member["name"])).collect())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn server_url(path: &str) -> Result<Url, String> {
    let server = env::var(SERVER_VARIABLE).unwrap_or_else(|_| SERVER.into());
    Url::parse(&server).and_then(|url| url.join(path)).map_err(|e| e.to_string())
}

pub fn http() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier);
    ureq::Agent::config_builder()
        .tls_config(tls.build())
        .timeout_global(Some(Duration::from_secs(8)))
        // Lets us read the server's error message.
        .http_status_as_error(false)
        .build()
        .into()
}

fn request(answer: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, String> {
    let mut answer = answer.map_err(|_| "the server cannot be reached")?;
    let json: Value = answer.body_mut().read_json().map_err(|_| "the server sent a bad answer")?;
    match json["error"].as_str() {
        Some(error) => Err(error.to_owned()),
        None => Ok(json),
    }
}
