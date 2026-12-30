//! Stack-agnostic implementation of `rig-verify` semantic protocol 1.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::env;
use std::fs::{self, Permissions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Semantic protocol version implemented by this crate.
pub const PROTOCOL_VERSION: u64 = 1;

/// Maximum wire frame length in bytes, including the trailing LF (`\n`).
pub const MAX_FRAME_BYTES: usize = 65_536;

/// Per-operation socket I/O timeout required by protocol 1.
pub const IO_TIMEOUT: Duration = Duration::from_secs(2);

/// Environment variable providing the Unix socket path.
pub const ENV_SOCKET: &str = "RIG_VERIFY_SOCKET";

/// Environment variable providing the per-session authentication token.
pub const ENV_TOKEN: &str = "RIG_VERIFY_TOKEN";

/// Opt-in configuration read from `RIG_VERIFY_SOCKET` and `RIG_VERIFY_TOKEN`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvConfig {
    pub socket_path: PathBuf,
    pub token: String,
}

impl EnvConfig {
    /// Returns `Some(EnvConfig)` only when both `RIG_VERIFY_SOCKET` and
    /// `RIG_VERIFY_TOKEN` are set and non-empty. Returns `None` in normal runs.
    pub fn from_env() -> Option<Self> {
        let socket_path = env::var_os(ENV_SOCKET)?;
        let token = env::var(ENV_TOKEN).ok()?;
        if socket_path.is_empty() || token.is_empty() {
            return None;
        }
        Some(Self {
            socket_path: PathBuf::from(socket_path),
            token,
        })
    }
}

/// Renderer metadata reported in the `hello` handshake.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RendererInfo {
    pub name: String,
    pub api: String,
    pub class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toolkit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_size: Option<[i64; 2]>,
}

impl RendererInfo {
    pub fn new(name: impl Into<String>, api: impl Into<String>, class: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            api: api.into(),
            class: class.into(),
            ..Default::default()
        }
    }

    /// Classifies an OpenGL/Vulkan renderer string as `"software"`, `"hardware"`,
    /// or `"unknown"`.
    pub fn classify_renderer(renderer: &str) -> &'static str {
        let lower = renderer.to_lowercase();
        if lower.contains("llvmpipe")
            || lower.contains("softpipe")
            || lower.contains("swrast")
            || lower.contains("software")
        {
            "software"
        } else if !renderer.is_empty() {
            "hardware"
        } else {
            "unknown"
        }
    }

    pub fn toolkit(mut self, toolkit: impl Into<String>) -> Self {
        self.toolkit = Some(toolkit.into());
        self
    }

    pub fn app_id(mut self, app_id: impl Into<String>) -> Self {
        self.app_id = Some(app_id.into());
        self
    }

    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = Some(scale);
        self
    }

    pub fn window_size(mut self, width: i64, height: i64) -> Self {
        self.window_size = Some([width, height]);
        self
    }
}

impl From<RendererInfo> for Value {
    fn from(info: RendererInfo) -> Self {
        serde_json::to_value(info).unwrap_or(Value::Null)
    }
}

/// Response payload for the `hello` handshake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelloInfo {
    pub version: u64,
    pub capabilities: Vec<String>,
    #[serde(skip_serializing_if = "Value::is_null")]
    pub renderer: Value,
}

impl HelloInfo {
    pub fn new<I, S>(capabilities: I, renderer: impl Into<Value>) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        Self {
            version: PROTOCOL_VERSION,
            capabilities: capabilities.into_iter().map(Into::into).collect(),
            renderer: renderer.into(),
        }
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// Builder and representation for a semantic node in protocol 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub id: String,
    pub parent: Option<Option<String>>,
    pub role: String,
    pub name: String,
    pub visible: bool,
    pub enabled: bool,
    pub focused: bool,
    pub selected: bool,
    pub actions: Vec<String>,
    pub value: Option<Value>,
    pub range: Option<[i64; 2]>,
    pub sensitive: bool,
    pub window: Option<Value>,
    pub bounds: Option<[f32; 4]>,
    pub coordinate_space: Option<String>,
    pub scale: Option<f32>,
    pub occluded: Option<bool>,
    pub revision: Option<u64>,
}

