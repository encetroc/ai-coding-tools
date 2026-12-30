//! Optional `desktop-egui` (`egui`) adapter built on [`crate::core`].
//!
//! Tracks widget bounds, visibility, enabled/focused state, occlusion, window
//! metadata, and monotonic activation `revision`, while queuing mutating
//! protocol requests to drain safely on the `egui` UI thread.

use crate::core::{
    EnvConfig, Handler, HelloInfo, Node, RendererInfo, Server, ServerHandle, IO_TIMEOUT,
};
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};

/// Converts an `egui::Rect` to rounded `[left, top, width, height]` logical bounds.
pub fn rect_to_bounds(rect: egui::Rect) -> [f32; 4] {
    [
        (rect.min.x * 100.0).round() / 100.0,
        (rect.min.y * 100.0).round() / 100.0,
        (rect.width() * 100.0).round() / 100.0,
        (rect.height() * 100.0).round() / 100.0,
    ]
}

/// A validated mutating or custom protocol request drained on the UI thread.
#[derive(Debug, Clone, PartialEq)]
pub struct MutationRequest {
    pub op: String,
    pub id: String,
    pub value: Value,
}

/// A dequeued mutation request awaiting completion via [`EguiBridge::complete_mutation`].
pub struct PendingMutation {
    req: MutationRequest,
    reply: SyncSender<Result<Value, String>>,
}

impl PendingMutation {
    pub fn request(&self) -> &MutationRequest {
        &self.req
    }
}

struct PendingReply {
    id: String,
    reply: SyncSender<Result<Value, String>>,
}

struct StagedReply {
    node: Value,
    reply: SyncSender<Result<Value, String>>,
}

#[derive(Default)]
struct NodeSnapshot {
    order: Vec<String>,
    nodes: HashMap<String, Value>,
}

impl NodeSnapshot {
    fn get(&self, id: &str) -> Value {
        self.nodes
            .get(id)
            .cloned()
            .unwrap_or_else(|| Node::absent(id))
    }

    fn inspect(&self, scope: &str) -> Vec<Value> {
        let prefix = if scope.is_empty() {
            String::new()
        } else {
            format!("{scope}.")
        };
        self.order
            .iter()
            .filter(|id| scope.is_empty() || id.as_str() == scope || id.starts_with(&prefix))
            .filter_map(|id| self.nodes.get(id).cloned())
            .collect()
    }
}

struct BridgeTransportHandler {
    hello: Arc<Mutex<HelloInfo>>,
    snapshot: Arc<Mutex<NodeSnapshot>>,
    tx: Sender<PendingMutation>,
    ctx: egui::Context,
}

impl BridgeTransportHandler {
    fn enqueue(&self, op: &str, id: &str, value: &Value) -> Result<Value, String> {
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        self.tx
            .send(PendingMutation {
                req: MutationRequest {
                    op: op.to_string(),
                    id: id.to_string(),
                    value: value.clone(),
                },
                reply: reply_tx,
            })
            .map_err(|_| "ui thread unavailable".to_string())?;
        self.ctx.request_repaint();
        reply_rx
            .recv_timeout(IO_TIMEOUT)
            .map_err(|_| "ui thread timeout".to_string())?
    }
}

impl Handler for BridgeTransportHandler {
    fn hello(&mut self) -> HelloInfo {
        self.hello.lock().unwrap().clone()
    }

    fn inspect(&mut self, scope: &str) -> Result<Vec<Value>, String> {
        Ok(self.snapshot.lock().unwrap().inspect(scope))
    }

    fn get(&mut self, id: &str) -> Result<Value, String> {
        Ok(self.snapshot.lock().unwrap().get(id))
    }

    fn invoke(&mut self, id: &str) -> Result<Value, String> {
        self.enqueue("invoke", id, &Value::Null)
    }

    fn set(&mut self, id: &str, value: &Value) -> Result<Value, String> {
        self.enqueue("set", id, value)
    }

    fn text(&mut self, id: &str, value: &Value) -> Result<Value, String> {
        self.enqueue("text", id, value)
    }

    fn select(&mut self, id: &str, value: &Value) -> Result<Value, String> {
        self.enqueue("select", id, value)
    }

