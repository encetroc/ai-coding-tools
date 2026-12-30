use crate::ipc::{IpcCommand, IpcServer};
use crate::markdown_view::{self, bold_family};
use crate::model::{self, AppData, FeedbackItem, RepoData, TicketData, VerificationRun};
use crate::report_view::{self, HtmlBlock, ParsedReport};
use crate::state::{PersistedRepoView, PersistedSelection, SessionState};
use eframe::egui::{
    self, Align, Color32, CornerRadius, FontId, Frame, Layout, Margin, RichText, Stroke,
    TextureHandle, Vec2,
};
use eframe::glow::HasContext;
use rig_bridge::core::RendererInfo;
use rig_bridge::desktop_egui::{EguiBridge, MutationRequest};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const BG_DARK: Color32 = Color32::from_rgb(0x11, 0x17, 0x1e);
const BG_PANEL: Color32 = Color32::from_rgb(0x16, 0x1d, 0x26);
const BG_CARD: Color32 = Color32::from_rgb(0x1c, 0x25, 0x30);
const BG_SELECTED: Color32 = Color32::from_rgb(0x22, 0x37, 0x45);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(0x25, 0x32, 0x40);
const GUIDE_LINE: Color32 = Color32::from_rgb(0x23, 0x2f, 0x3c);
const ACCENT: Color32 = Color32::from_rgb(0x4e, 0xd8, 0xb2);
const ACCENT_BLUE: Color32 = Color32::from_rgb(0x6c, 0xc4, 0xf5);
const ACCENT_WARN: Color32 = Color32::from_rgb(0xf4, 0xb8, 0x52);
const ACCENT_ERR: Color32 = Color32::from_rgb(0xe8, 0x62, 0x58);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xe6, 0xed, 0xf3);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x8b, 0x9b, 0xac);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedNode {
    Overview,
    FeedbackFolder,
    FeedbackFile(PathBuf),
    AppRoadmap(String),
    AppInbox(String),
    AppGlossary(String),
    AppTicket { app: String, path: PathBuf },
    AppVerificationRun { app: String, dir: PathBuf },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepFilter {
    All,
    Captures,
    Assertions,
    Failed,
}

impl StepFilter {
    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Captures => "captures",
            Self::Assertions => "assertions",
            Self::Failed => "failed",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "captures" => Self::Captures,
            "assertions" => Self::Assertions,
            "failed" => Self::Failed,
            _ => Self::All,
        }
    }
}

impl SelectedNode {
    fn to_persisted(&self) -> PersistedSelection {
        match self {
            Self::Overview => PersistedSelection::Overview,
            Self::FeedbackFolder => PersistedSelection::FeedbackFolder,
            Self::FeedbackFile(p) => PersistedSelection::FeedbackFile(p.clone()),
            Self::AppRoadmap(s) => PersistedSelection::AppRoadmap(s.clone()),
            Self::AppInbox(s) => PersistedSelection::AppInbox(s.clone()),
            Self::AppGlossary(s) => PersistedSelection::AppGlossary(s.clone()),
            Self::AppTicket { app, path } => PersistedSelection::AppTicket {
                app: app.clone(),
                path: path.clone(),
            },
            Self::AppVerificationRun { app, dir } => PersistedSelection::AppVerificationRun {
                app: app.clone(),
                dir: dir.clone(),
            },
        }
    }