impl Node {
    pub fn new(id: impl Into<String>, role: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            parent: None,
            role: role.into(),
            name: name.into(),
            visible: true,
            enabled: true,
            focused: false,
            selected: false,
            actions: Vec::new(),
            value: None,
            range: None,
            sensitive: false,
            window: None,
            bounds: None,
            coordinate_space: None,
            scale: None,
            occluded: None,
            revision: None,
        }
    }

    /// Standard response object for an unknown node ID.
    pub fn absent(id: impl Into<String>) -> Value {
        json!({
            "id": id.into(),
            "state": "absent",
        })
    }

    /// Standard response object for a retired/stale node ID.
    pub fn stale(id: impl Into<String>) -> Value {
        json!({
            "id": id.into(),
            "state": "stale",
        })
    }

    /// Marks this node as a root node (`"parent": null`).
    pub fn root(mut self) -> Self {
        self.parent = Some(None);
        self
    }

    /// Sets the parent node ID (`"parent": "<id>"`).
    pub fn parent(mut self, parent: impl Into<String>) -> Self {
        self.parent = Some(Some(parent.into()));
        self
    }

    pub fn actions<I, S>(mut self, actions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.actions = actions.into_iter().map(Into::into).collect();
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.focused = focused;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn value(mut self, value: impl Into<Value>) -> Self {
        self.value = Some(value.into());
        self
    }

    pub fn range(mut self, min: i64, max: i64) -> Self {
        self.range = Some([min, max]);
        self
    }

    /// Marks this node as sensitive. Sensitive nodes always omit `value` when
    /// serialized to JSON.
    pub fn sensitive(mut self, sensitive: bool) -> Self {
        self.sensitive = sensitive;
        if sensitive {
            self.value = None;
        }
        self
    }

    pub fn window(mut self, window: impl Into<Value>) -> Self {
        self.window = Some(window.into());
        self
    }

    pub fn bounds(mut self, bounds: [f32; 4]) -> Self {
        self.bounds = Some(bounds);
        self
    }

    pub fn coordinate_space(mut self, space: impl Into<String>) -> Self {
        self.coordinate_space = Some(space.into());
        self
    }

    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = Some(scale);
        self
    }

    pub fn occluded(mut self, occluded: bool) -> Self {
        self.occluded = Some(occluded);
        self
    }

    pub fn revision(mut self, revision: u64) -> Self {
        self.revision = Some(revision);
        self
    }

    /// Serializes this node to a protocol 1 JSON object.
    pub fn to_value(&self) -> Value {
        let mut map = Map::new();
        map.insert("id".into(), json!(self.id));
        if let Some(parent) = &self.parent {
            map.insert(
                "parent".into(),
                match parent {
                    Some(p) => json!(p),
                    None => Value::Null,
                },
            );
        }
        map.insert("role".into(), json!(self.role));
        map.insert("name".into(), json!(self.name));
        map.insert("visible".into(), json!(self.visible));
        map.insert("enabled".into(), json!(self.enabled));
        map.insert("focused".into(), json!(self.focused));
        map.insert("selected".into(), json!(self.selected));
        map.insert("actions".into(), json!(self.actions));
        if self.sensitive {
            map.insert("sensitive".into(), json!(true));
        } else if let Some(v) = &self.value {
            map.insert("value".into(), v.clone());
        }
        if let Some(range) = self.range {
            map.insert("range".into(), json!(range));
        }
        if let Some(window) = &self.window {
            map.insert("window".into(), window.clone());
        }
        if let Some(bounds) = self.bounds {
            map.insert("bounds".into(), json!(bounds));
        }
        if let Some(space) = &self.coordinate_space {
            map.insert("coordinate_space".into(), json!(space));
        }
        if let Some(scale) = self.scale {
            map.insert("scale".into(), json!(scale));
        }
        if let Some(occluded) = self.occluded {
            map.insert("occluded".into(), json!(occluded));
        }
        if let Some(revision) = self.revision {
            map.insert("revision".into(), json!(revision));
        }
        Value::Object(map)
    }
}

/// Validated protocol 1 request passed to handlers.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub seq: u64,
    pub op: String,
    pub id: String,
    pub value: Value,
}

/// Application handler for protocol 1 operations.
///
/// Protocol framing, token authentication, version/sequence validation, and
/// node-level preconditions (absent/stale/hidden/disabled/unadvertised action)
/// are enforced automatically by `rig_bridge::core` before mutating methods are called.
pub trait Handler: Send {
    fn hello(&mut self) -> HelloInfo;

