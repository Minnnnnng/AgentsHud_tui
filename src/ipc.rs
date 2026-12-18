use crate::collect::{
    BlockData, CollectOutput, LuaList, ProcessInfo, SessionData, StatusInfo, TerminalTitle,
    WindowData,
};
use crate::events::{should_refresh_event, EventLine};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::{hash_map::RandomState, VecDeque};
use std::hash::{BuildHasher, Hasher};
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const CONTROL_PROTOCOL: &str = "rex.control.v1";
const CONTROL_PATH: &str = "/api/control";
const API_REVISION: u64 = 31;

#[derive(Debug)]
pub struct IpcError(pub String);

impl std::fmt::Display for IpcError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "rex IPC: {}", self.0)
    }
}

impl std::error::Error for IpcError {}

impl From<std::io::Error> for IpcError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for IpcError {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

pub type IpcResult<T> = Result<T, IpcError>;

#[derive(Debug, Serialize)]
struct ClientInfo<'a> {
    kind: &'a str,
    platform: &'a str,
    name: &'a str,
    version: &'a str,
}

#[derive(Debug, Serialize)]
struct Hello<'a> {
    #[serde(rename = "type")]
    message_type: &'a str,
    api_revision: u64,
    client: ClientInfo<'a>,
}

#[derive(Debug, Deserialize)]
struct Welcome {
    protocol: String,
    #[serde(default)]
    client: Option<WelcomeClient>,
}

#[derive(Debug, Deserialize)]
struct WelcomeClient {
    #[serde(default)]
    reconnect_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiError {
    code: String,
    message: String,
}

#[derive(Debug, Deserialize)]
struct Response<T> {
    id: String,
    payload: Option<T>,
    error: Option<ApiError>,
}

#[derive(Debug, Deserialize)]
struct DirectEvent {
    payload: EventLine,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ServerMessage<T> {
    Welcome(Welcome),
    Response(Response<T>),
    Event(DirectEvent),
}

#[derive(Debug, Deserialize)]
struct RuntimeMetadata {
    endpoint: String,
}

#[derive(Debug, Deserialize)]
pub struct SessionSummary {
    session_id: String,
    #[serde(default)]
    label: String,
}

#[derive(Debug, Deserialize)]
struct AttachAllResponse {
    sessions: LuaList<SessionSummary>,
}

#[derive(Debug, Deserialize)]
struct BlockRef {
    block_id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    creator_name: String,
}

#[derive(Debug, Deserialize)]
struct LayerView {
    #[serde(default)]
    blocks: LuaList<BlockRef>,
}

#[derive(Debug, Deserialize)]
struct WindowView {
    window_id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    focused_block_id: String,
    #[serde(default)]
    layers: LuaList<LayerView>,
}

#[derive(Debug, Deserialize)]
struct SessionView {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    active_window_id: String,
    #[serde(default)]
    windows: LuaList<WindowView>,
}

pub struct DirectIpc {
    stream: UnixStream,
    next_request_id: u64,
    reconnect_token: Option<String>,
    pending_events: VecDeque<EventLine>,
    read_buffer: Vec<u8>,
    message_opcode: Option<u8>,
    message_buffer: Vec<u8>,
    write_buffer: Vec<u8>,
}

#[derive(Serialize)]
struct Request<'a, P: Serialize> {
    #[serde(rename = "type")]
    message_type: &'static str,
    id: &'a str,
    method: &'a str,
    payload: P,
}

#[derive(Serialize)]
struct AttachAllPayload {
    event_scope: &'static str,
}

#[derive(Serialize)]
struct FocusBlockPayload<'a> {
    session_id: &'a str,
    block_id: &'a str,
}

#[derive(Serialize)]
struct SessionViewPayload<'a> {
    session_id: &'a str,
}

#[derive(Serialize)]
struct EmptyArgs {}

#[derive(Serialize)]
struct BlockMethodPayload<'a> {
    session_id: &'a str,
    block_id: &'a str,
    method: &'a str,
    args: EmptyArgs,
}

impl DirectIpc {
    pub fn connect(path: Option<&Path>) -> IpcResult<Self> {
        let path = match path {
            Some(path) => path.to_path_buf(),
            None => discover_socket_path()
                .ok_or_else(|| IpcError("local server socket not found".into()))?,
        };
        let mut stream = UnixStream::connect(&path)
            .map_err(|error| IpcError(format!("connect {}: {}", path.display(), error)))?;
        websocket_handshake(&mut stream)?;
        let mut connection = Self {
            stream,
            next_request_id: 1,
            reconnect_token: None,
            pending_events: VecDeque::new(),
            read_buffer: Vec::new(),
            message_opcode: None,
            message_buffer: Vec::new(),
            write_buffer: Vec::new(),
        };
        connection.send_hello()?;
        connection.read_welcome()?;
        Ok(connection)
    }