    fn from_persisted(p: &PersistedSelection) -> Self {
        match p {
            PersistedSelection::Overview => Self::Overview,
            PersistedSelection::FeedbackFolder => Self::FeedbackFolder,
            PersistedSelection::FeedbackFile(path) => Self::FeedbackFile(path.clone()),
            PersistedSelection::AppRoadmap(s) => Self::AppRoadmap(s.clone()),
            PersistedSelection::AppInbox(s) => Self::AppInbox(s.clone()),
            PersistedSelection::AppGlossary(s) => Self::AppGlossary(s.clone()),
            PersistedSelection::AppTicket { app, path } => Self::AppTicket {
                app: app.clone(),
                path: path.clone(),
            },
            PersistedSelection::AppVerificationRun { app, dir } => Self::AppVerificationRun {
                app: app.clone(),
                dir: dir.clone(),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ConfirmAction {
    AcceptTicket { app: String, path: PathBuf },
    ReopenTicket { app: String, path: PathBuf },
}

#[derive(Debug, Clone)]
struct RepoViewState {
    selected: SelectedNode,
    /// Tree folder keys currently expanded (all folders start collapsed by default).
    expanded_nodes: HashSet<String>,
    inbox_draft: String,
    show_raw_html: bool,
    step_filter: StepFilter,
    lightbox_step: Option<usize>,
    confirm_action: Option<ConfirmAction>,
}

impl Default for RepoViewState {
    fn default() -> Self {
        Self {
            selected: SelectedNode::Overview,
            expanded_nodes: HashSet::new(),
            inbox_draft: String::new(),
            show_raw_html: false,
            step_filter: StepFilter::All,
            lightbox_step: None,
            confirm_action: None,
        }
    }
}

impl RepoViewState {
    /// Returns whether a tree folder key is currently expanded (collapsed by default).
    fn is_expanded(&self, key: &str, _default_expanded: bool) -> bool {
        self.expanded_nodes.contains(key)
    }

    fn toggle_node(&mut self, key: &str) {
        if !self.expanded_nodes.remove(key) {
            self.expanded_nodes.insert(key.to_string());
        }
    }

    fn set_expanded(&mut self, key: &str, _default_expanded: bool, want_expanded: bool) {
        if want_expanded {
            self.expanded_nodes.insert(key.to_string());
        } else {
            self.expanded_nodes.remove(key);
        }
    }

    fn to_persisted(&self) -> PersistedRepoView {
        let mut expanded_nodes: Vec<String> = self.expanded_nodes.iter().cloned().collect();
        expanded_nodes.sort();
        PersistedRepoView {
            selected: self.selected.to_persisted(),
            expanded_nodes,
            show_raw_html: self.show_raw_html,
            step_filter: self.step_filter.as_str().to_string(),
        }
    }

    fn from_persisted(p: &PersistedRepoView) -> Self {
        Self {
            selected: SelectedNode::from_persisted(&p.selected),
            expanded_nodes: p.expanded_nodes.iter().cloned().collect(),
            inbox_draft: String::new(),
            show_raw_html: p.show_raw_html,
            step_filter: StepFilter::from_str(&p.step_filter),
            lightbox_step: None,
            confirm_action: None,
        }
    }
}

struct CachedReport {
    run_dir: PathBuf,
    parsed: ParsedReport,
    textures: HashMap<usize, TextureHandle>,
}

pub struct StudioApp {
    state_dir: PathBuf,
    socket_path: PathBuf,
    session: SessionState,
    repos: HashMap<PathBuf, RepoData>,
    views: HashMap<PathBuf, RepoViewState>,
    ipc_rx: Receiver<IpcCommand>,
    _ipc_server: Option<IpcServer>,
    last_poll: Instant,
    status_banner: Option<String>,
    cached_report: Option<CachedReport>,
    bridge: EguiBridge,
}

impl StudioApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_repo: Option<PathBuf>,
        socket_path: PathBuf,
        state_dir: PathBuf,
    ) -> Self {
        markdown_view::install_fonts(&cc.egui_ctx);

        let renderer = if let Some(gl) = &cc.gl {
            let name = unsafe { gl.get_parameter_string(eframe::glow::RENDERER) };
            let class = RendererInfo::classify_renderer(&name);
            RendererInfo::new(name, "opengl", class)
        } else {
            RendererInfo::new("unknown", "opengl", "unknown")
        };

        let capabilities = ["inspect", "get", "invoke", "set", "text", "select"];
        let bridge = EguiBridge::new("rig.rig-studio", capabilities, renderer);

        let mut session = SessionState::load(&state_dir);
        if let Some(repo) = initial_repo {
            session.open_repo(&repo);
            let _ = session.save(&state_dir);
        }

        let (ipc_tx, ipc_rx) = mpsc::channel();
        let ctx_clone = cc.egui_ctx.clone();
        let ipc_server = match IpcServer::bind(&socket_path, move |cmd| {
            let _ = ipc_tx.send(cmd);
            ctx_clone.request_repaint();
        }) {
            Ok(srv) => Some(srv),
            Err(err) => {
                eprintln!(
                    "rig-studio: warning: could not bind single-instance socket {}: {err}",
                    socket_path.display()
                );
                None
            }
        };

        let mut restored_views = HashMap::new();
        for (repo_path, persisted) in &session.repo_views {
            restored_views.insert(repo_path.clone(), RepoViewState::from_persisted(persisted));
        }

        let mut app = Self {
            state_dir,
            socket_path,
            session,
            repos: HashMap::new(),
            views: restored_views,
            ipc_rx,
            _ipc_server: ipc_server,
            last_poll: Instant::now(),
            status_banner: None,
            cached_report: None,
            bridge,
        };

        let open_list = app.session.open_repos.clone();
        for path in open_list {
            app.load_or_refresh_repo(&path);
        }
        app
    }

    fn load_or_refresh_repo(&mut self, root: &Path) {
        match model::load_repo(root) {
            Ok(data) => {
                let canonical = data.root.clone();
                self.views.entry(canonical.clone()).or_default();
                self.repos.insert(canonical, data);
            }
            Err(err) => {
                self.status_banner = Some(format!("Failed to load {}: {err}", root.display()));
            }
        }
    }

    fn open_repo_tab(&mut self, path: &Path, ctx: Option<&egui::Context>) {
        let resolved = model::resolve_repo_root(path).unwrap_or_else(|| path.to_path_buf());
        self.session.open_repo(&resolved);
        let _ = self.session.save(&self.state_dir);
        self.load_or_refresh_repo(&resolved);
        self.status_banner = Some(format!("Opened repo {}", resolved.display()));
        if let Some(ctx) = ctx {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.request_repaint();
        }
    }

    fn close_repo_tab(&mut self, path: &Path) {
        self.session.close_repo(path);
        let _ = self.session.save(&self.state_dir);
        self.repos.remove(path);
        self.views.remove(path);
    }

    fn poll_filesystem_changes(&mut self) {
        if self.last_poll.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.last_poll = Instant::now();
        let roots: Vec<PathBuf> = self.session.open_repos.clone();
        for root in roots {
            let new_fp = model::compute_repo_fingerprint(&root);
            let changed = self
                .repos
                .get(&root)
                .map(|r| r.fingerprint != new_fp)
                .unwrap_or(true);
            if changed {
                self.load_or_refresh_repo(&root);
                if self
                    .cached_report
                    .as_ref()
                    .is_some_and(|c| c.run_dir.starts_with(&root))
                {
                    self.cached_report = None;
                }
            }
        }
    }

    fn active_repo_path(&self) -> Option<PathBuf> {
        self.session.active_repo.clone()
    }

    fn handle_mutation(&mut self, req: &MutationRequest) -> Result<Option<String>, String> {
        let id = req.id.as_str();
        match req.op.as_str() {
            "text" | "set" if id == "inbox.input" => {
                let text = req
                    .value
                    .as_str()
                    .ok_or_else(|| "expected string value for inbox.input".to_string())?;
                if let Some(active) = self.active_repo_path() {
                    let view = self.views.entry(active).or_default();
                    view.inbox_draft = text.to_string();
                    return Ok(Some(id.to_string()));
                }
                return Err("no active repo".into());
            }
            "invoke" => {}
            other => return Err(format!("unsupported operation `{other}` on `{id}`")),
        }

        if let Some(idx_str) = id.strip_prefix("repo.tab.") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if let Some(path) = self.session.open_repos.get(idx).cloned() {
                    self.session.active_repo = Some(path);
                    let _ = self.session.save(&self.state_dir);
                    return Ok(Some(id.to_string()));
                }
            }
            return Err(format!("unknown repo tab `{id}`"));
        }
        if let Some(idx_str) = id.strip_prefix("repo.close.") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if let Some(path) = self.session.open_repos.get(idx).cloned() {
                    self.close_repo_tab(&path);
                    return Ok(Some(id.to_string()));
                }
            }
            return Err(format!("unknown repo close `{id}`"));
        }
        if let Some(idx_str) = id.strip_prefix("recent.open.") {
            if let Ok(idx) = idx_str.parse::<usize>() {
                if let Some(path) = self.session.recent_repos.get(idx).cloned() {
                    self.open_repo_tab(&path, None);
                    return Ok(Some(id.to_string()));
                }
            }
            return Err(format!("unknown recent repo `{id}`"));
        }

        let Some(active) = self.active_repo_path() else {
            return Err("no active repo".into());
        };

        if id == "nav.overview" {
            self.views.entry(active).or_default().selected = SelectedNode::Overview;
            return Ok(Some(id.to_string()));
        }
        if id == "nav.feedback" {
            let v = self.views.entry(active).or_default();
            v.toggle_node("feedback");
            v.selected = SelectedNode::FeedbackFolder;
            return Ok(Some(id.to_string()));
        }
        if id == "nav.feedback.archive" {
            self.views
                .entry(active)
                .or_default()
                .toggle_node("feedback.archive");
            return Ok(Some(id.to_string()));
        }

        if let Some(rest) = id.strip_prefix("nav.app.") {
            if let Some(slug) = rest.strip_suffix(".roadmap") {
                self.select_app_leaf(&active, slug, SelectedNode::AppRoadmap(slug.into()))?;
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".inbox") {
                self.select_app_leaf(&active, slug, SelectedNode::AppInbox(slug.into()))?;
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".glossary") {
                self.select_app_leaf(&active, slug, SelectedNode::AppGlossary(slug.into()))?;
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".issues") {
                self.views
                    .entry(active)
                    .or_default()
                    .toggle_node(&format!("app.{slug}.issues"));
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".issues.verify") {
                self.views
                    .entry(active)
                    .or_default()
                    .toggle_node(&format!("app.{slug}.issues.verify"));
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".issues.ready") {
                self.views
                    .entry(active)
                    .or_default()
                    .toggle_node(&format!("app.{slug}.issues.ready"));
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".issues.archive") {
                self.views
                    .entry(active)
                    .or_default()
                    .toggle_node(&format!("app.{slug}.issues.archive"));
                return Ok(Some(id.to_string()));
            }
            if let Some(slug) = rest.strip_suffix(".verification") {
                self.views
                    .entry(active)
                    .or_default()
                    .toggle_node(&format!("app.{slug}.verification"));
                return Ok(Some(id.to_string()));
            }
            if let Some((slug, ticket_stem)) = rest.split_once(".ver.") {
                self.views
                    .entry(active)
                    .or_default()
                    .toggle_node(&format!("app.{slug}.ver.{ticket_stem}"));
                return Ok(Some(id.to_string()));
            }
            // App root folder toggle
            self.views
                .entry(active)
                .or_default()
                .toggle_node(&format!("app.{rest}"));
            return Ok(Some(id.to_string()));
        }

        if let Some(stem) = id.strip_prefix("ticket.item.") {
            let found = self.find_ticket_by_stem(&active, stem);
            if let Some((app_slug, path)) = found {
                let v = self.views.entry(active).or_default();
                v.selected = SelectedNode::AppTicket {
                    app: app_slug,
                    path,
                };
                v.confirm_action = None;
                return Ok(Some(id.to_string()));
            }
            return Err(format!("ticket `{stem}` not found"));
        }

        if let Some(idx_str) = id.strip_prefix("ticket.checklist.") {
            let idx = idx_str
                .parse::<usize>()
                .map_err(|_| format!("invalid checklist index `{idx_str}`"))?;
            let ticket_path = self
                .selected_ticket_path(&active)
                .ok_or_else(|| "no ticket selected".to_string())?;
            model::toggle_manual_checklist_item(&ticket_path, idx).map_err(|e| e.to_string())?;
            self.load_or_refresh_repo(&active);
            self.status_banner = Some(format!("Toggled manual checklist item #{}", idx + 1));
            return Ok(Some(id.to_string()));
        }

        if id == "ticket.accept" {
            let (app, path) = self
                .selected_ticket_info(&active)
                .ok_or_else(|| "no ticket selected".to_string())?;
            self.views.entry(active).or_default().confirm_action =
                Some(ConfirmAction::AcceptTicket { app, path });
            return Ok(Some(id.to_string()));
        }
        if id == "ticket.accept_confirm" {
            let (app, target) = match self
                .views
                .get(&active)
                .and_then(|v| v.confirm_action.clone())
            {
                Some(ConfirmAction::AcceptTicket { app, path }) => (app, path),
                _ => return Err("no pending accept confirmation".into()),
            };
            let dest = model::accept_ticket(&target).map_err(|e| e.to_string())?;
            let view = self.views.entry(active.clone()).or_default();
            view.confirm_action = None;
            view.selected = SelectedNode::AppTicket {
                app: app.clone(),
                path: dest.clone(),
            };
            view.set_expanded(&format!("app.{app}.issues.archive"), false, true);
            self.load_or_refresh_repo(&active);
            self.status_banner = Some(format!("Accepted & archived ticket to {}", dest.display()));
            return Ok(Some(id.to_string()));
        }
        if id == "ticket.accept_cancel" || id == "ticket.reopen_cancel" {
            self.views.entry(active).or_default().confirm_action = None;
            return Ok(Some(id.to_string()));
        }

        if id == "ticket.reopen" {
            let (app, path) = self
                .selected_ticket_info(&active)
                .ok_or_else(|| "no ticket selected".to_string())?;
            self.views.entry(active).or_default().confirm_action =
                Some(ConfirmAction::ReopenTicket { app, path });
            return Ok(Some(id.to_string()));
        }
        if id == "ticket.reopen_confirm" {
            let (app, target) = match self
                .views
                .get(&active)
                .and_then(|v| v.confirm_action.clone())
            {
                Some(ConfirmAction::ReopenTicket { app, path }) => (app, path),
                _ => return Err("no pending reopen confirmation".into()),
            };
            let dest = model::reopen_ticket(&target).map_err(|e| e.to_string())?;
            let view = self.views.entry(active.clone()).or_default();
            view.confirm_action = None;
            view.selected = SelectedNode::AppTicket {
                app: app.clone(),
                path: dest.clone(),
            };
            view.set_expanded(&format!("app.{app}.issues.ready"), true, true);
            self.load_or_refresh_repo(&active);
            self.status_banner = Some(format!("Reopened ticket to {}", dest.display()));
            return Ok(Some(id.to_string()));
        }

        if id == "inbox.add" {
            let draft = self
                .views
                .get(&active)
                .map(|v| v.inbox_draft.clone())
                .unwrap_or_default();
            let app_slug = match self.views.get(&active).map(|v| &v.selected) {
                Some(SelectedNode::AppInbox(s)) => s.clone(),
                _ => return Err("no app inbox selected".into()),
            };
            let inbox_path = self
                .repos
                .get(&active)
                .and_then(|r| r.apps.iter().find(|a| a.slug == app_slug))
                .map(|a| a.inbox_path.clone())
                .ok_or_else(|| "app not found".to_string())?;
            model::append_inbox_item(&inbox_path, &draft).map_err(|e| e.to_string())?;
            if let Some(v) = self.views.get_mut(&active) {
                v.inbox_draft.clear();
            }
            self.load_or_refresh_repo(&active);
            self.status_banner = Some("Added item to inbox.md".into());
            return Ok(Some(id.to_string()));
        }

        if let Some(run_key) = id.strip_prefix("verification.run.") {
            if let Some((app, dir)) = self.find_verification_run(&active, run_key) {
                let v = self.views.entry(active).or_default();
                v.selected = SelectedNode::AppVerificationRun { app, dir };
                v.lightbox_step = None;
                return Ok(Some(id.to_string()));
            }
            return Err(format!("verification run `{run_key}` not found"));
        }

        if id == "verification.toggle_raw" {
            let view = self.views.entry(active).or_default();
            view.show_raw_html = !view.show_raw_html;
            return Ok(Some(id.to_string()));
        }
        if let Some(filter_name) = id.strip_prefix("verification.filter.") {
            let f = match filter_name {
                "all" => StepFilter::All,
                "captures" => StepFilter::Captures,
                "assertions" => StepFilter::Assertions,
                "failed" => StepFilter::Failed,
                _ => return Err(format!("unknown filter `{filter_name}`")),
            };
            self.views.entry(active).or_default().step_filter = f;
            return Ok(Some(id.to_string()));
        }
        if id == "verification.open_browser" {
            if let Some(report_path) = self.selected_report_html(&active) {
                match model::open_in_browser(&report_path) {
                    Ok(msg) => self.status_banner = Some(msg),
                    Err(err) => self.status_banner = Some(format!("Browser launch failed: {err}")),
                }
                return Ok(Some(id.to_string()));
            }
            return Err("no report.html selected".into());
        }

        if id == "doc.open_editor" {
            if let Some(doc_path) = self.current_document_path(&active) {
                match model::open_in_editor(&doc_path) {
                    Ok(msg) => self.status_banner = Some(msg),
                    Err(err) => self.status_banner = Some(format!("Editor launch failed: {err}")),
                }
                return Ok(Some(id.to_string()));
            }
            return Err("no active document".into());
        }

        if let Some(idx_str) = id.strip_prefix("feedback.item.") {
            let idx = idx_str
                .parse::<usize>()
                .map_err(|_| format!("invalid feedback index `{idx_str}`"))?;
            let path = self
                .repos
                .get(&active)
                .and_then(|r| {
                    r.feedback
                        .iter()
                        .chain(r.archived_feedback.iter())
                        .nth(idx)
                        .map(|f| f.path.clone())
                })
                .ok_or_else(|| format!("feedback item {idx} not found"))?;
            self.views.entry(active).or_default().selected = SelectedNode::FeedbackFile(path);
            return Ok(Some(id.to_string()));
        }

        if id == "feedback.archive" {
            let path = match self.views.get(&active).map(|v| &v.selected) {
                Some(SelectedNode::FeedbackFile(p)) => p.clone(),
                _ => return Err("no feedback item selected".into()),
            };
            let dest = model::archive_feedback_item(&path).map_err(|e| e.to_string())?;
            let v = self.views.entry(active.clone()).or_default();
            v.selected = SelectedNode::FeedbackFile(dest.clone());
            v.set_expanded("feedback.archive", false, true);
            self.load_or_refresh_repo(&active);
            self.status_banner = Some(format!("Archived feedback to {}", dest.display()));
            return Ok(Some(id.to_string()));
        }

        Err(format!("unsupported target `{id}`"))
    }

    fn select_app_leaf(
        &mut self,
        active: &Path,
        slug: &str,
        node: SelectedNode,
    ) -> Result<(), String> {
        let exists = self
            .repos
            .get(active)
            .map(|r| r.apps.iter().any(|a| a.slug == slug))
            .unwrap_or(false);
        if !exists {
            return Err(format!("unknown app `{slug}`"));
        }
        let v = self.views.entry(active.to_path_buf()).or_default();
        v.selected = node;
        v.confirm_action = None;
        Ok(())
    }

    fn find_ticket_by_stem(&self, repo_root: &Path, stem: &str) -> Option<(String, PathBuf)> {
        let repo = self.repos.get(repo_root)?;
        for app in &repo.apps {
            if let Some(t) = app
                .active_tickets
                .iter()
                .chain(app.archived_tickets.iter())
                .find(|t| t.file_stem == stem || t.id == stem)
            {
                return Some((app.slug.clone(), t.path.clone()));
            }
        }
        None
    }

    fn find_verification_run(&self, repo_root: &Path, key: &str) -> Option<(String, PathBuf)> {
        let repo = self.repos.get(repo_root)?;
        // Support both `verification.run.<app>.<ticket>.<run_id>` and flat index
        if let Ok(flat_idx) = key.parse::<usize>() {
            let mut cursor = 0usize;
            for app in &repo.apps {
                for run in &app.verification_runs {
                    if cursor == flat_idx {
                        return Some((app.slug.clone(), run.dir.clone()));
                    }
                    cursor += 1;
                }
            }
        }
        for app in &repo.apps {
            for run in &app.verification_runs {
                let id_key = format!("{}.{}.{}", app.slug, run.ticket_stem, run.run_id);
                if id_key == key || run.run_id == key {
                    return Some((app.slug.clone(), run.dir.clone()));
                }
            }
        }
        None
    }

    fn selected_ticket_info(&self, repo_root: &Path) -> Option<(String, PathBuf)> {
        match self.views.get(repo_root).map(|v| &v.selected) {
            Some(SelectedNode::AppTicket { app, path }) => Some((app.clone(), path.clone())),
            _ => None,
        }
    }

    fn selected_ticket_path(&self, repo_root: &Path) -> Option<PathBuf> {
        self.selected_ticket_info(repo_root).map(|(_, p)| p)
    }

    fn selected_report_html(&self, repo_root: &Path) -> Option<PathBuf> {
        let repo = self.repos.get(repo_root)?;
        let SelectedNode::AppVerificationRun { app, dir } = &self.views.get(repo_root)?.selected
        else {
            return None;
        };
        let app_data = repo.apps.iter().find(|a| &a.slug == app)?;
        let run = app_data.verification_runs.iter().find(|r| &r.dir == dir)?;
        run.report_html.clone()
    }

    fn current_document_path(&self, repo_root: &Path) -> Option<PathBuf> {
        let repo = self.repos.get(repo_root)?;
        let view = self.views.get(repo_root)?;
        match &view.selected {
            SelectedNode::Overview => Some(repo.glossary_map_path.clone()),
            SelectedNode::FeedbackFolder => repo.feedback.first().map(|f| f.path.clone()),
            SelectedNode::FeedbackFile(p) => Some(p.clone()),
            SelectedNode::AppRoadmap(slug) => repo
                .apps
                .iter()
                .find(|a| &a.slug == slug)
                .map(|a| a.roadmap_path.clone()),
            SelectedNode::AppInbox(slug) => repo
                .apps
                .iter()
                .find(|a| &a.slug == slug)
                .map(|a| a.inbox_path.clone()),
            SelectedNode::AppGlossary(slug) => repo
                .apps
                .iter()
                .find(|a| &a.slug == slug)
                .map(|a| a.glossary_path.clone()),
            SelectedNode::AppTicket { path, .. } => Some(path.clone()),
            SelectedNode::AppVerificationRun { .. } => self.selected_report_html(repo_root),
        }
    }

    fn ensure_report_cached(&mut self, ctx: &egui::Context, run: &VerificationRun) {
        let needs_load = self
            .cached_report
            .as_ref()
            .map(|c| c.run_dir != run.dir)
            .unwrap_or(true);
        if !needs_load {
            return;
        }
        let parsed =
            report_view::parse_report(run.report_html.as_deref(), run.results_json.as_deref());
        let mut textures = HashMap::new();
        for (idx, step) in parsed.steps.iter().enumerate() {
            if let Some((ref name, ref bytes)) = step.image_png_bytes {
                if let Ok(img) = image::load_from_memory(bytes) {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    let tex = ctx.load_texture(
                        format!("report-img-{}-{idx}-{name}", run.run_id),
                        color_img,
                        egui::TextureOptions::LINEAR,
                    );
                    textures.insert(idx, tex);
                }
            }
        }
        self.cached_report = Some(CachedReport {
            run_dir: run.dir.clone(),
            parsed,
            textures,
        });
    }
}