    fn inspect(&mut self, scope: &str) -> Result<Vec<Value>, String>;

    fn get(&mut self, id: &str) -> Result<Value, String>;

    fn invoke(&mut self, _id: &str) -> Result<Value, String> {
        Err("unsupported".into())
    }

    fn set(&mut self, _id: &str, _value: &Value) -> Result<Value, String> {
        Err("unsupported".into())
    }

    fn text(&mut self, _id: &str, _value: &Value) -> Result<Value, String> {
        Err("unsupported".into())
    }

    fn select(&mut self, _id: &str, _value: &Value) -> Result<Value, String> {
        Err("unsupported".into())
    }

    /// Handles app-defined custom capabilities (such as `seek`).
    fn custom(&mut self, _op: &str, _id: &str, _value: &Value) -> Result<Value, String> {
        Err("unsupported".into())
    }
}

/// Validates a node snapshot before executing a mutating or custom operation.
pub fn validate_mutation_target(node: &Value, op: &str) -> Result<(), String> {
    if op == "click" {
        return Err("unsupported".into());
    }
    if let Some(state) = node.get("state").and_then(Value::as_str) {
        return Err(match state {
            "absent" => "absent".into(),
            "stale" => "stale".into(),
            _ => "unsupported".into(),
        });
    }
    if node.get("visible").and_then(Value::as_bool) == Some(false) {
        return Err("target not visible".into());
    }
    if node.get("enabled").and_then(Value::as_bool) == Some(false) {
        return Err("target disabled".into());
    }
    let allowed = node
        .get("actions")
        .and_then(Value::as_array)
        .is_some_and(|actions| actions.iter().any(|a| a.as_str() == Some(op)));
    if !allowed {
        return Err("unsupported".into());
    }
    Ok(())
}

/// Stateful protocol 1 request validator and dispatcher.
pub struct Dispatcher {
    token: String,
    last_seq: Option<u64>,
}

impl Dispatcher {
    pub fn new(token: impl Into<String>) -> Self {
        Self {
            token: token.into(),
            last_seq: None,
        }
    }

    /// Processes a raw LF-terminated UTF-8 JSON frame and returns the JSON
    /// response object (without trailing LF).
    pub fn handle_frame<H: Handler>(&mut self, frame: &[u8], handler: &mut H) -> Value {
        if frame.is_empty() || frame.len() > MAX_FRAME_BYTES || !frame.ends_with(b"\n") {
            return error_reply(Value::Null, "invalid frame");
        }
        let Ok(text) = std::str::from_utf8(frame) else {
            return error_reply(Value::Null, "invalid frame");
        };
        let Ok(raw) = serde_json::from_str::<Value>(text) else {
            return error_reply(Value::Null, "invalid json");
        };
        let Some(obj) = raw.as_object() else {
            return error_reply(Value::Null, "invalid frame");
        };

        let seq_val = obj.get("seq").cloned().unwrap_or(Value::Null);

        // 1. Authenticate token (constant-time, no token leakage in errors).
        let provided_token = obj.get("token").and_then(Value::as_str);
        if !provided_token.is_some_and(|t| constant_time_eq(t.as_bytes(), self.token.as_bytes())) {
            return error_reply(seq_val, "unauthorized");
        }

        // 2. Validate protocol version.
        if obj.get("version").and_then(Value::as_u64) != Some(PROTOCOL_VERSION) {
            return error_reply(seq_val, "unsupported version");
        }

        // 3. Validate strictly increasing integer sequence number.
        let Some(seq) = obj.get("seq").and_then(Value::as_u64) else {
            return error_reply(seq_val, "invalid sequence");
        };
        if self.last_seq.is_some_and(|prev| seq <= prev) {
            return error_reply(json!(seq), "invalid sequence");
        }

        // 4. Validate op field.
        let Some(op) = obj.get("op").and_then(Value::as_str) else {
            return error_reply(json!(seq), "missing op");
        };
        if op.is_empty() {
            return error_reply(json!(seq), "missing op");
        }
        let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
        let value = obj.get("value").cloned().unwrap_or(Value::Null);

        // Auth, version, and seq are valid — record seq.
        self.last_seq = Some(seq);

        match dispatch_op(handler, op, id, &value) {
            Ok(result) => ok_reply(json!(seq), result),
            Err(err) => error_reply(json!(seq), &err),
        }
    }
}