    pub fn attach_all(&mut self) -> IpcResult<Vec<SessionSummary>> {
        let response: AttachAllResponse = self.call(
            "session.attach_all",
            &AttachAllPayload { event_scope: "all" },
        )?;
        Ok(response.sessions.0)
    }

    pub fn focus_block(&mut self, session_id: &str, block_id: &str) -> IpcResult<()> {
        #[derive(Deserialize)]
        struct Empty {}
        let _: Empty = self.call(
            "session.focus_block",
            &FocusBlockPayload {
                session_id,
                block_id,
            },
        )?;
        Ok(())
    }

    pub fn collect(&mut self) -> IpcResult<CollectOutput> {
        let summaries = self.attach_all()?;
        let mut sessions = Vec::with_capacity(summaries.len());
        for summary in summaries {
            let view: SessionView = self.call(
                "session.view",
                &SessionViewPayload {
                    session_id: &summary.session_id,
                },
            )?;
            let mut windows = Vec::with_capacity(view.windows.0.len());
            for window in view.windows.0 {
                let mut blocks = Vec::new();
                for layer in window.layers.0 {
                    for block_ref in layer.blocks.0 {
                        if block_ref.creator_name != "com.superlogical.terminal" {
                            continue;
                        }
                        let process = self.block_method::<ProcessInfo>(
                            &summary.session_id,
                            &block_ref.block_id,
                            "process",
                        )?;
                        let status = self.block_method::<StatusInfo>(
                            &summary.session_id,
                            &block_ref.block_id,
                            "program_status",
                        )?;
                        let title = self.block_method::<TerminalTitle>(
                            &summary.session_id,
                            &block_ref.block_id,
                            "title",
                        )?;
                        blocks.push(BlockData {
                            block_id: block_ref.block_id,
                            label: block_ref.label,
                            process: Some(process),
                            program_status: Some(status),
                            terminal_title: Some(title),
                        });
                    }
                }
                windows.push(WindowData {
                    window_id: window.window_id,
                    label: window.label,
                    focused_block_id: window.focused_block_id,
                    blocks: LuaList(blocks),
                });
            }
            sessions.push(SessionData {
                session_id: view.session_id,
                label: if view.label.is_empty() {
                    summary.label
                } else {
                    view.label
                },
                active_window_id: view.active_window_id,
                windows: LuaList(windows),
            });
        }
        self.release_buffers();
        Ok(CollectOutput {
            sessions: LuaList(sessions),
        })
    }

    /// Give back oversized frame buffers so one large message does not raise the
    /// steady-state footprint for the rest of the process lifetime.
    fn release_buffers(&mut self) {
        const RETAIN_BYTES: usize = 32 * 1024;
        if self.read_buffer.capacity() > RETAIN_BYTES {
            self.read_buffer.shrink_to(RETAIN_BYTES);
        }
        if self.message_buffer.capacity() > RETAIN_BYTES {
            self.message_buffer.shrink_to(RETAIN_BYTES);
        }
        if self.write_buffer.capacity() > RETAIN_BYTES {
            self.write_buffer.shrink_to(RETAIN_BYTES);
        }
    }

    pub fn next_refresh_event(&mut self) -> IpcResult<bool> {
        if let Some(event) = self.pending_events.pop_front() {
            return Ok(should_refresh_event(&event));
        }
        let Some(event) = self.read_event()? else {
            return Ok(false);
        };
        Ok(should_refresh_event(&event))
    }

    pub fn as_raw_fd(&self) -> i32 {
        self.stream.as_raw_fd()
    }

    pub fn set_nonblocking(&mut self, enabled: bool) -> IpcResult<()> {
        self.stream.set_nonblocking(enabled)?;
        Ok(())
    }

    pub fn try_next_refresh_event(&mut self) -> IpcResult<bool> {
        if let Some(event) = self.pending_events.pop_front() {
            return Ok(should_refresh_event(&event));
        }
        loop {
            let Some((fin, opcode, payload)) = self.try_read_frame()? else {
                return Ok(false);
            };
            match opcode {
                0x8 => {
                    let _ = self.send_frame(0x8, &payload);
                    return Err(IpcError("control connection closed".into()));
                }
                0x9 => self.send_frame(0xA, &payload)?,
                0xA => {}
                _ => {
                    let Some((message_opcode, message_payload)) =
                        self.assemble_message(fin, opcode, payload)?
                    else {
                        continue;
                    };
                    if message_opcode == 0x2 {
                        return Err(IpcError("binary control message".into()));
                    }
                    let event: ServerMessage<serde::de::IgnoredAny> =
                        serde_json::from_slice(&message_payload).map_err(|error| {
                            IpcError(format!("decode control message: {}", error))
                        })?;
                    match event {
                        ServerMessage::Event(event) => {
                            return Ok(should_refresh_event(&event.payload))
                        }
                        ServerMessage::Response(_) | ServerMessage::Welcome(_) => continue,
                    }
                }
            }
        }
    }