impl eframe::App for StudioApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut incoming = Vec::new();
        while let Ok(cmd) = self.ipc_rx.try_recv() {
            incoming.push(cmd);
        }
        for cmd in incoming {
            match cmd {
                IpcCommand::OpenRepo(path) => self.open_repo_tab(&path, Some(ctx)),
                IpcCommand::Focus => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            }
        }

        self.poll_filesystem_changes();
        ctx.request_repaint_after(Duration::from_millis(500));

        self.bridge.begin_frame(ctx);
        for pending in self.bridge.take_mutations() {
            match self.handle_mutation(pending.request()) {
                Ok(activated) => {
                    if let Some(id) = activated {
                        self.bridge.record_activation(&id);
                    }
                    self.bridge.complete_mutation(pending, Ok(()));
                }
                Err(err) => self.bridge.complete_mutation(pending, Err(err)),
            }
        }

        self.bridge.register_window("main", "Rig Studio");

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG_DARK;
        visuals.window_fill = BG_PANEL;
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
        ctx.set_visuals(visuals);

        let mut style = (*ctx.style()).clone();
        style.text_styles.insert(
            egui::TextStyle::Body,
            FontId::new(14.5, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Button,
            FontId::new(14.0, egui::FontFamily::Proportional),
        );
        style.text_styles.insert(
            egui::TextStyle::Monospace,
            FontId::new(13.5, egui::FontFamily::Monospace),
        );
        style.text_styles.insert(
            egui::TextStyle::Small,
            FontId::new(12.5, egui::FontFamily::Proportional),
        );
        ctx.set_style(style);

        self.render_top_repo_tabs(ctx);
        self.render_bottom_status_bar(ctx);

        let Some(active_path) = self.active_repo_path() else {
            self.render_empty_picker(ctx);
            self.bridge.finish_frame(ctx);
            return;
        };
        let Some(repo) = self.repos.get(&active_path).cloned() else {
            self.render_empty_picker(ctx);
            self.bridge.finish_frame(ctx);
            return;
        };

        self.render_zed_sidebar(ctx, &active_path, &repo);
        self.render_central_workspace(ctx, &active_path, &repo);

        self.sync_persisted_views();
        self.bridge.finish_frame(ctx);
    }
}

