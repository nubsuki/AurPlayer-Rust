//! A small Socket.IO client for Listen Along.

use std::{
    io::ErrorKind,
    net::{TcpStream, ToSocketAddrs},
    time::{Duration, Instant},
};

use serde_json::{json, Value};
use tauri::Url;
use tungstenite::{stream::MaybeTlsStream, Error, Message, WebSocket};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
const READ_TIMEOUT: Duration = Duration::from_millis(200);
/// The server sends something at least every 25 seconds.
const SILENCE_TIMEOUT: Duration = Duration::from_secs(60);

const UNREACHABLE: &str = "the server cannot be reached";
const LOST: &str = "the connection was lost";

pub struct Socket {
    socket: WebSocket<MaybeTlsStream<TcpStream>>,
    last_message: Instant,
}

pub struct Event {
    pub name: String,
    pub data: Value,
}

impl Socket {
    pub fn connect(server: &Url) -> Result<Self, String> {
        let host = server.host_str().ok_or("the server address is not valid")?;
        let port = server.port_or_known_default().unwrap_or(443);
        let address = (host, port)
            .to_socket_addrs()
            .map_err(|_| UNREACHABLE)?
            .next()
            .ok_or(UNREACHABLE)?;
        let stream =
            TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).map_err(|_| UNREACHABLE)?;
        stream.set_read_timeout(Some(CONNECT_TIMEOUT)).map_err(|_| UNREACHABLE)?;
        stream.set_write_timeout(Some(CONNECT_TIMEOUT)).map_err(|_| UNREACHABLE)?;

        let scheme = if server.scheme() == "https" { "wss" } else { "ws" };
        let url = format!("{scheme}://{host}:{port}/socket.io/?EIO=4&transport=websocket");
        let (socket, _) = tungstenite::client_tls(url, stream).map_err(|_| UNREACHABLE)?;
        let mut socket = Self { socket, last_message: Instant::now() };

        socket.send("40".into())?;
        // "40" means connected.
        while !socket.receive()?.is_some_and(|text| text.starts_with("40")) {
            if socket.last_message.elapsed() > CONNECT_TIMEOUT {
                return Err(UNREACHABLE.into());
            }
        }
        let stream = match socket.socket.get_ref() {
            MaybeTlsStream::Plain(stream) => stream,
            MaybeTlsStream::NativeTls(stream) => stream.get_ref(),
            _ => return Err("unknown connection type".into()),
        };
        stream.set_read_timeout(Some(READ_TIMEOUT)).map_err(|_| UNREACHABLE)?;
        Ok(socket)
    }

    pub fn emit(&mut self, name: &str, data: Value) -> Result<(), String> {
        self.send(format!("42{}", json!([name, data])))
    }

    /// Like `emit`, but the server answers with an event without a name.
    pub fn ask(&mut self, name: &str, data: Value) -> Result<(), String> {
        self.send(format!("420{}", json!([name, data])))
    }

    pub fn read(&mut self) -> Result<Option<Event>, String> {
        let Some(text) = self.receive()? else { return Ok(None) };
        let answer = text.starts_with("43");
        if !answer && !text.starts_with("42") {
            return Ok(None);
        }
        let json = text[2..].trim_start_matches(|c: char| c.is_ascii_digit());
        let mut items = serde_json::from_str::<Vec<Value>>(json).unwrap_or_default().into_iter();
        let name = if answer { None } else { items.next() };
        Ok(Some(Event {
            name: name.and_then(|name| name.as_str().map(Into::into)).unwrap_or_default(),
            data: items.next().unwrap_or_default(),
        }))
    }

    pub fn close(mut self) {
        let _ = self.send("41".into());
        let _ = self.socket.close(None);
        let _ = self.socket.flush();
    }

    fn send(&mut self, text: String) -> Result<(), String> {
        self.socket.send(Message::Text(text.into())).map_err(|_| LOST.into())
    }

    fn receive(&mut self) -> Result<Option<String>, String> {
        let text = match self.socket.read() {
            Ok(Message::Text(text)) => text.to_string(),
            Ok(_) => return Ok(None),
            Err(Error::Io(e)) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if self.last_message.elapsed() > SILENCE_TIMEOUT {
                    return Err(LOST.into());
                }
                return Ok(None);
            }
            Err(_) => return Err(LOST.into()),
        };
        self.last_message = Instant::now();
        match text.as_str() {
            // Ping and pong.
            "2" => self.send("3".into())?,
            "1" | "41" => return Err(LOST.into()),
            text if text.starts_with("44") => return Err("the server is full".into()),
            _ => {}
        }
        Ok(Some(text))
    }
}
