use devprotocol::p_core::{
    EnvConfig, Handler, HelloInfo, Node, RendererInfo, Server, MAX_FRAME_BYTES,
};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("devprotocol-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn socket(&self) -> PathBuf {
        self.0.join("api")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct FullHandler {
    count: i64,
    step: String,
    pinned: bool,
    timeline: i64,
    hidden_btn_visible: bool,
    disabled_btn_enabled: bool,
    mutations: Arc<AtomicUsize>,
}

impl FullHandler {
    fn new(mutations: Arc<AtomicUsize>) -> Self {
        Self {
            count: 0,
            step: "1".into(),
            pinned: false,
            timeline: 20,
            hidden_btn_visible: false,
            disabled_btn_enabled: false,
            mutations,
        }
    }
}

impl Handler for FullHandler {
    fn hello(&mut self) -> HelloInfo {
        HelloInfo::new(
            ["inspect", "get", "invoke", "set", "text", "select", "seek"],
            RendererInfo::new("TestRenderer", "none", "unknown")
                .toolkit("headless")
                .app_id("devprotocol.test"),
        )
    }

    fn inspect(&mut self, scope: &str) -> Result<Vec<Value>, String> {
        let ids = [
            "app",
            "app.btn",
            "app.step",
            "app.pin",
            "app.timeline",
            "app.hidden",
            "app.disabled",
            "app.secret",
        ];
        let mut out = Vec::new();
        for id in ids {
            if scope.is_empty() || id == scope || id.starts_with(&format!("{scope}.")) {
                out.push(self.get(id)?);
            }
        }
        Ok(out)
    }

    fn get(&mut self, id: &str) -> Result<Value, String> {
        let node = match id {
            "app" => Node::new("app", "window", "App").root().to_value(),
            "app.btn" => Node::new("app.btn", "button", "Increment")
                .parent("app")
                .actions(["click", "invoke"])
                .value(self.count)
                .to_value(),
            "app.step" => Node::new("app.step", "textbox", "Step")
                .parent("app")
                .actions(["set", "text"])
                .value(self.step.clone())
                .range(1, 99)
                .to_value(),
            "app.pin" => Node::new("app.pin", "checkbox", "Pinned")
                .parent("app")
                .actions(["select"])
                .selected(self.pinned)
                .to_value(),
            "app.timeline" => Node::new("app.timeline", "slider", "Timeline")
                .parent("app")
                .actions(["seek"])
                .value(self.timeline)
                .range(0, 100)
                .to_value(),
            "app.hidden" => Node::new("app.hidden", "button", "Hidden")
                .parent("app")
                .actions(["invoke"])
                .visible(self.hidden_btn_visible)
                .to_value(),
            "app.disabled" => Node::new("app.disabled", "button", "Disabled")
                .parent("app")
                .actions(["invoke"])
                .enabled(self.disabled_btn_enabled)
                .to_value(),
            "app.secret" => Node::new("app.secret", "textbox", "API Key")
                .parent("app")
                .value("top-secret-value")
                .sensitive(true)
                .to_value(),
            _ => Node::absent(id),
        };
        Ok(node)
    }

    fn invoke(&mut self, id: &str) -> Result<Value, String> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        match id {
            "app.btn" => {
                self.count += 1;
                self.get(id)
            }
            _ => Err("unsupported".into()),
        }
    }

    fn set(&mut self, id: &str, value: &Value) -> Result<Value, String> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        if id != "app.step" {
            return Err("unsupported".into());
        }
        let s = match value {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            _ => return Err("invalid value".into()),
        };
        let n: i64 = s.parse().map_err(|_| "invalid value".to_string())?;
        if !(1..=99).contains(&n) {
            return Err("invalid value".into());
        }
        self.step = n.to_string();
        self.get(id)
    }

    fn text(&mut self, id: &str, value: &Value) -> Result<Value, String> {
        self.set(id, value)
    }

    fn select(&mut self, id: &str, value: &Value) -> Result<Value, String> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        if id != "app.pin" {
            return Err("unsupported".into());
        }
        self.pinned = value.as_bool().ok_or_else(|| "invalid value".to_string())?;
        self.get(id)
    }

    fn custom(&mut self, op: &str, id: &str, value: &Value) -> Result<Value, String> {
        self.mutations.fetch_add(1, Ordering::SeqCst);
        if op == "seek" && id == "app.timeline" {
            let n = value.as_i64().ok_or_else(|| "invalid value".to_string())?;
            if !(0..=100).contains(&n) {
                return Err("invalid value".into());
            }
            self.timeline = n;
            return self.get(id);
        }
        Err("unsupported".into())
    }
}