fn dispatch_op<H: Handler>(
    handler: &mut H,
    op: &str,
    id: &str,
    value: &Value,
) -> Result<Value, String> {
    if op == "hello" {
        return Ok(handler.hello().to_value());
    }
    if op == "click" {
        return Err("unsupported".into());
    }

    let hello = handler.hello();
    if !hello.capabilities.iter().any(|c| c == op) {
        return Err("unsupported operation".into());
    }

    match op {
        "inspect" => handler.inspect(id).map(Value::Array),
        "get" => handler.get(id),
        "invoke" => {
            let node = handler.get(id)?;
            validate_mutation_target(&node, op)?;
            handler.invoke(id)
        }
        "set" => {
            let node = handler.get(id)?;
            validate_mutation_target(&node, op)?;
            handler.set(id, value)
        }
        "text" => {
            let node = handler.get(id)?;
            validate_mutation_target(&node, op)?;
            handler.text(id, value)
        }
        "select" => {
            let node = handler.get(id)?;
            validate_mutation_target(&node, op)?;
            handler.select(id, value)
        }
        custom => {
            let node = handler.get(id)?;
            validate_mutation_target(&node, custom)?;
            handler.custom(custom, id, value)
        }
    }
}

fn ok_reply(seq: Value, result: Value) -> Value {
    json!({
        "version": PROTOCOL_VERSION,
        "seq": seq,
        "result": result,
    })
}

fn error_reply(seq: Value, message: &str) -> Value {
    json!({
        "version": PROTOCOL_VERSION,
        "seq": seq,
        "error": message,
    })
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Reads a single LF-terminated frame capped at `MAX_FRAME_BYTES`.
fn read_frame(stream: &UnixStream) -> io::Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut limited = BufReader::new(stream.take((MAX_FRAME_BYTES + 1) as u64));
    limited.read_until(b'\n', &mut buf)?;
    Ok(buf)
}

/// Protocol 1 Unix socket server factory.
pub struct Server;

impl Server {
    /// Starts the protocol 1 listener if and only if both `RIG_VERIFY_SOCKET`
    /// and `RIG_VERIFY_TOKEN` are set in the environment.
    ///
    /// Returns `Ok(None)` without binding any socket or spawning any threads
    /// during normal runs.
    pub fn from_env<H: Handler + 'static>(handler: H) -> io::Result<Option<ServerHandle>> {
        let Some(cfg) = EnvConfig::from_env() else {
            return Ok(None);
        };
        Self::bind(cfg.socket_path, cfg.token, handler).map(Some)
    }

    /// Binds a protocol 1 Unix socket at `socket_path` with `0o600` (`umask 077`)
    /// permissions and spawns a background listener thread.
    pub fn bind<H: Handler + 'static>(
        socket_path: impl AsRef<Path>,
        token: impl Into<String>,
        mut handler: H,
    ) -> io::Result<ServerHandle> {
        let path = socket_path.as_ref().to_path_buf();
        let _ = fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let mut dispatcher = Dispatcher::new(token);

        let thread = thread::Builder::new()
            .name("rig-bridge-listener".into())
            .spawn(move || {
                while !stop_flag.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
                            let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
                            let reply = match read_frame(&stream) {
                                Ok(frame) => dispatcher.handle_frame(&frame, &mut handler),
                                Err(_) => error_reply(Value::Null, "invalid frame"),
                            };
                            let _ = writeln!(stream, "{reply}");
                            let _ = stream.flush();
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5));
                        }
                        Err(_) => {
                            if stop_flag.load(Ordering::SeqCst) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                }
            })?;

        Ok(ServerHandle {
            socket_path: path,
            stop,
            thread: Some(thread),
        })
    }
}

/// Handle to a running protocol 1 listener. Dropping it stops the listener and
/// removes the socket file.
pub struct ServerHandle {
    socket_path: PathBuf,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl ServerHandle {
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Signals the listener thread to stop, joins it, and removes the socket.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
        let _ = fs::remove_file(&self.socket_path);
    }
}

impl Drop for ServerHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}