    fn block_method<T: serde::de::DeserializeOwned>(
        &mut self,
        session_id: &str,
        block_id: &str,
        method: &str,
    ) -> IpcResult<T> {
        self.call(
            "block.method",
            &BlockMethodPayload {
                session_id,
                block_id,
                method,
                args: EmptyArgs {},
            },
        )
    }

    fn send_hello(&mut self) -> IpcResult<()> {
        let hello = Hello {
            message_type: "hello",
            api_revision: API_REVISION,
            client: ClientInfo {
                kind: "cli",
                platform: "macos",
                name: "rex-agents-tui",
                version: env!("CARGO_PKG_VERSION"),
            },
        };
        let payload = serde_json::to_vec(&hello)?;
        self.send_frame(0x1, &payload)
    }

    fn read_welcome(&mut self) -> IpcResult<()> {
        let message = self.read_server_message::<serde::de::IgnoredAny>()?;
        let ServerMessage::Welcome(welcome) = message else {
            return Err(IpcError("first control message was not welcome".into()));
        };
        if welcome.protocol != CONTROL_PROTOCOL {
            return Err(IpcError(format!(
                "unexpected control protocol {}",
                welcome.protocol
            )));
        }
        self.reconnect_token = welcome.client.and_then(|client| client.reconnect_token);
        Ok(())
    }

    fn call<T: serde::de::DeserializeOwned, P: Serialize>(
        &mut self,
        method: &str,
        payload: &P,
    ) -> IpcResult<T> {
        let id = self.next_request_id.to_string();
        self.next_request_id += 1;
        let request = Request {
            message_type: "request",
            id: &id,
            method,
            payload,
        };
        let bytes = serde_json::to_vec(&request)?;
        self.stream.set_nonblocking(false)?;
        self.send_frame(0x1, &bytes)?;
        loop {
            match self.read_server_message::<T>()? {
                ServerMessage::Welcome(_) => {
                    return Err(IpcError("unexpected second welcome".into()))
                }
                ServerMessage::Event(event) => self.pending_events.push_back(event.payload),
                ServerMessage::Response(response) => {
                    if response.id != id {
                        continue;
                    }
                    if let Some(error) = response.error {
                        self.stream.set_nonblocking(true)?;
                        return Err(IpcError(format!("{}: {}", error.code, error.message)));
                    }
                    let result = response
                        .payload
                        .ok_or_else(|| IpcError(format!("{} returned no payload", method)));
                    self.stream.set_nonblocking(true)?;
                    return result;
                }
            }
        }
    }

    fn read_event(&mut self) -> IpcResult<Option<EventLine>> {
        loop {
            match self.read_server_message::<serde::de::IgnoredAny>()? {
                ServerMessage::Event(event) => return Ok(Some(event.payload)),
                ServerMessage::Response(_) => continue,
                ServerMessage::Welcome(_) => continue,
            }
        }
    }

    fn read_server_message<T: serde::de::DeserializeOwned>(
        &mut self,
    ) -> IpcResult<ServerMessage<T>> {
        loop {
            let (fin, opcode, payload) = self.read_frame()?;
            match opcode {
                0x8 => {
                    let _ = self.send_frame(0x8, &payload);
                    return Err(IpcError("control connection closed".into()));
                }
                0x9 => self.send_frame(0xA, &payload)?,
                0xA => {}
                _ => {
                    let Some((message_opcode, message_payload)) =
                        self.assemble_message(fin, opcode, payload)?
                    else {
                        continue;
                    };
                    if message_opcode == 0x2 {
                        return Err(IpcError("binary control message".into()));
                    }
                    let message: ServerMessage<T> = serde_json::from_slice(&message_payload)
                        .map_err(|error| IpcError(format!("decode control message: {}", error)))?;
                    return Ok(message);
                }
            }
        }
    }