impl StudioApp {
    fn sync_persisted_views(&mut self) {
        let mut next: BTreeMap<PathBuf, PersistedRepoView> = BTreeMap::new();
        for repo_path in &self.session.open_repos {
            if let Some(view) = self.views.get(repo_path) {
                next.insert(repo_path.clone(), view.to_persisted());
            }
        }
        if next != self.session.repo_views {
            self.session.repo_views = next;
            let _ = self.session.save(&self.state_dir);
        }
    }
    fn render_top_repo_tabs(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("repo_tabs")
            .frame(
                Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(12, 7)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("RIG STUDIO")
                            .color(ACCENT)
                            .font(FontId::new(13.0, bold_family())),
                    );
                    ui.separator();

                    let open_repos = self.session.open_repos.clone();
                    let active_repo = self.session.active_repo.clone();
                    let mut switch_to = None;
                    let mut close_target = None;

                    for (idx, repo_path) in open_repos.iter().enumerate() {
                        let is_active = active_repo.as_deref() == Some(repo_path.as_path());
                        let repo_name = self
                            .repos
                            .get(repo_path)
                            .map(|r| r.name.clone())
                            .unwrap_or_else(|| {
                                repo_path
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("repo")
                                    .to_string()
                            });
                        let fill = if is_active { BG_SELECTED } else { BG_CARD };
                        let text_color = if is_active { ACCENT } else { TEXT_PRIMARY };
                        let tab_resp = ui.add(
                            egui::Button::new(
                                RichText::new(&repo_name)
                                    .color(text_color)
                                    .font(FontId::new(12.5, bold_family())),
                            )
                            .fill(fill)
                            .corner_radius(CornerRadius::same(5)),
                        );
                        let mut tab_activated = false;
                        if tab_resp.clicked() {
                            switch_to = Some(repo_path.clone());
                            tab_activated = true;
                        }
                        self.bridge
                            .register_widget(
                                format!("repo.tab.{idx}"),
                                "tab",
                                repo_name.clone(),
                                &tab_resp,
                            )
                            .parent("main")
                            .selected(is_active)
                            .value(repo_path.to_string_lossy().to_string())
                            .actions(["click", "invoke"])
                            .activate_if(tab_activated);

                        let close_resp = ui.add(
                            egui::Button::new(RichText::new("×").color(TEXT_MUTED))
                                .fill(Color32::TRANSPARENT),
                        );
                        let mut close_activated = false;
                        if close_resp.clicked() {
                            close_target = Some(repo_path.clone());
                            close_activated = true;
                        }
                        self.bridge
                            .register_widget(
                                format!("repo.close.{idx}"),
                                "button",
                                format!("Close {repo_name}"),
                                &close_resp,
                            )
                            .parent("main")
                            .actions(["click", "invoke"])
                            .activate_if(close_activated);
                    }

                    if let Some(p) = switch_to {
                        self.session.active_repo = Some(p);
                        let _ = self.session.save(&self.state_dir);
                    }
                    if let Some(p) = close_target {
                        self.close_repo_tab(&p);
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let count_label = ui.label(
                            RichText::new(format!("{} open", self.session.open_repos.len()))
                                .color(TEXT_MUTED)
                                .size(11.5),
                        );
                        self.bridge
                            .register_widget("repo.count", "label", "Open repo count", &count_label)
                            .parent("main")
                            .value(self.session.open_repos.len() as i64);
                    });
                });
            });
    }

    fn render_bottom_status_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let msg = self
                        .status_banner
                        .as_deref()
                        .unwrap_or("Ready · Local files on disk are the single source of truth");
                    let status_resp = ui.label(RichText::new(msg).color(TEXT_MUTED).size(11.5));
                    self.bridge
                        .register_widget("status.message", "label", "Status", &status_resp)
                        .parent("main")
                        .value(msg.to_string());

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("socket: {}", self.socket_path.display()))
                                .color(Color32::from_rgb(0x5c, 0x6b, 0x7b))
                                .size(10.5),
                        );
                    });
                });
            });
    }

    /// Zed-inspired collapsible Project Panel sidebar tree per repo:
    /// - REPO: `GLOSSARY-MAP.md`, `_feedback/` -> files + `archive/`
    /// - APPS: `<app>/` -> `roadmap.md`, `inbox.md`, `issues/` -> (`verify/`, `ready/`, `archive/`) -> tickets,
    ///   `verification/` -> `<ticket-folder>/` -> runs, `GLOSSARY.md`
    fn render_zed_sidebar(&mut self, ctx: &egui::Context, active_path: &Path, repo: &RepoData) {
        egui::SidePanel::left("repo_sidebar")
            .resizable(true)
            .default_width(290.0)
            .min_width(220.0)
            .max_width(440.0)
            .frame(
                Frame::NONE
                    .fill(BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                    .inner_margin(Margin::same(10)),
            )
            .show(ctx, |ui| {
                let active_lbl = ui.label(
                    RichText::new(&repo.name)
                        .color(Color32::WHITE)
                        .font(FontId::new(15.5, bold_family())),
                );
                self.bridge
                    .register_widget("repo.active", "label", "Active repo", &active_lbl)
                    .parent("main")
                    .value(repo.root.to_string_lossy().to_string());

                ui.add(
                    egui::Label::new(
                        RichText::new(repo.root.to_string_lossy())
                            .color(TEXT_MUTED)
                            .size(10.5),
                    )
                    .truncate(),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                egui::ScrollArea::vertical()
                    .id_salt("zed_sidebar_tree")
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 1.5;

                        let view_snap = self
                            .views
                            .entry(active_path.to_path_buf())
                            .or_default()
                            .clone();

                        // ---- REPO SECTION ----
                        ui.label(
                            RichText::new("REPO")
                                .color(TEXT_MUTED)
                                .font(FontId::new(10.0, bold_family())),
                        );

                        let ov_sel = view_snap.selected == SelectedNode::Overview;
                        let ov_resp =
                            zed_tree_row(ui, 0, None, "GLOSSARY-MAP.md", None, ov_sel, false);
                        let mut ov_act = false;
                        if ov_resp.clicked() {
                            self.views
                                .entry(active_path.to_path_buf())
                                .or_default()
                                .selected = SelectedNode::Overview;
                            ov_act = true;
                        }
                        self.bridge
                            .register_widget("nav.overview", "button", "Overview", &ov_resp)
                            .parent("main")
                            .selected(ov_sel)
                            .actions(["click", "invoke"])
                            .activate_if(ov_act);

                        // Collapsible _feedback/ folder
                        let fb_expanded =
                            view_snap.is_expanded("feedback", !repo.feedback.is_empty());
                        let fb_badge = if !repo.feedback.is_empty() {
                            Some((format!("{}", repo.feedback.len()), ACCENT_WARN))
                        } else {
                            None
                        };
                        let fb_sel = view_snap.selected == SelectedNode::FeedbackFolder;
                        let fb_resp = zed_tree_row(
                            ui,
                            0,
                            Some(fb_expanded),
                            "_feedback",
                            fb_badge.as_ref().map(|(s, c)| (s.as_str(), *c)),
                            fb_sel,
                            true,
                        );
                        let mut fb_act = false;
                        if fb_resp.clicked() {
                            let v = self.views.entry(active_path.to_path_buf()).or_default();
                            v.toggle_node("feedback");
                            v.selected = SelectedNode::FeedbackFolder;
                            fb_act = true;
                        }
                        self.bridge
                            .register_widget("nav.feedback", "button", "Feedback", &fb_resp)
                            .parent("main")
                            .selected(fb_sel)
                            .value(repo.feedback.len() as i64)
                            .actions(["click", "invoke"])
                            .activate_if(fb_act);

                        if fb_expanded {
                            for (idx, item) in repo.feedback.iter().enumerate() {
                                let is_sel = view_snap.selected
                                    == SelectedNode::FeedbackFile(item.path.clone());
                                let r =
                                    zed_tree_row(ui, 1, None, &item.file_name, None, is_sel, false);
                                let mut act = false;
                                if r.clicked() {
                                    self.views
                                        .entry(active_path.to_path_buf())
                                        .or_default()
                                        .selected = SelectedNode::FeedbackFile(item.path.clone());
                                    act = true;
                                }
                                self.bridge
                                    .register_widget(
                                        format!("feedback.item.{idx}"),
                                        "button",
                                        item.file_name.clone(),
                                        &r,
                                    )
                                    .parent("main")
                                    .selected(is_sel)
                                    .actions(["click", "invoke"])
                                    .activate_if(act);
                            }

                            if !repo.archived_feedback.is_empty() {
                                let arch_exp = view_snap.is_expanded("feedback.archive", false);
                                let arch_badge =
                                    (format!("{}", repo.archived_feedback.len()), TEXT_MUTED);
                                let ar = zed_tree_row(
                                    ui,
                                    1,
                                    Some(arch_exp),
                                    "archive",
                                    Some((arch_badge.0.as_str(), arch_badge.1)),
                                    false,
                                    true,
                                );
                                let mut ar_act = false;
                                if ar.clicked() {
                                    self.views
                                        .entry(active_path.to_path_buf())
                                        .or_default()
                                        .toggle_node("feedback.archive");
                                    ar_act = true;
                                }
                                self.bridge
                                    .register_widget(
                                        "nav.feedback.archive",
                                        "button",
                                        "Archived feedback",
                                        &ar,
                                    )
                                    .parent("main")
                                    .actions(["click", "invoke"])
                                    .activate_if(ar_act);

                                if arch_exp {
                                    let base = repo.feedback.len();
                                    for (i, item) in repo.archived_feedback.iter().enumerate() {
                                        let is_sel = view_snap.selected
                                            == SelectedNode::FeedbackFile(item.path.clone());
                                        let r = zed_tree_row(
                                            ui,
                                            2,
                                            None,
                                            &item.file_name,
                                            None,
                                            is_sel,
                                            false,
                                        );
                                        let mut act = false;
                                        if r.clicked() {
                                            self.views
                                                .entry(active_path.to_path_buf())
                                                .or_default()
                                                .selected =
                                                SelectedNode::FeedbackFile(item.path.clone());
                                            act = true;
                                        }
                                        self.bridge
                                            .register_widget(
                                                format!("feedback.item.{}", base + i),
                                                "button",
                                                item.file_name.clone(),
                                                &r,
                                            )
                                            .parent("main")
                                            .selected(is_sel)
                                            .actions(["click", "invoke"])
                                            .activate_if(act);
                                    }
                                }
                            }
                        }

                        // ---- APPS SECTION ----
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("APPS")
                                .color(TEXT_MUTED)
                                .font(FontId::new(10.0, bold_family())),
                        );

                        let mut flat_run_idx: usize = 0;

                        for app in &repo.apps {
                            let app_key = format!("app.{}", app.slug);
                            let app_exp = view_snap.is_expanded(&app_key, true);
                            let vcount = app.verify_count();
                            let app_badge = if vcount > 0 {
                                Some((format!("{vcount} verify"), ACCENT_WARN))
                            } else {
                                None
                            };
                            let app_resp = zed_tree_row(
                                ui,
                                0,
                                Some(app_exp),
                                &app.slug,
                                app_badge.as_ref().map(|(s, c)| (s.as_str(), *c)),
                                false,
                                true,
                            );
                            let mut app_act = false;
                            if app_resp.clicked() {
                                self.views
                                    .entry(active_path.to_path_buf())
                                    .or_default()
                                    .toggle_node(&app_key);
                                app_act = true;
                            }
                            self.bridge
                                .register_widget(
                                    format!("nav.app.{}", app.slug),
                                    "button",
                                    app.slug.clone(),
                                    &app_resp,
                                )
                                .parent("main")
                                .value(vcount as i64)
                                .actions(["click", "invoke"])
                                .activate_if(app_act);

                            if !app_exp {
                                flat_run_idx += app.verification_runs.len();
                                continue;
                            }

                            // roadmap.md
                            let rm_sel =
                                view_snap.selected == SelectedNode::AppRoadmap(app.slug.clone());
                            let rm_resp =
                                zed_tree_row(ui, 1, None, "roadmap.md", None, rm_sel, false);
                            let mut rm_act = false;
                            if rm_resp.clicked() {
                                let v = self.views.entry(active_path.to_path_buf()).or_default();
                                v.selected = SelectedNode::AppRoadmap(app.slug.clone());
                                v.confirm_action = None;
                                rm_act = true;
                            }
                            self.bridge
                                .register_widget(
                                    format!("nav.app.{}.roadmap", app.slug),
                                    "button",
                                    format!("{} roadmap.md", app.slug),
                                    &rm_resp,
                                )
                                .parent("main")
                                .selected(rm_sel)
                                .actions(["click", "invoke"])
                                .activate_if(rm_act);

                            // inbox.md
                            let in_sel =
                                view_snap.selected == SelectedNode::AppInbox(app.slug.clone());
                            let in_resp =
                                zed_tree_row(ui, 1, None, "inbox.md", None, in_sel, false);
                            let mut in_act = false;
                            if in_resp.clicked() {
                                let v = self.views.entry(active_path.to_path_buf()).or_default();
                                v.selected = SelectedNode::AppInbox(app.slug.clone());
                                v.confirm_action = None;
                                in_act = true;
                            }
                            self.bridge
                                .register_widget(
                                    format!("nav.app.{}.inbox", app.slug),
                                    "button",
                                    format!("{} inbox.md", app.slug),
                                    &in_resp,
                                )
                                .parent("main")
                                .selected(in_sel)
                                .actions(["click", "invoke"])
                                .activate_if(in_act);

                            // issues/ collapsible tree -> verify/, ready/, archive/ -> tickets
                            self.render_issues_subtree(ui, active_path, app, &view_snap);

                            // verification/ collapsible tree -> <ticket-stem>/ -> runs
                            flat_run_idx = self.render_verification_subtree(
                                ui,
                                active_path,
                                app,
                                &view_snap,
                                flat_run_idx,
                            );

                            // GLOSSARY.md
                            let gl_sel =
                                view_snap.selected == SelectedNode::AppGlossary(app.slug.clone());
                            let gl_resp =
                                zed_tree_row(ui, 1, None, "GLOSSARY.md", None, gl_sel, false);
                            let mut gl_act = false;
                            if gl_resp.clicked() {
                                let v = self.views.entry(active_path.to_path_buf()).or_default();
                                v.selected = SelectedNode::AppGlossary(app.slug.clone());
                                v.confirm_action = None;
                                gl_act = true;
                            }
                            self.bridge
                                .register_widget(
                                    format!("nav.app.{}.glossary", app.slug),
                                    "button",
                                    format!("{} GLOSSARY.md", app.slug),
                                    &gl_resp,
                                )
                                .parent("main")
                                .selected(gl_sel)
                                .actions(["click", "invoke"])
                                .activate_if(gl_act);

                            ui.add_space(6.0);
                        }
                    });
            });
    }

    fn render_issues_subtree(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        app: &AppData,
        view_snap: &RepoViewState,
    ) {
        let issues_key = format!("app.{}.issues", app.slug);
        let total_active = app.active_tickets.len();
        let vcount = app.verify_count();
        let issues_exp = view_snap.is_expanded(&issues_key, total_active > 0);
        let issues_badge = if vcount > 0 {
            Some((format!("{vcount} verify"), ACCENT_WARN))
        } else if total_active > 0 {
            Some((format!("{total_active}"), TEXT_MUTED))
        } else {
            None
        };
        let iss_resp = zed_tree_row(
            ui,
            1,
            Some(issues_exp),
            "issues",
            issues_badge.as_ref().map(|(s, c)| (s.as_str(), *c)),
            false,
            true,
        );
        let mut iss_act = false;
        if iss_resp.clicked() {
            self.views
                .entry(active_path.to_path_buf())
                .or_default()
                .toggle_node(&issues_key);
            iss_act = true;
        }
        self.bridge
            .register_widget(
                format!("nav.app.{}.issues", app.slug),
                "button",
                format!("{} issues", app.slug),
                &iss_resp,
            )
            .parent("main")
            .value(total_active as i64)
            .actions(["click", "invoke"])
            .activate_if(iss_act);

        if !issues_exp {
            return;
        }

        let verify_tickets: Vec<&TicketData> = app
            .active_tickets
            .iter()
            .filter(|t| t.status == "verify")
            .collect();
        let ready_tickets: Vec<&TicketData> = app
            .active_tickets
            .iter()
            .filter(|t| t.status != "verify")
            .collect();

        // verify/ group (expanded by default when non-empty)
        if !verify_tickets.is_empty() {
            let key = format!("app.{}.issues.verify", app.slug);
            let exp = view_snap.is_expanded(&key, true);
            let badge = (format!("{}", verify_tickets.len()), ACCENT_WARN);
            let r = zed_tree_row(
                ui,
                2,
                Some(exp),
                "verify",
                Some((badge.0.as_str(), badge.1)),
                false,
                true,
            );
            let mut act = false;
            if r.clicked() {
                self.views
                    .entry(active_path.to_path_buf())
                    .or_default()
                    .toggle_node(&key);
                act = true;
            }
            self.bridge
                .register_widget(
                    format!("nav.app.{}.issues.verify", app.slug),
                    "button",
                    format!("{} verify tickets", app.slug),
                    &r,
                )
                .parent("main")
                .actions(["click", "invoke"])
                .activate_if(act);

            if exp {
                for ticket in verify_tickets {
                    self.render_ticket_tree_leaf(ui, active_path, app, ticket, view_snap, 3);
                }
            }
        }

        // ready/ group (expanded by default when non-empty)
        if !ready_tickets.is_empty() {
            let key = format!("app.{}.issues.ready", app.slug);
            let exp = view_snap.is_expanded(&key, true);
            let badge = (format!("{}", ready_tickets.len()), ACCENT_BLUE);
            let r = zed_tree_row(
                ui,
                2,
                Some(exp),
                "ready",
                Some((badge.0.as_str(), badge.1)),
                false,
                true,
            );
            let mut act = false;
            if r.clicked() {
                self.views
                    .entry(active_path.to_path_buf())
                    .or_default()
                    .toggle_node(&key);
                act = true;
            }
            self.bridge
                .register_widget(
                    format!("nav.app.{}.issues.ready", app.slug),
                    "button",
                    format!("{} ready tickets", app.slug),
                    &r,
                )
                .parent("main")
                .actions(["click", "invoke"])
                .activate_if(act);

            if exp {
                for ticket in ready_tickets {
                    self.render_ticket_tree_leaf(ui, active_path, app, ticket, view_snap, 3);
                }
            }
        }

        // archive/ group (collapsed by default)
        if !app.archived_tickets.is_empty() {
            let key = format!("app.{}.issues.archive", app.slug);
            let exp = view_snap.is_expanded(&key, false);
            let badge = (format!("{}", app.archived_tickets.len()), TEXT_MUTED);
            let r = zed_tree_row(
                ui,
                2,
                Some(exp),
                "archive",
                Some((badge.0.as_str(), badge.1)),
                false,
                true,
            );
            let mut act = false;
            if r.clicked() {
                self.views
                    .entry(active_path.to_path_buf())
                    .or_default()
                    .toggle_node(&key);
                act = true;
            }
            self.bridge
                .register_widget(
                    format!("nav.app.{}.issues.archive", app.slug),
                    "button",
                    format!("{} archived tickets", app.slug),
                    &r,
                )
                .parent("main")
                .actions(["click", "invoke"])
                .activate_if(act);

            if exp {
                for ticket in &app.archived_tickets {
                    self.render_ticket_tree_leaf(ui, active_path, app, ticket, view_snap, 3);
                }
            }
        }
    }

    fn render_ticket_tree_leaf(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        app: &AppData,
        ticket: &TicketData,
        view_snap: &RepoViewState,
        depth: usize,
    ) {
        let is_sel = matches!(
            &view_snap.selected,
            SelectedNode::AppTicket { path, .. } if path == &ticket.path
        );
        let r = zed_tree_row(ui, depth, None, &ticket.file_stem, None, is_sel, false);
        let mut act = false;
        if r.clicked() {
            let v = self.views.entry(active_path.to_path_buf()).or_default();
            v.selected = SelectedNode::AppTicket {
                app: app.slug.clone(),
                path: ticket.path.clone(),
            };
            v.confirm_action = None;
            act = true;
        }
        self.bridge
            .register_widget(
                format!("ticket.item.{}", ticket.file_stem),
                "button",
                ticket.title.clone(),
                &r,
            )
            .parent("main")
            .selected(is_sel)
            .value(ticket.status.clone())
            .actions(["click", "invoke"])
            .activate_if(act);
    }

    fn render_verification_subtree(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        app: &AppData,
        view_snap: &RepoViewState,
        mut flat_run_idx: usize,
    ) -> usize {
        let ver_key = format!("app.{}.verification", app.slug);
        let run_count = app.verification_runs.len();
        let ver_exp = view_snap.is_expanded(&ver_key, run_count > 0);
        let ver_badge = if run_count > 0 {
            Some((format!("{run_count}"), ACCENT))
        } else {
            None
        };
        let ver_resp = zed_tree_row(
            ui,
            1,
            Some(ver_exp),
            "verification",
            ver_badge.as_ref().map(|(s, c)| (s.as_str(), *c)),
            false,
            true,
        );
        let mut ver_act = false;
        if ver_resp.clicked() {
            self.views
                .entry(active_path.to_path_buf())
                .or_default()
                .toggle_node(&ver_key);
            ver_act = true;
        }
        self.bridge
            .register_widget(
                format!("nav.app.{}.verification", app.slug),
                "button",
                format!("{} verification", app.slug),
                &ver_resp,
            )
            .parent("main")
            .value(run_count as i64)
            .actions(["click", "invoke"])
            .activate_if(ver_act);

        if !ver_exp {
            return flat_run_idx + run_count;
        }

        // Group verification runs by ticket folder name (`ticket_stem`), newest first
        let mut grouped: BTreeMap<&str, Vec<(usize, &VerificationRun)>> = BTreeMap::new();
        for run in &app.verification_runs {
            let idx = flat_run_idx;
            flat_run_idx += 1;
            grouped
                .entry(run.ticket_stem.as_str())
                .or_default()
                .push((idx, run));
        }

        for (ticket_stem, runs) in grouped.into_iter().rev() {
            let folder_key = format!("app.{}.ver.{ticket_stem}", app.slug);
            let folder_exp = view_snap.is_expanded(&folder_key, true);
            let badge = (format!("{}", runs.len()), TEXT_MUTED);
            let fr = zed_tree_row(
                ui,
                2,
                Some(folder_exp),
                ticket_stem,
                Some((badge.0.as_str(), badge.1)),
                false,
                true,
            );
            let mut fr_act = false;
            if fr.clicked() {
                self.views
                    .entry(active_path.to_path_buf())
                    .or_default()
                    .toggle_node(&folder_key);
                fr_act = true;
            }
            self.bridge
                .register_widget(
                    format!("nav.app.{}.ver.{ticket_stem}", app.slug),
                    "button",
                    format!("{ticket_stem} verification runs"),
                    &fr,
                )
                .parent("main")
                .actions(["click", "invoke"])
                .activate_if(fr_act);

            if folder_exp {
                for (run_idx, run) in runs {
                    let is_sel = matches!(
                        &view_snap.selected,
                        SelectedNode::AppVerificationRun { dir, .. } if dir == &run.dir
                    );
                    let badge = run.status.as_deref().map(|s| {
                        let col = match s {
                            "passed" => ACCENT,
                            "failed" => ACCENT_ERR,
                            _ => ACCENT_WARN,
                        };
                        (s, col)
                    });
                    let rr = zed_tree_row(ui, 3, None, &run.run_id, badge, is_sel, false);
                    let mut rr_act = false;
                    if rr.clicked() {
                        let v = self.views.entry(active_path.to_path_buf()).or_default();
                        v.selected = SelectedNode::AppVerificationRun {
                            app: app.slug.clone(),
                            dir: run.dir.clone(),
                        };
                        v.lightbox_step = None;
                        rr_act = true;
                    }
                    self.bridge
                        .register_widget(
                            format!("verification.run.{run_idx}"),
                            "button",
                            format!("{} / {}", run.ticket_stem, run.run_id),
                            &rr,
                        )
                        .parent("main")
                        .selected(is_sel)
                        .value(run.status.clone().unwrap_or_default())
                        .actions(["click", "invoke"])
                        .activate_if(rr_act);
                }
            }
        }

        flat_run_idx
    }

    fn render_central_workspace(
        &mut self,
        ctx: &egui::Context,
        active_path: &Path,
        repo: &RepoData,
    ) {
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(BG_DARK)
                    .inner_margin(Margin::symmetric(24, 16)),
            )
            .show(ctx, |ui| {
                let selected = self
                    .views
                    .entry(active_path.to_path_buf())
                    .or_default()
                    .selected
                    .clone();
                match selected {
                    SelectedNode::Overview => self.render_overview(ui, repo),
                    SelectedNode::FeedbackFolder => {
                        self.render_feedback_folder_summary(ui, active_path, repo)
                    }
                    SelectedNode::FeedbackFile(path) => {
                        self.render_feedback_file(ui, active_path, repo, &path)
                    }
                    SelectedNode::AppRoadmap(slug) => {
                        if let Some(app) = repo.apps.iter().find(|a| a.slug == slug) {
                            self.render_app_markdown(
                                ui,
                                active_path,
                                app,
                                "roadmap.md",
                                &app.roadmap_path,
                                app.roadmap_content.as_deref(),
                                "No roadmap.md found for this app.",
                                "roadmap-md",
                            );
                        }
                    }
                    SelectedNode::AppGlossary(slug) => {
                        if let Some(app) = repo.apps.iter().find(|a| a.slug == slug) {
                            self.render_app_markdown(
                                ui,
                                active_path,
                                app,
                                "GLOSSARY.md",
                                &app.glossary_path,
                                app.glossary_content.as_deref(),
                                "No GLOSSARY.md found for this app.",
                                "glossary-md",
                            );
                        }
                    }
                    SelectedNode::AppInbox(slug) => {
                        if let Some(app) = repo.apps.iter().find(|a| a.slug == slug) {
                            self.render_inbox_page(ui, active_path, app);
                        }
                    }
                    SelectedNode::AppTicket { app: slug, path } => {
                        if let Some(app) = repo.apps.iter().find(|a| a.slug == slug) {
                            if let Some(ticket) = app
                                .active_tickets
                                .iter()
                                .chain(app.archived_tickets.iter())
                                .find(|t| t.path == path)
                            {
                                self.render_ticket_page(ui, active_path, app, ticket);
                            } else {
                                ui.label(
                                    RichText::new("Select a ticket from the sidebar tree.")
                                        .color(TEXT_MUTED),
                                );
                            }
                        }
                    }
                    SelectedNode::AppVerificationRun { app: slug, dir } => {
                        if let Some(app) = repo.apps.iter().find(|a| a.slug == slug) {
                            if let Some(run) = app.verification_runs.iter().find(|r| r.dir == dir) {
                                self.render_verification_page(ctx, ui, active_path, app, run);
                            } else {
                                ui.label(
                                    RichText::new(
                                        "Select a verification run from the sidebar tree.",
                                    )
                                    .color(TEXT_MUTED),
                                );
                            }
                        }
                    }
                }
            });
    }

    fn render_empty_picker(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(BG_DARK).inner_margin(Margin::same(32)))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("Rig Studio")
                        .color(Color32::WHITE)
                        .font(FontId::new(24.0, bold_family())),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new("No open repositories. Launch `rig-studio [PATH]` inside any rig monorepo, or pick a recent repository below.")
                        .color(TEXT_MUTED),
                );
                ui.add_space(16.0);

                let recents = self.session.recent_repos.clone();
                if recents.is_empty() {
                    ui.label(RichText::new("No recent repositories yet.").color(TEXT_MUTED));
                } else {
                    ui.label(
                        RichText::new("Recent repositories")
                            .color(ACCENT)
                            .font(FontId::new(14.0, bold_family())),
                    );
                    ui.add_space(6.0);
                    let mut open_target = None;
                    for (idx, path) in recents.iter().enumerate() {
                        let label = path.to_string_lossy().to_string();
                        let resp = ui.add(
                            egui::Button::new(RichText::new(&label).color(TEXT_PRIMARY))
                                .fill(BG_CARD),
                        );
                        let mut act = false;
                        if resp.clicked() {
                            open_target = Some(path.clone());
                            act = true;
                        }
                        self.bridge
                            .register_widget(format!("recent.open.{idx}"), "button", label, &resp)
                            .parent("main")
                            .actions(["click", "invoke"])
                            .activate_if(act);
                    }
                    if let Some(p) = open_target {
                        self.open_repo_tab(&p, Some(ctx));
                    }
                }
            });
    }

    fn render_overview(&mut self, ui: &mut egui::Ui, repo: &RepoData) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} / GLOSSARY-MAP.md", repo.name))
                    .color(Color32::WHITE)
                    .font(FontId::new(18.0, bold_family())),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.render_open_editor_button(ui, &repo.glossary_map_path);
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(10.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            let (content_resp, clicked_cb) =
                markdown_view::render_markdown(ui, &repo.glossary_map_content, "overview-md");
            if let Some(cb_idx) = clicked_cb {
                self.handle_markdown_checkbox_click(&repo.root, &repo.glossary_map_path, cb_idx);
            }
            self.bridge
                .register_widget("doc.content", "text", "Document content", &content_resp)
                .parent("main")
                .value(repo.glossary_map_content.clone());
        });
    }

    fn render_feedback_folder_summary(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        repo: &RepoData,
    ) {
        ui.label(
            RichText::new(format!("{} / _feedback/", repo.name))
                .color(Color32::WHITE)
                .font(FontId::new(18.0, bold_family())),
        );
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(10.0);

        if repo.feedback.is_empty() && repo.archived_feedback.is_empty() {
            ui.label(RichText::new("No feedback items in .scratch/_feedback/.").color(TEXT_MUTED));
            return;
        }

        ui.label(
            RichText::new(format!(
                "{} active · {} archived — select an item in the sidebar tree or below:",
                repo.feedback.len(),
                repo.archived_feedback.len()
            ))
            .color(TEXT_MUTED),
        );
        ui.add_space(8.0);
        for item in &repo.feedback {
            if ui
                .add(
                    egui::Button::new(RichText::new(&item.title).color(TEXT_PRIMARY)).fill(BG_CARD),
                )
                .clicked()
            {
                self.views
                    .entry(active_path.to_path_buf())
                    .or_default()
                    .selected = SelectedNode::FeedbackFile(item.path.clone());
            }
        }
    }

    fn render_feedback_file(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        repo: &RepoData,
        path: &Path,
    ) {
        let Some(item): Option<&FeedbackItem> = repo
            .feedback
            .iter()
            .chain(repo.archived_feedback.iter())
            .find(|f| f.path == path)
        else {
            ui.label(RichText::new("Feedback item no longer exists.").color(TEXT_MUTED));
            return;
        };

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("_feedback / {}", item.file_name))
                    .color(Color32::WHITE)
                    .font(FontId::new(17.0, bold_family())),
            );
            if item.archived {
                status_pill(ui, "ARCHIVED", TEXT_MUTED);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.render_open_editor_button(ui, &item.path);
                if !item.archived {
                    let arch_resp = ui.add(
                        egui::Button::new(RichText::new("Archive").color(TEXT_PRIMARY))
                            .fill(Color32::from_rgb(0x2a, 0x3a, 0x48)),
                    );
                    let mut act = false;
                    if arch_resp.clicked() {
                        match model::archive_feedback_item(&item.path) {
                            Ok(dest) => {
                                let v = self.views.entry(active_path.to_path_buf()).or_default();
                                v.selected = SelectedNode::FeedbackFile(dest.clone());
                                v.set_expanded("feedback.archive", false, true);
                                self.load_or_refresh_repo(active_path);
                                self.status_banner =
                                    Some(format!("Archived feedback to {}", dest.display()));
                            }
                            Err(err) => {
                                self.status_banner = Some(format!("Archive failed: {err}"));
                            }
                        }
                        act = true;
                    }
                    self.bridge
                        .register_widget(
                            "feedback.archive",
                            "button",
                            "Archive feedback",
                            &arch_resp,
                        )
                        .parent("main")
                        .actions(["click", "invoke"])
                        .activate_if(act);
                }
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(10.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            let (r, clicked_cb) = markdown_view::render_markdown(ui, &item.content, "feedback-md");
            if let Some(cb_idx) = clicked_cb {
                self.handle_markdown_checkbox_click(active_path, &item.path, cb_idx);
            }
            self.bridge
                .register_widget("doc.content", "text", "Feedback content", &r)
                .parent("main")
                .value(item.content.clone());
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn render_app_markdown(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        app: &AppData,
        file_label: &str,
        path: &Path,
        content: Option<&str>,
        empty_msg: &str,
        salt: &str,
    ) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&app.slug)
                    .color(TEXT_MUTED)
                    .font(FontId::new(17.5, bold_family())),
            );
            ui.label(RichText::new("/").color(TEXT_MUTED).size(16.5));
            ui.label(
                RichText::new(file_label)
                    .color(Color32::WHITE)
                    .font(FontId::new(18.5, bold_family())),
            );
            status_pill(ui, &app.app_type, ACCENT);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.render_open_editor_button(ui, path);
            });
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(10.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            let text = content.unwrap_or(empty_msg);
            let (resp, clicked_cb) = markdown_view::render_markdown(ui, text, salt);
            if let Some(cb_idx) = clicked_cb {
                self.handle_markdown_checkbox_click(active_path, path, cb_idx);
            }
            self.bridge
                .register_widget("doc.content", "text", "Document content", &resp)
                .parent("main")
                .value(text.to_string());
        });
    }

    fn render_inbox_page(&mut self, ui: &mut egui::Ui, active_path: &Path, app: &AppData) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(&app.slug)
                    .color(TEXT_MUTED)
                    .font(FontId::new(16.0, bold_family())),
            );
            ui.label(RichText::new("/").color(TEXT_MUTED).size(15.0));
            ui.label(
                RichText::new("inbox.md")
                    .color(Color32::WHITE)
                    .font(FontId::new(17.0, bold_family())),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.render_open_editor_button(ui, &app.inbox_path);
            });
        });
        ui.add_space(8.0);

        Frame::NONE
            .fill(BG_CARD)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .inner_margin(Margin::same(10))
            .corner_radius(CornerRadius::same(6))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let input_width = (ui.available_width() - 160.0).clamp(200.0, 520.0);
                    let draft = &mut self
                        .views
                        .entry(active_path.to_path_buf())
                        .or_default()
                        .inbox_draft;
                    let input_resp = ui.add_sized(
                        Vec2::new(input_width, 28.0),
                        egui::TextEdit::singleline(draft)
                            .hint_text("Capture an idea or bug to inbox.md…"),
                    );
                    let draft_snapshot = draft.clone();
                    self.bridge
                        .register_widget("inbox.input", "textbox", "Add to inbox", &input_resp)
                        .parent("main")
                        .value(draft_snapshot.clone())
                        .actions(["text", "set"]);

                    let add_resp = ui.add(
                        egui::Button::new(
                            RichText::new("+ Add to inbox")
                                .color(Color32::from_rgb(0x10, 0x20, 0x28))
                                .font(FontId::new(12.5, bold_family())),
                        )
                        .fill(ACCENT),
                    );
                    let mut act = false;
                    let submitted = add_resp.clicked()
                        || (input_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                    if submitted && !draft_snapshot.trim().is_empty() {
                        match model::append_inbox_item(&app.inbox_path, &draft_snapshot) {
                            Ok(()) => {
                                self.views
                                    .entry(active_path.to_path_buf())
                                    .or_default()
                                    .inbox_draft
                                    .clear();
                                self.load_or_refresh_repo(active_path);
                                self.status_banner = Some("Added item to inbox.md".into());
                            }
                            Err(err) => {
                                self.status_banner = Some(format!("Inbox write failed: {err}"));
                            }
                        }
                        act = true;
                    }
                    self.bridge
                        .register_widget("inbox.add", "button", "Add to inbox", &add_resp)
                        .parent("main")
                        .actions(["click", "invoke"])
                        .activate_if(act);
                });
            });

        ui.add_space(10.0);
        egui::ScrollArea::vertical().show(ui, |ui| {
            let text = app
                .inbox_content
                .as_deref()
                .unwrap_or("No inbox.md found yet. Add an item above to create it.");
            let (resp, clicked_cb) = markdown_view::render_markdown(ui, text, "inbox-md");
            if let Some(cb_idx) = clicked_cb {
                self.handle_markdown_checkbox_click(active_path, &app.inbox_path, cb_idx);
            }
            self.bridge
                .register_widget("doc.content", "text", "Inbox content", &resp)
                .parent("main")
                .value(text.to_string());
        });
    }

    fn render_ticket_page(
        &mut self,
        ui: &mut egui::Ui,
        active_path: &Path,
        app: &AppData,
        ticket: &TicketData,
    ) {
        let status_color = match ticket.status.as_str() {
            "verify" => ACCENT_WARN,
            "done" => ACCENT,
            _ => ACCENT_BLUE,
        };

        // Breadcrumb + status pill + actions
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} / issues /", app.slug))
                    .color(TEXT_MUTED)
                    .size(13.0),
            );
            ui.label(
                RichText::new(&ticket.title)
                    .color(Color32::WHITE)
                    .font(FontId::new(17.5, bold_family())),
            );
            status_pill(ui, &ticket.status.to_uppercase(), status_color);
        });
        ui.add_space(8.0);

        ui.horizontal_wrapped(|ui| {
            if ticket.status != "done" || !ticket.archived {
                let acc_resp = ui.add(
                    egui::Button::new(
                        RichText::new("Accept (done + archive)")
                            .color(Color32::from_rgb(0x10, 0x20, 0x28))
                            .font(FontId::new(12.5, bold_family())),
                    )
                    .fill(ACCENT),
                );
                let mut act = false;
                if acc_resp.clicked() {
                    self.views
                        .entry(active_path.to_path_buf())
                        .or_default()
                        .confirm_action = Some(ConfirmAction::AcceptTicket {
                        app: app.slug.clone(),
                        path: ticket.path.clone(),
                    });
                    act = true;
                }
                self.bridge
                    .register_widget("ticket.accept", "button", "Accept ticket", &acc_resp)
                    .parent("main")
                    .actions(["click", "invoke"])
                    .activate_if(act);
            }

            if ticket.status != "ready" || ticket.archived {
                let re_resp = ui.add(
                    egui::Button::new(RichText::new("Reopen (ready)").color(TEXT_PRIMARY))
                        .fill(Color32::from_rgb(0x2d, 0x3a, 0x47)),
                );
                let mut act = false;
                if re_resp.clicked() {
                    self.views
                        .entry(active_path.to_path_buf())
                        .or_default()
                        .confirm_action = Some(ConfirmAction::ReopenTicket {
                        app: app.slug.clone(),
                        path: ticket.path.clone(),
                    });
                    act = true;
                }
                self.bridge
                    .register_widget("ticket.reopen", "button", "Reopen ticket", &re_resp)
                    .parent("main")
                    .actions(["click", "invoke"])
                    .activate_if(act);
            }

            self.render_open_editor_button(ui, &ticket.path);
        });

        let confirm = self
            .views
            .get(active_path)
            .and_then(|v| v.confirm_action.clone());
        if let Some(action) = confirm {
            ui.add_space(8.0);
            Frame::NONE
                .fill(Color32::from_rgb(0x2a, 0x24, 0x1a))
                .stroke(Stroke::new(1.0_f32, ACCENT_WARN))
                .inner_margin(Margin::same(10))
                .corner_radius(CornerRadius::same(6))
                .show(ui, |ui| match action {
                    ConfirmAction::AcceptTicket { app: slug, path } => {
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        "Confirm: mark status `done` and move ticket to issues/archive/?",
                                    )
                                    .color(ACCENT_WARN),
                                )
                                .wrap(),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                let yes_resp = ui.add(
                                    egui::Button::new(
                                        RichText::new("Confirm Accept")
                                            .color(Color32::from_rgb(0x10, 0x20, 0x28))
                                            .font(FontId::new(12.5, bold_family())),
                                    )
                                    .fill(ACCENT),
                                );
                                let mut yes_act = false;
                                if yes_resp.clicked() {
                                    match model::accept_ticket(&path) {
                                        Ok(dest) => {
                                            let v = self
                                                .views
                                                .entry(active_path.to_path_buf())
                                                .or_default();
                                            v.confirm_action = None;
                                            v.selected = SelectedNode::AppTicket {
                                                app: slug.clone(),
                                                path: dest.clone(),
                                            };
                                            v.set_expanded(
                                                &format!("app.{slug}.issues.archive"),
                                                false,
                                                true,
                                            );
                                            self.load_or_refresh_repo(active_path);
                                            self.status_banner = Some(format!(
                                                "Accepted & archived ticket to {}",
                                                dest.display()
                                            ));
                                        }
                                        Err(err) => {
                                            self.status_banner =
                                                Some(format!("Accept failed: {err}"));
                                        }
                                    }
                                    yes_act = true;
                                }
                                self.bridge
                                    .register_widget(
                                        "ticket.accept_confirm",
                                        "button",
                                        "Confirm Accept",
                                        &yes_resp,
                                    )
                                    .parent("main")
                                    .actions(["click", "invoke"])
                                    .activate_if(yes_act);

                                let no_resp = ui.button("Cancel");
                                let mut no_act = false;
                                if no_resp.clicked() {
                                    self.views
                                        .entry(active_path.to_path_buf())
                                        .or_default()
                                        .confirm_action = None;
                                    no_act = true;
                                }
                                self.bridge
                                    .register_widget(
                                        "ticket.accept_cancel",
                                        "button",
                                        "Cancel Accept",
                                        &no_resp,
                                    )
                                    .parent("main")
                                    .actions(["click", "invoke"])
                                    .activate_if(no_act);
                            });
                        });
                    }
                    ConfirmAction::ReopenTicket { app: slug, path } => {
                        ui.vertical(|ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new("Confirm: reopen ticket as `ready`?")
                                        .color(ACCENT_WARN),
                                )
                                .wrap(),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                let yes_resp = ui.add(
                                    egui::Button::new(
                                        RichText::new("Confirm Reopen")
                                            .color(Color32::from_rgb(0x10, 0x20, 0x28))
                                            .font(FontId::new(12.5, bold_family())),
                                    )
                                    .fill(ACCENT_WARN),
                                );
                                let mut yes_act = false;
                                if yes_resp.clicked() {
                                    match model::reopen_ticket(&path) {
                                        Ok(dest) => {
                                            let v = self
                                                .views
                                                .entry(active_path.to_path_buf())
                                                .or_default();
                                            v.confirm_action = None;
                                            v.selected = SelectedNode::AppTicket {
                                                app: slug.clone(),
                                                path: dest.clone(),
                                            };
                                            v.set_expanded(
                                                &format!("app.{slug}.issues.ready"),
                                                true,
                                                true,
                                            );
                                            self.load_or_refresh_repo(active_path);
                                            self.status_banner = Some(format!(
                                                "Reopened ticket to {}",
                                                dest.display()
                                            ));
                                        }
                                        Err(err) => {
                                            self.status_banner =
                                                Some(format!("Reopen failed: {err}"));
                                        }
                                    }
                                    yes_act = true;
                                }
                                self.bridge
                                    .register_widget(
                                        "ticket.reopen_confirm",
                                        "button",
                                        "Confirm Reopen",
                                        &yes_resp,
                                    )
                                    .parent("main")
                                    .actions(["click", "invoke"])
                                    .activate_if(yes_act);

                                let no_resp = ui.button("Cancel");
                                let mut no_act = false;
                                if no_resp.clicked() {
                                    self.views
                                        .entry(active_path.to_path_buf())
                                        .or_default()
                                        .confirm_action = None;
                                    no_act = true;
                                }
                                self.bridge
                                    .register_widget(
                                        "ticket.reopen_cancel",
                                        "button",
                                        "Cancel Reopen",
                                        &no_resp,
                                    )
                                    .parent("main")
                                    .actions(["click", "invoke"])
                                    .activate_if(no_act);
                            });
                        });
                    }
                });
        }

        ui.add_space(10.0);

        if !ticket.manual_items.is_empty() {
            Frame::NONE
                .fill(BG_CARD)
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(Margin::same(12))
                .corner_radius(CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("Interactive Manual Verification Checklist")
                            .color(ACCENT)
                            .font(FontId::new(13.0, bold_family())),
                    );
                    ui.add_space(5.0);
                    let mut toggle_idx = None;
                    for item in &ticket.manual_items {
                        let mut checked = item.checked;
                        let cb = ui.checkbox(&mut checked, &item.text);
                        let mut act = false;
                        if cb.changed() {
                            toggle_idx = Some(item.index);
                            act = true;
                        }
                        self.bridge
                            .register_widget(
                                format!("ticket.checklist.{}", item.index),
                                "checkbox",
                                item.text.clone(),
                                &cb,
                            )
                            .parent("main")
                            .value(item.checked)
                            .actions(["click", "invoke"])
                            .activate_if(act);
                    }
                    if let Some(idx) = toggle_idx {
                        match model::toggle_manual_checklist_item(&ticket.path, idx) {
                            Ok(_) => {
                                self.load_or_refresh_repo(active_path);
                                self.status_banner =
                                    Some(format!("Toggled manual checklist item #{}", idx + 1));
                            }
                            Err(err) => {
                                self.status_banner =
                                    Some(format!("Checklist update failed: {err}"));
                            }
                        }
                    }
                });
            ui.add_space(10.0);
        }

        ui.separator();
        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("ticket_doc_full")
            .show(ui, |ui| {
                let (resp, clicked_cb) =
                    markdown_view::render_markdown(ui, &ticket.content, "ticket-md");
                if let Some(cb_idx) = clicked_cb {
                    self.handle_markdown_checkbox_click(active_path, &ticket.path, cb_idx);
                }
                self.bridge
                    .register_widget("doc.content", "text", "Ticket content", &resp)
                    .parent("main")
                    .value(ticket.content.clone());
            });
    }

    fn render_verification_page(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        active_path: &Path,
        app: &AppData,
        run: &VerificationRun,
    ) {
        self.ensure_report_cached(ctx, run);

        // Top toolbar
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} / verification / {} /",
                    app.slug, run.ticket_stem
                ))
                .color(TEXT_MUTED)
                .size(13.0),
            );
            ui.label(
                RichText::new(&run.run_id)
                    .color(Color32::WHITE)
                    .font(FontId::new(15.5, bold_family())),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let show_raw = self
                    .views
                    .get(active_path)
                    .map(|v| v.show_raw_html)
                    .unwrap_or(false);
                let raw_resp = ui.button(if show_raw {
                    "Rendered View"
                } else {
                    "Raw HTML"
                });
                let mut raw_act = false;
                if raw_resp.clicked() {
                    let v = self.views.entry(active_path.to_path_buf()).or_default();
                    v.show_raw_html = !v.show_raw_html;
                    raw_act = true;
                }
                self.bridge
                    .register_widget(
                        "verification.toggle_raw",
                        "button",
                        "Toggle raw HTML",
                        &raw_resp,
                    )
                    .parent("main")
                    .value(show_raw)
                    .actions(["click", "invoke"])
                    .activate_if(raw_act);

                if let Some(ref html_path) = run.report_html {
                    let br_resp = ui.add(
                        egui::Button::new(
                            RichText::new("Open in browser")
                                .color(Color32::from_rgb(0x10, 0x20, 0x28))
                                .font(FontId::new(12.5, bold_family())),
                        )
                        .fill(ACCENT),
                    );
                    let mut act = false;
                    if br_resp.clicked() {
                        match model::open_in_browser(html_path) {
                            Ok(msg) => self.status_banner = Some(msg),
                            Err(err) => {
                                self.status_banner = Some(format!("Browser launch failed: {err}"))
                            }
                        }
                        act = true;
                    }
                    self.bridge
                        .register_widget(
                            "verification.open_browser",
                            "button",
                            "Open in browser",
                            &br_resp,
                        )
                        .parent("main")
                        .actions(["click", "invoke"])
                        .activate_if(act);
                }
            });
        });

        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Native Wayland HTML report viewer (GTK/WebKitGTK webview unavailable in eframe/Wayland; use Open in browser for full browser engine).",
            )
            .color(TEXT_MUTED)
            .size(11.0),
        );
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(8.0);

        let (show_raw, step_filter, lightbox_step) = {
            let v = self.views.entry(active_path.to_path_buf()).or_default();
            (v.show_raw_html, v.step_filter, v.lightbox_step)
        };

        let mut next_filter = None;
        let mut next_lightbox: Option<Option<usize>> = None;

        egui::ScrollArea::vertical()
            .id_salt("ver_report_full")
            .show(ui, |ui| {
                let Some(ref cached) = self.cached_report else {
                    return;
                };

                if show_raw {
                    Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .inner_margin(Margin::same(12))
                        .corner_radius(CornerRadius::same(6))
                        .show(ui, |ui| {
                            let resp = ui.add(
                                egui::Label::new(
                                    RichText::new(&cached.parsed.raw_html)
                                        .monospace()
                                        .size(11.5)
                                        .color(TEXT_PRIMARY),
                                )
                                .wrap(),
                            );
                            self.bridge
                                .register_widget(
                                    "verification.report",
                                    "document",
                                    &cached.parsed.title,
                                    &resp,
                                )
                                .parent("main")
                                .value(cached.parsed.title.clone());
                        });
                    return;
                }

                let status_col = match cached.parsed.status.as_str() {
                    "passed" => ACCENT,
                    "failed" => ACCENT_ERR,
                    _ => ACCENT_WARN,
                };

                // 1. Hero <header> banner
                let header_resp = Frame::NONE
                    .fill(Color32::from_rgb(0x13, 0x30, 0x41))
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x24, 0x52, 0x6b)))
                    .inner_margin(Margin::same(16))
                    .corner_radius(CornerRadius::same(8))
                    .show(ui, |ui| {
                        if !cached.parsed.banner_meta.is_empty() {
                            ui.label(
                                RichText::new(&cached.parsed.banner_meta)
                                    .color(TEXT_MUTED)
                                    .size(11.5)
                                    .monospace(),
                            );
                            ui.add_space(4.0);
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&cached.parsed.title)
                                    .color(Color32::WHITE)
                                    .font(FontId::new(21.0, bold_family())),
                            );
                            status_pill(ui, &cached.parsed.status.to_uppercase(), status_col);
                            if let Some(ref rev) = cached.parsed.revision {
                                let label = if cached.parsed.dirty == Some(true) {
                                    format!("git {rev} (dirty)")
                                } else {
                                    format!("git {rev}")
                                };
                                status_pill(ui, &label, TEXT_MUTED);
                            }
                            if let Some(ref backend) = cached.parsed.display_backend {
                                status_pill(ui, backend, ACCENT_BLUE);
                            }
                        });
                        if !cached.parsed.subtitle.is_empty() {
                            ui.add_space(6.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&cached.parsed.subtitle)
                                        .color(TEXT_PRIMARY)
                                        .size(13.5),
                                )
                                .wrap(),
                            );
                        }
                    })
                    .response;
                self.bridge
                    .register_widget(
                        "verification.report",
                        "document",
                        &cached.parsed.title,
                        &header_resp,
                    )
                    .parent("main")
                    .value(cached.parsed.title.clone());

                // 2. KPI Metrics & Renderer cards
                let capture_count = cached.textures.len();
                if !cached.parsed.metrics.is_empty()
                    || cached.parsed.renderer_summary.is_some()
                    || !cached.parsed.steps.is_empty()
                {
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        for (k, v) in &cached.parsed.metrics {
                            metric_card(ui, k, v, ACCENT);
                        }
                        if !cached.parsed.steps.is_empty() {
                            metric_card(
                                ui,
                                "steps",
                                &cached.parsed.steps.len().to_string(),
                                ACCENT_BLUE,
                            );
                        }
                        if capture_count > 0 {
                            metric_card(ui, "captures", &capture_count.to_string(), ACCENT);
                        }
                    });
                    if let Some(ref ren) = cached.parsed.renderer_summary {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!("Renderer: {ren}"))
                                .color(TEXT_MUTED)
                                .size(11.5),
                        );
                    }
                }

                // 3. Criteria Scorecard
                if !cached.parsed.criteria.is_empty() {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new("Criteria")
                            .color(ACCENT)
                            .font(FontId::new(15.5, bold_family())),
                    );
                    ui.add_space(5.0);
                    Frame::NONE
                        .fill(BG_CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .inner_margin(Margin::same(10))
                        .corner_radius(CornerRadius::same(6))
                        .show(ui, |ui| {
                            for (i, crit) in cached.parsed.criteria.iter().enumerate() {
                                if i > 0 {
                                    ui.separator();
                                }
                                let c_col = match crit.status.as_str() {
                                    "passed" => ACCENT,
                                    "failed" => ACCENT_ERR,
                                    _ => TEXT_MUTED,
                                };
                                ui.horizontal_wrapped(|ui| {
                                    draw_status_icon(ui, &crit.status, c_col);
                                    ui.label(
                                        RichText::new(&crit.name)
                                            .color(Color32::WHITE)
                                            .font(FontId::new(13.0, bold_family())),
                                    );
                                    status_pill(ui, &crit.status.to_uppercase(), c_col);
                                    if !crit.description.is_empty() {
                                        ui.label(
                                            RichText::new(&crit.description)
                                                .color(TEXT_MUTED)
                                                .size(12.5),
                                        );
                                    }
                                });
                            }
                        });
                }

                // 4. Screenshot Captures Gallery + Full-size Lightbox
                if !cached.textures.is_empty() {
                    ui.add_space(14.0);
                    ui.label(
                        RichText::new(format!("Captured Screenshots ({capture_count})"))
                            .color(ACCENT)
                            .font(FontId::new(15.5, bold_family())),
                    );
                    ui.add_space(6.0);

                    if let Some(lb_idx) = lightbox_step {
                        if let Some(tex) = cached.textures.get(&lb_idx) {
                            let caption = cached
                                .parsed
                                .steps
                                .get(lb_idx)
                                .and_then(|s| s.caption.as_deref())
                                .unwrap_or("Full-size capture");
                            Frame::NONE
                                .fill(Color32::from_rgb(0x0c, 0x11, 0x17))
                                .stroke(Stroke::new(1.5_f32, ACCENT))
                                .inner_margin(Margin::same(12))
                                .corner_radius(CornerRadius::same(8))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(caption)
                                                .color(Color32::WHITE)
                                                .font(FontId::new(13.5, bold_family())),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.button("Close Preview").clicked() {
                                                    next_lightbox = Some(None);
                                                }
                                            },
                                        );
                                    });
                                    ui.add_space(6.0);
                                    let avail_w = ui.available_width();
                                    let aspect = tex.size_vec2().y / tex.size_vec2().x.max(1.0);
                                    ui.add(egui::Image::new((
                                        tex.id(),
                                        Vec2::new(avail_w, avail_w * aspect),
                                    )));
                                });
                            ui.add_space(8.0);
                        }
                    }

                    let mut sorted_tex: Vec<(usize, &TextureHandle)> =
                        cached.textures.iter().map(|(k, v)| (*k, v)).collect();
                    sorted_tex.sort_by_key(|(k, _)| *k);

                    let avail_w = ui.available_width();
                    let cols = if avail_w >= 640.0 { 2 } else { 1 };
                    let card_w = ((avail_w - (cols as f32 - 1.0) * 14.0) / cols as f32).max(240.0);

                    egui::Grid::new("captured_screenshots_grid")
                        .num_columns(cols)
                        .spacing([14.0, 14.0])
                        .show(ui, |ui| {
                            for (pos, (idx, tex)) in sorted_tex.into_iter().enumerate() {
                                let caption = cached
                                    .parsed
                                    .steps
                                    .get(idx)
                                    .and_then(|s| s.caption.as_deref())
                                    .unwrap_or("Screenshot");
                                let timing = cached
                                    .parsed
                                    .steps
                                    .get(idx)
                                    .map(|s| s.timing.as_str())
                                    .unwrap_or("");
                                let is_open = lightbox_step == Some(idx);

                                Frame::NONE
                                    .fill(BG_CARD)
                                    .stroke(Stroke::new(
                                        if is_open { 1.5_f32 } else { 1.0_f32 },
                                        if is_open { ACCENT } else { BORDER_SUBTLE },
                                    ))
                                    .inner_margin(Margin::same(10))
                                    .corner_radius(CornerRadius::same(6))
                                    .show(ui, |ui| {
                                        ui.set_width(card_w - 20.0);
                                        ui.vertical(|ui| {
                                            // Title & timing cleanly ON TOP of the image
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(caption)
                                                        .color(Color32::WHITE)
                                                        .font(FontId::new(13.5, bold_family())),
                                                )
                                                .wrap(),
                                            );
                                            if !timing.is_empty() {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{timing} · click image to zoom"
                                                    ))
                                                    .color(TEXT_MUTED)
                                                    .size(11.5),
                                                );
                                            }
                                            ui.add_space(6.0);

                                            let sz = tex.size_vec2();
                                            let target_w = (card_w - 20.0).max(160.0);
                                            let aspect = sz.y / sz.x.max(1.0);
                                            let img_r = ui.add(
                                                egui::Image::new((
                                                    tex.id(),
                                                    Vec2::new(target_w, target_w * aspect),
                                                ))
                                                .sense(egui::Sense::click()),
                                            );
                                            if img_r.clicked() {
                                                next_lightbox =
                                                    Some(if is_open { None } else { Some(idx) });
                                            }
                                        });
                                    });

                                if (pos + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                }

                // 5. Filterable Run History Timeline
                if !cached.parsed.steps.is_empty() {
                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Run History ({} steps)",
                                cached.parsed.steps.len()
                            ))
                            .color(ACCENT)
                            .font(FontId::new(15.5, bold_family())),
                        );
                        ui.add_space(8.0);
                        for (f, fid, label) in [
                            (StepFilter::All, "all", "All"),
                            (StepFilter::Captures, "captures", "Captures"),
                            (StepFilter::Assertions, "assertions", "Assertions"),
                            (StepFilter::Failed, "failed", "Failed"),
                        ] {
                            let active = step_filter == f;
                            let r = ui.add(
                                egui::Button::new(
                                    RichText::new(label)
                                        .color(if active { ACCENT } else { TEXT_MUTED })
                                        .size(11.5),
                                )
                                .fill(if active { BG_SELECTED } else { BG_CARD })
                                .corner_radius(CornerRadius::same(12)),
                            );
                            let mut act = false;
                            if r.clicked() {
                                next_filter = Some(f);
                                act = true;
                            }
                            self.bridge
                                .register_widget(
                                    format!("verification.filter.{fid}"),
                                    "button",
                                    format!("Filter {label}"),
                                    &r,
                                )
                                .parent("main")
                                .selected(active)
                                .actions(["click", "invoke"])
                                .activate_if(act);
                        }
                    });
                    ui.add_space(6.0);

                    for (idx, step) in cached.parsed.steps.iter().enumerate() {
                        let visible = match step_filter {
                            StepFilter::All => true,
                            StepFilter::Captures => cached.textures.contains_key(&idx),
                            StepFilter::Assertions => {
                                matches!(step.kind.as_str(), "expect" | "wait" | "ready")
                            }
                            StepFilter::Failed => step.class == "failed",
                        };
                        if !visible {
                            continue;
                        }

                        let bar_col = match step.class.as_str() {
                            "passed" => ACCENT,
                            "failed" => ACCENT_ERR,
                            _ => Color32::from_rgb(0x47, 0x75, 0x87),
                        };
                        let card_resp = Frame::NONE
                            .fill(BG_CARD)
                            .inner_margin(Margin {
                                left: 14,
                                right: 12,
                                top: 9,
                                bottom: 9,
                            })
                            .corner_radius(CornerRadius::same(5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(&step.heading)
                                            .color(bar_col)
                                            .font(FontId::new(13.0, bold_family())),
                                    );
                                    if !step.timing.is_empty() {
                                        ui.label(
                                            RichText::new(&step.timing)
                                                .color(TEXT_MUTED)
                                                .size(11.0)
                                                .monospace(),
                                        );
                                    }
                                });
                                if let Some(ref exp) = step.expected {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("Expected: {exp}"))
                                                .color(TEXT_PRIMARY)
                                                .size(12.0),
                                        )
                                        .wrap(),
                                    );
                                }
                                if let Some(ref pretty) = step.pretty_actual {
                                    if pretty.len() > 120 {
                                        egui::CollapsingHeader::new(
                                            RichText::new("Actual JSON payload")
                                                .color(TEXT_MUTED)
                                                .size(11.5),
                                        )
                                        .id_salt(format!("step-json-{idx}"))
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(pretty)
                                                        .monospace()
                                                        .color(TEXT_MUTED)
                                                        .size(11.0),
                                                )
                                                .wrap(),
                                            );
                                        });
                                    } else {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(format!("Actual: {pretty}"))
                                                    .monospace()
                                                    .color(TEXT_MUTED)
                                                    .size(11.5),
                                            )
                                            .wrap(),
                                        );
                                    }
                                } else if let Some(ref act) = step.actual {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("Actual: {act}"))
                                                .color(TEXT_MUTED)
                                                .size(11.5),
                                        )
                                        .wrap(),
                                    );
                                } else if step.expected.is_none() && !step.body.is_empty() {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&step.body)
                                                .color(TEXT_PRIMARY)
                                                .size(12.0),
                                        )
                                        .wrap(),
                                    );
                                }
                                if let Some(tex) = cached.textures.get(&idx) {
                                    ui.add_space(6.0);
                                    let max_w = ui.available_width();
                                    let aspect = tex.size_vec2().y / tex.size_vec2().x.max(1.0);
                                    let img_r = ui.add(
                                        egui::Image::new((
                                            tex.id(),
                                            Vec2::new(max_w, max_w * aspect),
                                        ))
                                        .sense(egui::Sense::click()),
                                    );
                                    if img_r.clicked() {
                                        next_lightbox = Some(Some(idx));
                                    }
                                }
                            })
                            .response;
                        // Paint crisp 4px left accent bar (matching report.html CSS)
                        let bar = egui::Rect::from_min_max(
                            card_resp.rect.min,
                            egui::pos2(card_resp.rect.min.x + 4.0, card_resp.rect.max.y),
                        );
                        ui.painter()
                            .rect_filled(bar, CornerRadius::same(2), bar_col);
                        ui.add_space(5.0);
                    }
                } else if !cached.parsed.generic_blocks.is_empty() {
                    // Generic HTML fallback blocks
                    ui.add_space(10.0);
                    for block in &cached.parsed.generic_blocks {
                        match block {
                            HtmlBlock::Heading(lvl, txt) => {
                                let sz = match lvl {
                                    1 => 20.0,
                                    2 => 16.5,
                                    _ => 14.0,
                                };
                                ui.label(
                                    RichText::new(txt)
                                        .color(Color32::WHITE)
                                        .font(FontId::new(sz, bold_family())),
                                );
                            }
                            HtmlBlock::Paragraph(txt) => {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(txt).color(TEXT_PRIMARY).size(13.0),
                                    )
                                    .wrap(),
                                );
                            }
                            HtmlBlock::ListItem(txt) => {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(format!("  • {txt}"))
                                            .color(TEXT_PRIMARY)
                                            .size(13.0),
                                    )
                                    .wrap(),
                                );
                            }
                            HtmlBlock::Pre(txt) => {
                                Frame::NONE
                                    .fill(BG_CARD)
                                    .inner_margin(Margin::same(8))
                                    .corner_radius(CornerRadius::same(4))
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(txt)
                                                    .monospace()
                                                    .color(ACCENT)
                                                    .size(11.5),
                                            )
                                            .wrap(),
                                        );
                                    });
                            }
                        }
                        ui.add_space(4.0);
                    }
                }
            });

        if let Some(f) = next_filter {
            self.views
                .entry(active_path.to_path_buf())
                .or_default()
                .step_filter = f;
        }
        if let Some(lb) = next_lightbox {
            self.views
                .entry(active_path.to_path_buf())
                .or_default()
                .lightbox_step = lb;
        }
    }

    fn handle_markdown_checkbox_click(
        &mut self,
        repo_root: &Path,
        doc_path: &Path,
        checkbox_idx: usize,
    ) {
        match model::toggle_markdown_checkbox(doc_path, checkbox_idx) {
            Ok(checked) => {
                self.load_or_refresh_repo(repo_root);
                let state_str = if checked { "checked" } else { "unchecked" };
                self.status_banner = Some(format!(
                    "Marked checkbox #{} {state_str} in {}",
                    checkbox_idx + 1,
                    doc_path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("file")
                ));
            }
            Err(err) => {
                self.status_banner = Some(format!("Checkbox update failed: {err}"));
            }
        }
    }

    fn render_open_editor_button(&mut self, ui: &mut egui::Ui, path: &Path) {
        let resp = ui.add(
            egui::Button::new(RichText::new("Open in $EDITOR").color(TEXT_PRIMARY))
                .fill(Color32::from_rgb(0x25, 0x33, 0x41)),
        );
        let mut act = false;
        if resp.clicked() {
            match model::open_in_editor(path) {
                Ok(msg) => self.status_banner = Some(msg),
                Err(err) => self.status_banner = Some(format!("Editor launch failed: {err}")),
            }
            act = true;
        }
        self.bridge
            .register_widget("doc.open_editor", "button", "Open in $EDITOR", &resp)
            .parent("main")
            .actions(["click", "invoke"])
            .activate_if(act);
    }
}

