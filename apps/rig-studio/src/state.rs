use crate::model::atomic_write_string;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAX_RECENT_REPOS: usize = 16;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum PersistedSelection {
    #[default]
    Overview,
    FeedbackFolder,
    FeedbackFile(PathBuf),
    AppRoadmap(String),
    AppInbox(String),
    AppGlossary(String),
    AppTicket {
        app: String,
        path: PathBuf,
    },
    AppVerificationRun {
        app: String,
        dir: PathBuf,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersistedRepoView {
    #[serde(default)]
    pub selected: PersistedSelection,
    #[serde(default)]
    pub expanded_nodes: Vec<String>,
    #[serde(default)]
    pub show_raw_html: bool,
    #[serde(default)]
    pub step_filter: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionState {
    pub open_repos: Vec<PathBuf>,
    pub active_repo: Option<PathBuf>,
    pub recent_repos: Vec<PathBuf>,
    #[serde(default)]
    pub repo_views: BTreeMap<PathBuf, PersistedRepoView>,
}

/// Resolves the state directory, honoring `RIG_STUDIO_STATE_DIR` for isolated tests.
pub fn default_state_dir() -> PathBuf {
    if let Some(override_dir) = env::var_os("RIG_STUDIO_STATE_DIR") {
        if !override_dir.is_empty() {
            return PathBuf::from(override_dir);
        }
    }
    if let Some(xdg_state) = env::var_os("XDG_STATE_HOME") {
        if !xdg_state.is_empty() {
            return PathBuf::from(xdg_state).join("rig-studio");
        }
    }
    if let Some(home) = env::var_os("HOME") {
        if !home.is_empty() {
            return PathBuf::from(home).join(".local/state/rig-studio");
        }
    }
    PathBuf::from("/tmp/rig-studio-state")
}

impl SessionState {
    pub fn load(state_dir: &Path) -> Self {
        let path = state_dir.join("session.json");
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut state: Self = serde_json::from_str(&raw).unwrap_or_default();
        state.open_repos.retain(|p| p.is_dir());
        state.recent_repos.retain(|p| p.is_dir());
        state.repo_views.retain(|p, _| p.is_dir());
        if let Some(active) = &state.active_repo {
            if !state.open_repos.contains(active) {
                state.active_repo = state.open_repos.first().cloned();
            }
        }
        state
    }

    pub fn save(&self, state_dir: &Path) -> io::Result<()> {
        fs::create_dir_all(state_dir)?;
        let path = state_dir.join("session.json");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        atomic_write_string(&path, &format!("{json}\n"))
    }

    /// Adds `repo` to `open_repos` (deduplicating by canonical path), records it
    /// at the front of `recent_repos`, and makes it `active_repo`.
    pub fn open_repo(&mut self, repo: &Path) {
        let canon = fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
        if !self.open_repos.contains(&canon) {
            self.open_repos.push(canon.clone());
        }
        self.active_repo = Some(canon.clone());
        self.recent_repos.retain(|p| p != &canon);
        self.recent_repos.insert(0, canon);
        self.recent_repos.truncate(MAX_RECENT_REPOS);
    }

    pub fn close_repo(&mut self, repo: &Path) {
        let canon = fs::canonicalize(repo).unwrap_or_else(|_| repo.to_path_buf());
        if let Some(idx) = self.open_repos.iter().position(|p| p == &canon) {
            self.open_repos.remove(idx);
            if self.active_repo.as_deref() == Some(canon.as_path()) {
                self.active_repo = if idx < self.open_repos.len() {
                    Some(self.open_repos[idx].clone())
                } else {
                    self.open_repos.last().cloned()
                };
            }
        }
    }
}