    fn assemble_message(
        &mut self,
        fin: bool,
        opcode: u8,
        payload: Vec<u8>,
    ) -> IpcResult<Option<(u8, Vec<u8>)>> {
        match opcode {
            0x1 | 0x2 => {
                if fin {
                    return Ok(Some((opcode, payload)));
                }
                self.message_opcode = Some(opcode);
                self.message_buffer = payload;
                Ok(None)
            }
            0x0 => {
                let Some(start) = self.message_opcode.take() else {
                    return Err(IpcError("WebSocket continuation without a message".into()));
                };
                self.message_buffer.extend_from_slice(&payload);
                if fin {
                    let payload = std::mem::take(&mut self.message_buffer);
                    return Ok(Some((start, payload)));
                }
                self.message_opcode = Some(start);
                Ok(None)
            }
            _ => Err(IpcError(format!("unexpected WebSocket opcode {}", opcode))),
        }
    }

    fn send_frame(&mut self, opcode: u8, payload: &[u8]) -> IpcResult<()> {
        let mask = random_mask();
        let DirectIpc {
            stream,
            write_buffer,
            ..
        } = self;
        let frame = &mut *write_buffer;
        frame.clear();
        frame.reserve(payload.len() + 14);
        frame.push(0x80 | opcode);
        let len = payload.len();
        if len < 126 {
            frame.push(0x80 | len as u8);
        } else if len <= u16::MAX as usize {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (idx, byte) in payload.iter().enumerate() {
            frame.push(byte ^ mask[idx & 3]);
        }
        stream.write_all(frame)?;
        stream.flush()?;
        Ok(())
    }

    fn read_frame(&mut self) -> IpcResult<(bool, u8, Vec<u8>)> {
        loop {
            if let Some(frame) = take_frame(&mut self.read_buffer)? {
                return Ok(frame);
            }
            let mut chunk = [0; 8192];
            let read = self.stream.read(&mut chunk)?;
            if read == 0 {
                return Err(IpcError("control connection closed".into()));
            }
            self.read_buffer.extend_from_slice(&chunk[..read]);
            if self.read_buffer.len() > 16 * 1024 * 1024 {
                return Err(IpcError("WebSocket frame exceeds limit".into()));
            }
        }
    }

    fn try_read_frame(&mut self) -> IpcResult<Option<(bool, u8, Vec<u8>)>> {
        loop {
            if let Some(frame) = take_frame(&mut self.read_buffer)? {
                return Ok(Some(frame));
            }
            let mut chunk = [0; 8192];
            let read = match self.stream.read(&mut chunk) {
                Ok(read) => read,
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::Interrupted =>
                {
                    return Ok(None)
                }
                Err(error) => return Err(error.into()),
            };
            if read == 0 {
                return Err(IpcError("control connection closed".into()));
            }
            self.read_buffer.extend_from_slice(&chunk[..read]);
            if self.read_buffer.len() > 16 * 1024 * 1024 {
                return Err(IpcError("WebSocket frame exceeds limit".into()));
            }
        }
    }
}

fn take_frame(buffer: &mut Vec<u8>) -> IpcResult<Option<(bool, u8, Vec<u8>)>> {
    if buffer.len() < 2 {
        return Ok(None);
    }
    let fin = buffer[0] & 0x80 != 0;
    let opcode = buffer[0] & 0x0f;
    let masked = buffer[1] & 0x80 != 0;
    let mut len = (buffer[1] & 0x7f) as usize;
    let mut header_len = 2;
    if len == 126 {
        if buffer.len() < 4 {
            return Ok(None);
        }
        len = u16::from_be_bytes([buffer[2], buffer[3]]) as usize;
        header_len = 4;
    } else if len == 127 {
        if buffer.len() < 10 {
            return Ok(None);
        }
        let raw = u64::from_be_bytes(buffer[2..10].try_into().expect("eight bytes"));
        len = usize::try_from(raw).map_err(|_| IpcError("WebSocket frame too large".into()))?;
        header_len = 10;
    }
    if len > 16 * 1024 * 1024 {
        return Err(IpcError("WebSocket frame exceeds limit".into()));
    }
    let mask_len = if masked { 4 } else { 0 };
    let total_len = header_len + mask_len + len;
    if buffer.len() < total_len {
        return Ok(None);
    }
    let mask_start = header_len;
    let payload_start = header_len + mask_len;
    let mask = if masked {
        Some(buffer[mask_start..payload_start].to_vec())
    } else {
        None
    };
    let mut payload = buffer[payload_start..total_len].to_vec();
    if let Some(mask) = mask {
        for (idx, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[idx & 3];
        }
    }
    buffer.drain(..total_len);
    Ok(Some((fin, opcode, payload)))
}

pub fn discover_socket_path() -> Option<PathBuf> {
    if let Some(server) = std::env::var_os("REX_SERVER") {
        if let Some(path) = parse_unix_endpoint(server.to_string_lossy().as_ref()) {
            return Some(path);
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let servers = Path::new(&home)
            .join("Library")
            .join("Application Support")
            .join("rex")
            .join("servers");
        if let Ok(entries) = std::fs::read_dir(servers) {
            for entry in entries.flatten() {
                let runtime = entry.path().join("runtime.json");
                let Ok(raw) = std::fs::read(&runtime) else {
                    continue;
                };
                let Ok(metadata) = serde_json::from_slice::<RuntimeMetadata>(&raw) else {
                    continue;
                };
                if let Some(path) = parse_unix_endpoint(&metadata.endpoint) {
                    return Some(path);
                }
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let path = Path::new(&home)
            .join("Library")
            .join("Application Support")
            .join("rex")
            .join("server.sock");
        if path.exists() {
            return Some(path);
        }
    }
    if let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") {
        let path = Path::new(&runtime).join("rex").join("server.sock");
        if path.exists() {
            return Some(path);
        }
    }
    if let Some(uid) = std::env::var_os("UID") {
        let path = Path::new("/run/user")
            .join(uid)
            .join("rex")
            .join("server.sock");
        if path.exists() {
            return Some(path);
        }
    }
    None
}

fn websocket_handshake(stream: &mut UnixStream) -> IpcResult<()> {
    let key_bytes = random_key();
    let key = base64(&key_bytes);
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Protocol: {}\r\n\r\n",
        CONTROL_PATH, key, CONTROL_PROTOCOL
    );
    stream.write_all(request.as_bytes())?;
    let mut response = Vec::new();
    let mut byte = [0; 1];
    loop {
        stream.read_exact(&mut byte)?;
        response.push(byte[0]);
        if response.ends_with(b"\r\n\r\n") {
            break;
        }
        if response.len() > 16 * 1024 {
            return Err(IpcError("control handshake response too large".into()));
        }
    }
    let response = String::from_utf8(response)
        .map_err(|_| IpcError("control handshake was not UTF-8".into()))?;
    if !response.starts_with("HTTP/1.1 101 ") {
        return Err(IpcError(format!(
            "control handshake failed: {}",
            response.lines().next().unwrap_or("")
        )));
    }
    if !response
        .to_ascii_lowercase()
        .contains(&format!("sec-websocket-protocol: {}", CONTROL_PROTOCOL).to_ascii_lowercase())
    {
        return Err(IpcError("server did not select rex.control.v1".into()));
    }
    let expected = base64(
        Sha1::digest(format!("{}258EAFA5-E914-47DA-95CA-C5AB0DC85B11", key).as_bytes()).as_slice(),
    );
    if !response
        .to_ascii_lowercase()
        .contains(&format!("sec-websocket-accept: {}", expected).to_ascii_lowercase())
    {
        return Err(IpcError("control handshake key verification failed".into()));
    }
    Ok(())
}

fn random_mask() -> [u8; 4] {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(nanos);
    hasher.write_u64(std::process::id() as u64);
    let value = hasher.finish();
    let bytes = value.to_be_bytes();
    [bytes[0], bytes[1], bytes[2], bytes[3]]
}

fn random_key() -> [u8; 16] {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or(0),
    );
    hasher.write_u64(std::process::id() as u64);
    let first = hasher.finish().to_be_bytes();
    hasher.write_u64(first[0] as u64);
    let second = hasher.finish().to_be_bytes();
    let mut out = [0; 16];
    out[..8].copy_from_slice(&first);
    out[8..].copy_from_slice(&second);
    out
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = *chunk.get(1).unwrap_or(&0);
        let b2 = *chunk.get(2).unwrap_or(&0);
        out.push(ALPHABET[(b0 >> 2) as usize] as char);
        out.push(ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(b2 & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn parse_unix_endpoint(endpoint: &str) -> Option<PathBuf> {
    let path = endpoint.strip_prefix("unix://")?;
    let path = percent_decode(path);
    if path.starts_with('/') && Path::new(&path).exists() {
        Some(PathBuf::from(path))
    } else {
        None
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        if bytes[idx] == b'%' && idx + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[idx + 1..idx + 3]).unwrap_or("");
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                out.push(byte);
                idx += 3;
                continue;
            }
        }
        out.push(bytes[idx]);
        idx += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires the user's local Rex server"]
    fn direct_ipc_collects_from_local_server() {
        let mut ipc = DirectIpc::connect(None).expect("connect to local Rex IPC");
        let output = ipc.collect().expect("collect local Rex sessions");
        let sessions = output.sessions.0.len();
        assert!(sessions > 0, "local Rex server reported no sessions");
    }
}