fn send_raw(sock: &Path, payload: &[u8]) -> String {
    let mut stream = UnixStream::connect(sock).expect("connect to socket");
    stream.write_all(payload).expect("write request");
    stream.shutdown(std::net::Shutdown::Write).ok();
    let mut line = String::new();
    let mut reader = BufReader::new(stream);
    let _ = reader.read_line(&mut line);
    line
}

fn rpc(sock: &Path, token: &str, seq: u64, op: &str, id: &str, value: Value) -> Value {
    let req = json!({
        "version": 1,
        "seq": seq,
        "token": token,
        "op": op,
        "id": id,
        "value": value,
    });
    let raw = send_raw(sock, format!("{req}\n").as_bytes());
    serde_json::from_str(&raw).expect("valid json response")
}

#[test]
fn env_opt_in_is_noop_when_unset() {
    // Ensure normal runs without DEV_CHECK_SOCKET / DEV_CHECK_TOKEN return None.
    assert!(std::env::var_os("DEV_CHECK_SOCKET").is_none());
    assert!(EnvConfig::from_env().is_none());
    let handle = Server::from_env(FullHandler::new(Arc::new(AtomicUsize::new(0))))
        .expect("from_env must succeed");
    assert!(handle.is_none());
}

#[test]
fn rejects_invalid_token_and_unsupported_version_without_side_effects() {
    let dir = TestDir::new("auth");
    let sock = dir.socket();
    let secret = "super-secret-token-12345";
    let mutations = Arc::new(AtomicUsize::new(0));

    let _server =
        Server::bind(&sock, secret, FullHandler::new(Arc::clone(&mutations))).expect("bind server");

    // Socket permissions must satisfy umask 077 (mode & 0o077 == 0).
    let mode = std::fs::metadata(&sock).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "socket permissions too open: {mode:o}");

    // 1. Invalid token
    let bad_tok_req = json!({
        "version": 1,
        "seq": 9,
        "token": "wrong-token",
        "op": "invoke",
        "id": "app.btn",
        "value": null
    });
    let raw = send_raw(&sock, format!("{bad_tok_req}\n").as_bytes());
    assert!(!raw.contains(secret), "secret token must never leak: {raw}");
    let resp: Value = serde_json::from_str(&raw).expect("valid json error");
    assert_eq!(resp["version"], 1);
    assert_eq!(resp["seq"], 9);
    assert!(resp["error"].as_str().is_some());
    assert!(resp.get("result").is_none());

    // 2. Unsupported version
    let bad_ver_req = json!({
        "version": 2,
        "seq": 10,
        "token": secret,
        "op": "invoke",
        "id": "app.btn",
        "value": null
    });
    let raw = send_raw(&sock, format!("{bad_ver_req}\n").as_bytes());
    assert!(!raw.contains(secret), "secret token must never leak: {raw}");
    let resp: Value = serde_json::from_str(&raw).expect("valid json error");
    assert_eq!(resp["version"], 1);
    assert_eq!(resp["seq"], 10);
    assert!(resp["error"].as_str().is_some());
    assert!(resp.get("result").is_none());

    // 3. Subsequent valid request with seq=1 still succeeds (rejected requests didn't poison seq).
    let ok = rpc(&sock, secret, 1, "hello", "", Value::Null);
    assert_eq!(ok["version"], 1);
    assert_eq!(ok["seq"], 1);
    assert_eq!(ok["result"]["version"], 1);

    // 4. Replayed / decreasing seq is rejected without side effects.
    let replay = rpc(&sock, secret, 1, "invoke", "app.btn", Value::Null);
    assert_eq!(replay["seq"], 1);
    assert!(replay["error"].as_str().is_some());

    assert_eq!(
        mutations.load(Ordering::SeqCst),
        0,
        "rejected requests must have no side effects"
    );
}