    fn custom(&mut self, op: &str, id: &str, value: &Value) -> Result<Value, String> {
        self.enqueue(op, id, value)
    }
}

/// Bridges an `egui` application to `rig_bridge::core`.
///
/// Typical per-frame lifecycle inside `eframe::App::update`:
/// 1. [`Self::begin_frame`] — flushes post-present replies staged on the prior
///    frame, then updates scale, window size, and mapped state.
/// 2. [`Self::drain_mutations`] — executes queued protocol mutations on the UI thread.
/// 3. Build widgets and register them with [`Self::register_window`] / [`Self::register_widget`].
/// 4. [`Self::finish_frame`] — publishes the fresh node snapshot, stages replies
///    for pending mutations (flushed on the next [`Self::begin_frame`] after
///    presentation), requests repaint if mutated, and lazily binds the opt-in
///    socket on the first frame when `RIG_VERIFY_SOCKET`/`RIG_VERIFY_TOKEN` are set.
pub struct EguiBridge {
    app_id: String,
    capabilities: Vec<String>,
    renderer: RendererInfo,
    mapped: bool,
    scale: f32,
    window_size: [f32; 2],
    revisions: HashMap<String, u64>,
    frame_order: Vec<String>,
    frame_nodes: HashMap<String, Node>,
    hello_shared: Arc<Mutex<HelloInfo>>,
    snapshot_shared: Arc<Mutex<NodeSnapshot>>,
    rx: Receiver<PendingMutation>,
    tx: Sender<PendingMutation>,
    pending_replies: Vec<PendingReply>,
    staged_replies: Vec<StagedReply>,
    mutated_this_frame: bool,
    auto_from_env: bool,
    env_checked: bool,
    server: Option<ServerHandle>,
}