/// Zed-inspired tree row with painted vertical indentation guides, disclosure chevron,
/// left-aligned label, optional colored badge, and active left accent indicator.
fn zed_tree_row(
    ui: &mut egui::Ui,
    depth: usize,
    expanded: Option<bool>,
    label: &str,
    badge: Option<(&str, Color32)>,
    selected: bool,
    is_folder: bool,
) -> egui::Response {
    let row_height = 28.0;
    let indent_step = 15.0;
    let avail_w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, row_height), egui::Sense::click());

    let painter = ui.painter();

    // Hover / selection background
    if selected {
        painter.rect_filled(rect, CornerRadius::same(4), BG_SELECTED);
        let bar = egui::Rect::from_min_max(rect.min, egui::pos2(rect.min.x + 2.5, rect.max.y));
        painter.rect_filled(bar, CornerRadius::same(1), ACCENT);
    } else if resp.hovered() {
        painter.rect_filled(
            rect,
            CornerRadius::same(4),
            Color32::from_rgb(0x1d, 0x27, 0x33),
        );
    }

    // Paint subtle Zed-style vertical indent guide lines
    for d in 0..depth {
        let gx = rect.min.x + 8.0 + (d as f32) * indent_step;
        painter.line_segment(
            [egui::pos2(gx, rect.min.y), egui::pos2(gx, rect.max.y)],
            Stroke::new(1.0_f32, GUIDE_LINE),
        );
    }

    let mut x = rect.min.x + 8.0 + (depth as f32) * indent_step;
    let cy = rect.center().y;

    // Crisp vector disclosure chevron for folders (font-independent)
    if let Some(is_exp) = expanded {
        let stroke = Stroke::new(1.5_f32, TEXT_MUTED);
        let cx = x + 4.5;
        if is_exp {
            painter.line_segment(
                [egui::pos2(cx - 3.0, cy - 1.5), egui::pos2(cx, cy + 2.0)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(cx, cy + 2.0), egui::pos2(cx + 3.0, cy - 1.5)],
                stroke,
            );
        } else {
            painter.line_segment(
                [egui::pos2(cx - 1.5, cy - 3.0), egui::pos2(cx + 2.0, cy)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(cx + 2.0, cy), egui::pos2(cx - 1.5, cy + 3.0)],
                stroke,
            );
        }
        x += 14.0;
    } else {
        x += 4.0;
    }

    // Optional right-aligned badge
    let mut right_edge = rect.max.x - 6.0;
    if let Some((b_text, b_col)) = badge {
        let galley =
            painter.layout_no_wrap(b_text.to_string(), FontId::new(11.5, bold_family()), b_col);
        let bw = galley.size().x + 12.0;
        let bh = 18.0;
        let b_rect = egui::Rect::from_min_size(
            egui::pos2(right_edge - bw, cy - bh / 2.0),
            Vec2::new(bw, bh),
        );
        painter.rect_filled(b_rect, CornerRadius::same(9), b_col.linear_multiply(0.18));
        painter.galley(
            egui::pos2(b_rect.min.x + 6.0, cy - galley.size().y / 2.0),
            galley,
            b_col,
        );
        right_edge = b_rect.min.x - 6.0;
    }

    // Truncated label
    let max_label_w = (right_edge - x).max(20.0);
    let text_col = if selected {
        ACCENT
    } else if is_folder {
        TEXT_PRIMARY
    } else {
        Color32::from_rgb(0xc7, 0xd4, 0xe0)
    };
    let font = if is_folder && depth == 0 {
        FontId::new(14.5, bold_family())
    } else {
        FontId::proportional(14.0)
    };
    let mut job = egui::text::LayoutJob::single_section(
        label.to_string(),
        egui::TextFormat {
            font_id: font,
            color: text_col,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_label_w,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    painter.galley(egui::pos2(x, cy - galley.size().y / 2.0), galley, text_col);

    resp
}

fn draw_status_icon(ui: &mut egui::Ui, status: &str, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
    let painter = ui.painter();
    let c = rect.center();
    let stroke = Stroke::new(1.8_f32, color);
    match status {
        "passed" => {
            painter.line_segment(
                [egui::pos2(c.x - 4.0, c.y), egui::pos2(c.x - 1.0, c.y + 3.0)],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x - 1.0, c.y + 3.0),
                    egui::pos2(c.x + 4.5, c.y - 3.5),
                ],
                stroke,
            );
        }
        "failed" => {
            painter.line_segment(
                [
                    egui::pos2(c.x - 3.5, c.y - 3.5),
                    egui::pos2(c.x + 3.5, c.y + 3.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(c.x + 3.5, c.y - 3.5),
                    egui::pos2(c.x - 3.5, c.y + 3.5),
                ],
                stroke,
            );
        }
        _ => {
            painter.circle_filled(c, 3.0, color);
        }
    }
}

fn status_pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    Frame::NONE
        .fill(color.linear_multiply(0.18))
        .stroke(Stroke::new(1.0_f32, color))
        .inner_margin(Margin::symmetric(8, 2))
        .corner_radius(CornerRadius::same(10))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .color(color)
                    .font(FontId::new(10.5, bold_family())),
            );
        });
}

fn metric_card(ui: &mut egui::Ui, label: &str, value: &str, accent: Color32) {
    Frame::NONE
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .inner_margin(Margin::symmetric(12, 7))
        .corner_radius(CornerRadius::same(6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(label).color(TEXT_MUTED).size(10.5));
                ui.label(
                    RichText::new(value)
                        .color(accent)
                        .font(FontId::new(14.0, bold_family())),
                );
            });
        });
}