#[test]
fn rejects_malformed_incomplete_and_oversized_frames() {
    let dir = TestDir::new("frames");
    let sock = dir.socket();
    let secret = "tok";
    let mutations = Arc::new(AtomicUsize::new(0));
    let _server =
        Server::bind(&sock, secret, FullHandler::new(Arc::clone(&mutations))).expect("bind server");

    // Incomplete frame (no trailing LF)
    let raw = send_raw(
        &sock,
        br#"{"version":1,"seq":1,"token":"tok","op":"hello","id":"","value":null}"#,
    );
    let resp: Value = serde_json::from_str(&raw).expect("json error");
    assert_eq!(resp["version"], 1);
    assert!(resp["error"].as_str().is_some());

    // Malformed JSON
    let raw = send_raw(&sock, b"{not json\n");
    let resp: Value = serde_json::from_str(&raw).expect("json error");
    assert_eq!(resp["version"], 1);
    assert!(resp["error"].as_str().is_some());

    // Oversized frame (> 65536 bytes including LF)
    let mut big = vec![b' '; MAX_FRAME_BYTES + 10];
    big.push(b'\n');
    let raw = send_raw(&sock, &big);
    let resp: Value = serde_json::from_str(&raw).expect("json error");
    assert_eq!(resp["version"], 1);
    assert!(resp["error"].as_str().is_some());

    assert_eq!(mutations.load(Ordering::SeqCst), 0);
}

#[test]
fn handles_standard_ops_custom_capabilities_and_target_preconditions() {
    let dir = TestDir::new("ops");
    let sock = dir.socket();
    let secret = "tok-ops";
    let mutations = Arc::new(AtomicUsize::new(0));
    let _server =
        Server::bind(&sock, secret, FullHandler::new(Arc::clone(&mutations))).expect("bind server");

    // hello
    let r = rpc(&sock, secret, 1, "hello", "", Value::Null);
    assert_eq!(r["result"]["version"], 1);
    assert_eq!(r["result"]["renderer"]["toolkit"], "headless");

    // inspect full tree and scoped subtree
    let r = rpc(&sock, secret, 2, "inspect", "", Value::Null);
    let nodes = r["result"].as_array().expect("inspect array");
    assert_eq!(nodes.len(), 8);

    let r = rpc(&sock, secret, 3, "inspect", "app.btn", Value::Null);
    let nodes = r["result"].as_array().expect("scoped array");
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0]["id"], "app.btn");

    // get known, absent, and sensitive nodes
    let r = rpc(&sock, secret, 4, "get", "does.not.exist", Value::Null);
    assert_eq!(r["result"]["id"], "does.not.exist");
    assert_eq!(r["result"]["state"], "absent");

    let r = rpc(&sock, secret, 5, "get", "app.secret", Value::Null);
    assert_eq!(r["result"]["sensitive"], true);
    assert!(
        r["result"].get("value").is_none(),
        "sensitive node must omit value"
    );

    // standard ops: invoke, set, text, select, custom seek
    let r = rpc(&sock, secret, 6, "invoke", "app.btn", Value::Null);
    assert_eq!(r["result"]["value"], 1);

    let r = rpc(&sock, secret, 7, "set", "app.step", json!(5));
    assert_eq!(r["result"]["value"], "5");

    let r = rpc(&sock, secret, 8, "text", "app.step", json!("12"));
    assert_eq!(r["result"]["value"], "12");

    let r = rpc(&sock, secret, 9, "select", "app.pin", json!(true));
    assert_eq!(r["result"]["selected"], true);

    let r = rpc(&sock, secret, 10, "seek", "app.timeline", json!(80));
    assert_eq!(r["result"]["value"], 80);

    let before_rejects = mutations.load(Ordering::SeqCst);

    // click RPC must always be rejected
    let r = rpc(&sock, secret, 11, "click", "app.btn", Value::Null);
    assert!(r["error"].as_str().is_some());

    // hidden / disabled / absent / unadvertised action targets rejected without side effects
    let r = rpc(&sock, secret, 12, "invoke", "app.hidden", Value::Null);
    assert!(r["error"].as_str().is_some());

    let r = rpc(&sock, secret, 13, "invoke", "app.disabled", Value::Null);
    assert!(r["error"].as_str().is_some());

    let r = rpc(&sock, secret, 14, "invoke", "missing.id", Value::Null);
    assert!(r["error"].as_str().is_some());

    let r = rpc(&sock, secret, 15, "seek", "app.btn", json!(50));
    assert!(r["error"].as_str().is_some());

    let r = rpc(&sock, secret, 16, "unknown_op", "app.btn", Value::Null);
    assert!(r["error"].as_str().is_some());

    assert_eq!(
        mutations.load(Ordering::SeqCst),
        before_rejects,
        "precondition rejections must not call handler mutations"
    );
}