impl EguiBridge {
    /// Creates a new `egui` protocol bridge.
    ///
    /// By default, the bridge automatically enables the protocol 1 socket on
    /// the first [`Self::finish_frame`] call if both `RIG_VERIFY_SOCKET` and
    /// `RIG_VERIFY_TOKEN` are set (no-op otherwise).
    pub fn new<I, S>(app_id: impl Into<String>, capabilities: I, mut renderer: RendererInfo) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let app_id = app_id.into();
        if renderer.toolkit.is_none() {
            renderer.toolkit = Some("egui/Wayland".into());
        }
        if renderer.app_id.is_none() {
            renderer.app_id = Some(app_id.clone());
        }
        let capabilities: Vec<String> = capabilities.into_iter().map(Into::into).collect();
        let hello = HelloInfo::new(capabilities.clone(), renderer.clone());
        let (tx, rx) = mpsc::channel();
        Self {
            app_id,
            capabilities,
            renderer,
            mapped: false,
            scale: 1.0,
            window_size: [0.0, 0.0],
            revisions: HashMap::new(),
            frame_order: Vec::new(),
            frame_nodes: HashMap::new(),
            hello_shared: Arc::new(Mutex::new(hello)),
            snapshot_shared: Arc::new(Mutex::new(NodeSnapshot::default())),
            rx,
            tx,
            pending_replies: Vec::new(),
            staged_replies: Vec::new(),
            mutated_this_frame: false,
            auto_from_env: true,
            env_checked: false,
            server: None,
        }
    }

    /// Disables automatic binding from `RIG_VERIFY_SOCKET` / `RIG_VERIFY_TOKEN`.
    pub fn disable_auto_from_env(&mut self) {
        self.auto_from_env = false;
    }

    /// Explicitly binds the protocol listener to `socket_path` with `token`.
    pub fn bind(
        &mut self,
        socket_path: impl AsRef<Path>,
        token: impl Into<String>,
        ctx: egui::Context,
    ) -> io::Result<()> {
        self.env_checked = true;
        let handler = BridgeTransportHandler {
            hello: Arc::clone(&self.hello_shared),
            snapshot: Arc::clone(&self.snapshot_shared),
            tx: self.tx.clone(),
            ctx,
        };
        self.server = Some(Server::bind(socket_path, token, handler)?);
        Ok(())
    }

    /// Updates renderer metadata (e.g. after querying OpenGL renderer strings).
    pub fn set_renderer(&mut self, mut renderer: RendererInfo) {
        if renderer.toolkit.is_none() {
            renderer.toolkit = Some("egui/Wayland".into());
        }
        if renderer.app_id.is_none() {
            renderer.app_id = Some(self.app_id.clone());
        }
        self.renderer = renderer;
        self.sync_hello();
    }

    /// Returns the current monotonic activation revision for `id`.
    pub fn revision(&self, id: &str) -> u64 {
        self.revisions.get(id).copied().unwrap_or(0)
    }

    /// Increments and returns the monotonic activation revision for `id`.
    pub fn record_activation(&mut self, id: &str) -> u64 {
        let rev = self.revisions.entry(id.to_string()).or_insert(0);
        *rev += 1;
        let next = *rev;
        if let Some(node) = self.frame_nodes.get_mut(id) {
            node.revision = Some(next);
        }
        if let Some(val) = self.snapshot_shared.lock().unwrap().nodes.get_mut(id) {
            if let Some(obj) = val.as_object_mut() {
                obj.insert("revision".into(), serde_json::json!(next));
            }
        }
        next
    }

    /// Starts a new UI frame, flushing any post-present replies staged on the
    /// previous frame, and capturing window size, scale factor, and mapped state.
    pub fn begin_frame(&mut self, ctx: &egui::Context) {
        for staged in self.staged_replies.drain(..) {
            let _ = staged.reply.send(Ok(staged.node));
        }
        self.mapped = true;
        self.scale = ctx.pixels_per_point();
        let screen = ctx.screen_rect();
        self.window_size = [screen.width(), screen.height()];
        self.renderer.scale = Some(self.scale);
        self.renderer.window_size = Some([
            self.window_size[0].round() as i64,
            self.window_size[1].round() as i64,
        ]);
        self.sync_hello();
        self.frame_order.clear();
        self.frame_nodes.clear();
        self.mutated_this_frame = false;
    }

    /// Dequeues all pending mutating/custom requests so the caller can process
    /// them with `&mut self` and report each outcome via [`Self::complete_mutation`].
    pub fn take_mutations(&mut self) -> Vec<PendingMutation> {
        let mut out = Vec::new();
        while let Ok(queued) = self.rx.try_recv() {
            out.push(queued);
        }
        out
    }

    /// Reports the outcome of a [`PendingMutation`] obtained from [`Self::take_mutations`].
    pub fn complete_mutation(&mut self, pending: PendingMutation, result: Result<(), String>) {
        match result {
            Ok(()) => {
                self.mutated_this_frame = true;
                self.pending_replies.push(PendingReply {
                    id: pending.req.id,
                    reply: pending.reply,
                });
            }
            Err(err) => {
                let _ = pending.reply.send(Err(err));
            }
        }
    }

    /// Drains all queued mutating/custom protocol requests on the UI thread.
    ///
    /// Succeeded mutations have their replies sent during [`Self::finish_frame`]
    /// so the response reflects freshly rendered bounds, values, and revisions.
    pub fn drain_mutations<F>(&mut self, mut on_mutation: F)
    where
        F: FnMut(&MutationRequest) -> Result<(), String>,
    {
        for queued in self.take_mutations() {
            let res = on_mutation(&queued.req);
            self.complete_mutation(queued, res);
        }
    }

    /// Registers the root window node for the current frame.
    pub fn register_window(&mut self, id: impl Into<String>, title: impl Into<String>) {
        let id = id.into();
        let node = Node::new(id.clone(), "window", title)
            .root()
            .visible(self.mapped)
            .enabled(true)
            .window(self.app_id.clone())
            .bounds([0.0, 0.0, self.window_size[0], self.window_size[1]])
            .occluded(false);
        self.register_node(node);
    }

    /// Registers a widget node from an `egui::Response` and returns a builder
    /// for setting parent, actions, value, range, occlusion, or revision tracking.
    pub fn register_widget(
        &mut self,
        id: impl Into<String>,
        role: impl Into<String>,
        name: impl Into<String>,
        resp: &egui::Response,
    ) -> WidgetEntry<'_> {
        let id = id.into();
        let node = Node::new(id.clone(), role, name)
            .visible(self.mapped)
            .enabled(resp.enabled())
            .focused(resp.has_focus())
            .window(self.app_id.clone())
            .bounds(rect_to_bounds(resp.rect))
            .occluded(false);
        self.register_node(node);
        WidgetEntry { bridge: self, id }
    }

    /// Registers a pre-built [`Node`] directly for the current frame.
    pub fn register_node(&mut self, node: Node) {
        let id = node.id.clone();
        if !self.frame_nodes.contains_key(&id) {
            self.frame_order.push(id.clone());
        }
        self.frame_nodes.insert(id, node);
    }

    /// Commits this frame's registered nodes, replies to pending mutations,
    /// requests repaint if mutated, and lazily binds the opt-in socket if configured.
    pub fn finish_frame(&mut self, ctx: &egui::Context) {
        {
            let mut snap = self.snapshot_shared.lock().unwrap();
            snap.order.clone_from(&self.frame_order);
            snap.nodes.clear();
            for (id, node) in &self.frame_nodes {
                snap.nodes.insert(id.clone(), node.to_value());
            }
        }

        if !self.pending_replies.is_empty() {
            let snap = self.snapshot_shared.lock().unwrap();
            for pending in self.pending_replies.drain(..) {
                self.staged_replies.push(StagedReply {
                    node: snap.get(&pending.id),
                    reply: pending.reply,
                });
            }
        }

        if self.mutated_this_frame || !self.staged_replies.is_empty() {
            ctx.request_repaint();
        }

        if self.auto_from_env && !self.env_checked && self.server.is_none() {
            self.env_checked = true;
            if let Some(cfg) = EnvConfig::from_env() {
                if let Err(err) = self.bind(cfg.socket_path, cfg.token, ctx.clone()) {
                    eprintln!("rig-bridge: failed to bind RIG_VERIFY_SOCKET: {err}");
                }
            }
        }
    }

    fn sync_hello(&self) {
        let mut hello = self.hello_shared.lock().unwrap();
        *hello = HelloInfo::new(self.capabilities.clone(), self.renderer.clone());
    }
}

/// Fluent builder for configuring a widget node registered in the current frame.
pub struct WidgetEntry<'a> {
    bridge: &'a mut EguiBridge,
    id: String,
}

impl<'a> WidgetEntry<'a> {
    fn node_mut(&mut self) -> &mut Node {
        self.bridge
            .frame_nodes
            .get_mut(&self.id)
            .expect("registered node exists")
    }

    pub fn root(mut self) -> Self {
        self.node_mut().parent = Some(None);
        self
    }

    pub fn parent(mut self, parent: impl Into<String>) -> Self {
        self.node_mut().parent = Some(Some(parent.into()));
        self
    }

    pub fn actions<I, S>(mut self, actions: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.node_mut().actions = actions.into_iter().map(Into::into).collect();
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.node_mut().visible = visible;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.node_mut().enabled = enabled;
        self
    }

    pub fn focused(mut self, focused: bool) -> Self {
        self.node_mut().focused = focused;
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.node_mut().selected = selected;
        self
    }

    pub fn value(mut self, value: impl Into<Value>) -> Self {
        self.node_mut().value = Some(value.into());
        self
    }

    pub fn range(mut self, min: i64, max: i64) -> Self {
        self.node_mut().range = Some([min, max]);
        self
    }

    pub fn sensitive(mut self, sensitive: bool) -> Self {
        let node = self.node_mut();
        node.sensitive = sensitive;
        if sensitive {
            node.value = None;
        }
        self
    }

    pub fn occluded(mut self, occluded: bool) -> Self {
        self.node_mut().occluded = Some(occluded);
        self
    }

    /// Exposes the current monotonic activation `revision` on this node.
    pub fn track_revision(mut self) -> Self {
        let rev = self.bridge.revision(&self.id);
        self.node_mut().revision = Some(rev);
        self
    }

    /// Increments the activation `revision` if `activated` is true, and exposes
    /// the resulting `revision` on this node.
    pub fn activate_if(mut self, activated: bool) -> Self {
        let rev = if activated {
            self.bridge.record_activation(&self.id)
        } else {
            self.bridge.revision(&self.id)
        };
        self.node_mut().revision = Some(rev);
        self
    }
}
