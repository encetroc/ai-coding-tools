use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoData {
    pub root: PathBuf,
    pub name: String,
    pub glossary_map_path: PathBuf,
    pub glossary_map_content: String,
    pub apps: Vec<AppData>,
    pub feedback: Vec<FeedbackItem>,
    pub archived_feedback: Vec<FeedbackItem>,
    pub fingerprint: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppData {
    pub slug: String,
    pub app_type: String,
    pub source: String,
    pub planning_rel: String,
    pub planning_dir: PathBuf,
    pub glossary_path: PathBuf,
    pub tests: String,
    pub roadmap_path: PathBuf,
    pub roadmap_content: Option<String>,
    pub inbox_path: PathBuf,
    pub inbox_content: Option<String>,
    pub glossary_content: Option<String>,
    pub active_tickets: Vec<TicketData>,
    pub archived_tickets: Vec<TicketData>,
    pub verification_runs: Vec<VerificationRun>,
}

impl AppData {
    pub fn verify_count(&self) -> usize {
        self.active_tickets
            .iter()
            .filter(|t| t.status == "verify")
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketData {
    pub path: PathBuf,
    pub file_stem: String,
    pub id: String,
    pub app: String,
    pub status: String,
    pub outcome: String,
    pub blocked_by: Vec<String>,
    pub title: String,
    pub archived: bool,
    pub content: String,
    pub manual_items: Vec<ChecklistItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    pub index: usize,
    pub line_idx: usize,
    pub checked: bool,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedbackItem {
    pub path: PathBuf,
    pub file_name: String,
    pub title: String,
    pub archived: bool,
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationRun {
    pub ticket_stem: String,
    pub run_id: String,
    pub dir: PathBuf,
    pub report_html: Option<PathBuf>,
    pub results_json: Option<PathBuf>,
    pub status: Option<String>,
    pub goal: Option<String>,
    pub png_files: Vec<PathBuf>,
}

/// Resolves a launch directory upward to a `rig`-compatible monorepo root.
///
/// A directory is recognized as a `rig` monorepo root if it directly contains
/// `GLOSSARY-MAP.md` (whether or not `.git` is present, or at a `.git` root
/// containing `GLOSSARY-MAP.md`).
pub fn resolve_repo_root(start: &Path) -> Option<PathBuf> {
    let base = if start.is_file() {
        start.parent()?
    } else {
        start
    };
    let canon = fs::canonicalize(base).ok()?;
    let mut cur = canon.as_path();
    loop {
        if cur.join("GLOSSARY-MAP.md").is_file() {
            return Some(cur.to_path_buf());
        }
        // If we hit a `.git` directory/file without GLOSSARY-MAP.md, stop walking
        // past this git repository boundary so we don't accidentally pick an
        // unrelated ancestor directory.
        if cur.join(".git").exists() {
            return None;
        }
        cur = cur.parent()?;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlossaryMapRow {
    pub slug: String,
    pub app_type: String,
    pub source: String,
    pub planning: String,
    pub glossary: String,
    pub tests: String,
}

fn clean_cell(raw: &str) -> String {
    raw.trim().trim_matches('`').trim().to_string()
}

pub fn parse_glossary_map(content: &str) -> Vec<GlossaryMapRow> {
    let mut rows = Vec::new();
    let mut header_seen = false;
    let mut sep_seen = false;

    for line in content.lines() {
        let trimmed = line.trim();
        if !trimmed.starts_with('|') {
            continue;
        }
        let cells: Vec<&str> = trimmed
            .trim_matches('|')
            .split('|')
            .map(str::trim)
            .collect();
        if cells.len() < 5 {
            continue;
        }
        if !header_seen {
            header_seen = true;
            continue;
        }
        if !sep_seen {
            if cells
                .iter()
                .all(|c| c.chars().all(|ch| ch == '-' || ch == ':' || ch == ' '))
            {
                sep_seen = true;
                continue;
            }
            sep_seen = true;
        }
        let slug = clean_cell(cells[0]);
        if slug.is_empty() {
            continue;
        }
        rows.push(GlossaryMapRow {
            slug,
            app_type: clean_cell(cells[1]),
            source: clean_cell(cells[2]),
            planning: clean_cell(cells[3]),
            glossary: clean_cell(cells[4]),
            tests: cells.get(5).map(|c| clean_cell(c)).unwrap_or_default(),
        });
    }
    rows
}

fn read_opt_string(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn extract_heading(content: &str, fallback: &str) -> String {
    for line in content.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("# ") {
            let title = rest.trim();
            if !title.is_empty() {
                return title.to_string();
            }
        }
    }
    fallback.to_string()
}

#[derive(Debug, Default)]
struct Frontmatter {
    id: String,
    app: String,
    status: String,
    outcome: String,
    blocked_by: Vec<String>,
}

fn parse_frontmatter(content: &str) -> Frontmatter {
    let mut fm = Frontmatter::default();
    let mut lines = content.lines();
    if lines.next().map(str::trim) != Some("---") {
        return fm;
    }
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if let Some((key, val)) = trimmed.split_once(':') {
            let key = key.trim();
            let val = val.trim().trim_matches('"').trim_matches('\'');
            match key {
                "id" => fm.id = val.to_string(),
                "app" => fm.app = val.to_string(),
                "status" => fm.status = val.to_string(),
                "outcome" => fm.outcome = val.to_string(),
                "blocked_by" => {
                    let inner = val.trim_start_matches('[').trim_end_matches(']').trim();
                    if !inner.is_empty() {
                        fm.blocked_by = inner
                            .split(',')
                            .map(|s| s.trim().trim_matches('"').trim_matches('\'').to_string())
                            .filter(|s| !s.is_empty())
                            .collect();
                    }
                }
                _ => {}
            }
        }
    }
    fm
}

/// Extracts checkbox items (`- [ ]` / `- [x]`) under `## Manual verification`.
/// Falls back to any top-level checkbox items in the manual verification section.
pub fn parse_manual_checklist(content: &str) -> Vec<ChecklistItem> {
    let mut in_manual = false;
    let mut items = Vec::new();
    for (line_idx, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(heading) = trimmed.strip_prefix("## ") {
            in_manual = heading.trim().eq_ignore_ascii_case("Manual verification");
            continue;
        }
        if !in_manual {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- [ ] ") {
            items.push(ChecklistItem {
                index: items.len(),
                line_idx,
                checked: false,
                text: rest.to_string(),
            });
        } else if let Some(rest) = trimmed
            .strip_prefix("- [x] ")
            .or_else(|| trimmed.strip_prefix("- [X] "))
        {
            items.push(ChecklistItem {
                index: items.len(),
                line_idx,
                checked: true,
                text: rest.to_string(),
            });
        }
    }
    items
}

fn load_tickets_in_dir(dir: &Path, archived: bool) -> Vec<TicketData> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut tickets = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let file_stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("ticket")
            .to_string();
        let fm = parse_frontmatter(&content);
        let title = extract_heading(&content, &file_stem);
        let manual_items = parse_manual_checklist(&content);
        tickets.push(TicketData {
            path,
            file_stem: file_stem.clone(),
            id: if fm.id.is_empty() { file_stem } else { fm.id },
            app: fm.app,
            status: if fm.status.is_empty() {
                if archived {
                    "done".into()
                } else {
                    "ready".into()
                }
            } else {
                fm.status
            },
            outcome: fm.outcome,
            blocked_by: fm.blocked_by,
            title,
            archived,
            content,
            manual_items,
        });
    }

    tickets.sort_by(|a, b| {
        status_rank(&a.status)
            .cmp(&status_rank(&b.status))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.file_stem.cmp(&b.file_stem))
    });
    tickets
}

fn status_rank(status: &str) -> u8 {
    match status {
        "verify" => 0,
        "ready" => 1,
        "done" => 2,
        _ => 3,
    }
}

fn load_verification_runs(planning_dir: &Path) -> Vec<VerificationRun> {
    let ver_root = planning_dir.join("verification");
    let Ok(ticket_dirs) = fs::read_dir(&ver_root) else {
        return Vec::new();
    };
    let mut runs = Vec::new();
    for ticket_entry in ticket_dirs.flatten() {
        let ticket_path = ticket_entry.path();
        if !ticket_path.is_dir() {
            continue;
        }
        let ticket_stem = ticket_entry.file_name().to_string_lossy().to_string();
        let Ok(run_dirs) = fs::read_dir(&ticket_path) else {
            continue;
        };
        for run_entry in run_dirs.flatten() {
            let run_path = run_entry.path();
            if !run_path.is_dir() {
                continue;
            }
            let run_id = run_entry.file_name().to_string_lossy().to_string();
            let report_html = run_path.join("report.html");
            let results_json = run_path.join("results.json");
            let report_html = report_html.is_file().then_some(report_html);
            let results_json = results_json.is_file().then_some(results_json);
            if report_html.is_none() && results_json.is_none() {
                continue;
            }
            let (status, goal) = results_json
                .as_deref()
                .and_then(|p| fs::read_to_string(p).ok())
                .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                .map(|v| {
                    let status = v.get("status").and_then(|x| x.as_str()).map(String::from);
                    let goal = v
                        .get("plan")
                        .and_then(|p| p.get("goal"))
                        .and_then(|x| x.as_str())
                        .map(String::from);
                    (status, goal)
                })
                .unwrap_or((None, None));

            let mut png_files = Vec::new();
            if let Ok(files) = fs::read_dir(&run_path) {
                for f in files.flatten() {
                    let p = f.path();
                    if p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("png") {
                        png_files.push(p);
                    }
                }
            }
            png_files.sort();

            runs.push(VerificationRun {
                ticket_stem: ticket_stem.clone(),
                run_id,
                dir: run_path,
                report_html,
                results_json,
                status,
                goal,
                png_files,
            });
        }
    }
    // Newest run_id first within ticket_stem
    runs.sort_by(|a, b| {
        b.ticket_stem
            .cmp(&a.ticket_stem)
            .then_with(|| b.run_id.cmp(&a.run_id))
    });
    runs
}

fn load_feedback_dir(dir: &Path, archived: bool) -> Vec<FeedbackItem> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("md") {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let file_name = entry.file_name().to_string_lossy().to_string();
        let title = extract_heading(&content, &file_name);
        items.push(FeedbackItem {
            path,
            file_name,
            title,
            archived,
            content,
        });
    }
    items.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    items
}

pub fn compute_repo_fingerprint(root: &Path) -> u64 {
    let mut entries: BTreeMap<PathBuf, (u64, u128)> = BTreeMap::new();
    let gm = root.join("GLOSSARY-MAP.md");
    if let Ok(meta) = fs::metadata(&gm) {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        entries.insert(gm, (meta.len(), mtime));
    }

    let scratch = root.join(".scratch");
    if scratch.is_dir() {
        let mut stack = vec![scratch];
        while let Some(dir) = stack.pop() {
            if let Ok(rd) = fs::read_dir(&dir) {
                for entry in rd.flatten() {
                    let path = entry.path();
                    if let Ok(meta) = entry.metadata() {
                        if meta.is_dir() {
                            stack.push(path);
                        } else if meta.is_file() {
                            let mtime = meta
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                                .map(|d| d.as_nanos())
                                .unwrap_or(0);
                            entries.insert(path, (meta.len(), mtime));
                        }
                    }
                }
            }
        }
    }

    // FNV-1a 64-bit hash over sorted (path, len, mtime)
    let mut hash: u64 = 0xcbf29ce484222325;
    for (path, (len, mtime)) in entries {
        for b in path.to_string_lossy().as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        for b in len.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        for b in mtime.to_le_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    hash
}

pub fn load_repo(root: &Path) -> io::Result<RepoData> {
    let canon = fs::canonicalize(root)?;
    let name = canon
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("repo")
        .to_string();
    let glossary_map_path = canon.join("GLOSSARY-MAP.md");
    let glossary_map_content = fs::read_to_string(&glossary_map_path)?;
    let rows = parse_glossary_map(&glossary_map_content);

    let mut apps = Vec::with_capacity(rows.len());
    for row in rows {
        let planning_dir = canon.join(row.planning.trim_end_matches('/'));
        let glossary_path = if row.glossary.is_empty() {
            planning_dir.join("GLOSSARY.md")
        } else {
            canon.join(&row.glossary)
        };
        let roadmap_path = planning_dir.join("roadmap.md");
        let inbox_path = planning_dir.join("inbox.md");

        let active_tickets = load_tickets_in_dir(&planning_dir.join("issues"), false);
        let archived_tickets = load_tickets_in_dir(&planning_dir.join("issues/archive"), true);
        let verification_runs = load_verification_runs(&planning_dir);

        apps.push(AppData {
            slug: row.slug,
            app_type: row.app_type,
            source: row.source,
            planning_rel: row.planning,
            planning_dir,
            roadmap_content: read_opt_string(&roadmap_path),
            inbox_content: read_opt_string(&inbox_path),
            glossary_content: read_opt_string(&glossary_path),
            roadmap_path,
            inbox_path,
            glossary_path,
            tests: row.tests,
            active_tickets,
            archived_tickets,
            verification_runs,
        });
    }

    let feedback_dir = canon.join(".scratch/_feedback");
    let feedback = load_feedback_dir(&feedback_dir, false);
    let archived_feedback = load_feedback_dir(&feedback_dir.join("archive"), true);
    let fingerprint = compute_repo_fingerprint(&canon);

    Ok(RepoData {
        root: canon,
        name,
        glossary_map_path,
        glossary_map_content,
        apps,
        feedback,
        archived_feedback,
        fingerprint,
    })
}

pub fn atomic_write_string(path: &Path, content: &str) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no parent"))?;
    fs::create_dir_all(parent)?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("tmp");
    let tmp = parent.join(format!(".{file_name}.tmp.{}.{nanos}", std::process::id()));
    fs::write(&tmp, content)?;
    if let Err(err) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// Toggles the `checkbox_index`-th Markdown tasklist checkbox (`- [ ]` / `- [x]`)
/// anywhere in `md_path` (ignoring fenced code blocks) and writes atomically.
pub fn toggle_markdown_checkbox(md_path: &Path, checkbox_index: usize) -> io::Result<bool> {
    let content = fs::read_to_string(md_path)?;
    let trailing_newline = content.ends_with('\n');
    let mut lines: Vec<String> = content.lines().map(String::from).collect();
    let mut in_fence = false;
    let mut seen = 0usize;

    for line in &mut lines {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let is_unchecked = trimmed.starts_with("- [ ] ") || trimmed.starts_with("* [ ] ");
        let is_checked = trimmed.starts_with("- [x] ")
            || trimmed.starts_with("- [X] ")
            || trimmed.starts_with("* [x] ")
            || trimmed.starts_with("* [X] ");
        if !is_unchecked && !is_checked {
            continue;
        }
        if seen == checkbox_index {
            let new_checked = is_unchecked;
            if is_unchecked {
                if trimmed.starts_with("- [ ] ") {
                    *line = line.replacen("- [ ] ", "- [x] ", 1);
                } else {
                    *line = line.replacen("* [ ] ", "* [x] ", 1);
                }
            } else if trimmed.starts_with("- [x] ") {
                *line = line.replacen("- [x] ", "- [ ] ", 1);
            } else if trimmed.starts_with("- [X] ") {
                *line = line.replacen("- [X] ", "- [ ] ", 1);
            } else if trimmed.starts_with("* [x] ") {
                *line = line.replacen("* [x] ", "* [ ] ", 1);
            } else {
                *line = line.replacen("* [X] ", "* [ ] ", 1);
            }
            let mut out = lines.join("\n");
            if trailing_newline {
                out.push('\n');
            }
            atomic_write_string(md_path, &out)?;
            return Ok(new_checked);
        }
        seen += 1;
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("markdown checkbox {checkbox_index} not found"),
    ))
}

/// Toggles the `item_index`-th checkbox under `## Manual verification` in a ticket file.
pub fn toggle_manual_checklist_item(ticket_path: &Path, item_index: usize) -> io::Result<bool> {
    let content = fs::read_to_string(ticket_path)?;
    let items = parse_manual_checklist(&content);
    let target = items.get(item_index).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("manual checklist item {item_index} not found"),
        )
    })?;

    let trailing_newline = content.ends_with('\n');
    let mut lines: Vec<String> = content.lines().map(String::from).collect();
    let line = &lines[target.line_idx];
    let new_checked = !target.checked;
    let updated = if target.checked {
        if line.contains("- [x] ") {
            line.replacen("- [x] ", "- [ ] ", 1)
        } else {
            line.replacen("- [X] ", "- [ ] ", 1)
        }
    } else {
        line.replacen("- [ ] ", "- [x] ", 1)
    };
    lines[target.line_idx] = updated;

    let mut out = lines.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    atomic_write_string(ticket_path, &out)?;
    Ok(new_checked)
}

fn rewrite_ticket_status(content: &str, new_status: &str) -> String {
    let trailing_newline = content.ends_with('\n');
    let mut lines: Vec<String> = content.lines().map(String::from).collect();
    let mut in_fm = false;
    let mut fm_done = false;
    let mut fm_updated = false;

    for (idx, line) in lines.iter_mut().enumerate() {
        let trimmed = line.trim();
        if idx == 0 && trimmed == "---" {
            in_fm = true;
            continue;
        }
        if in_fm {
            if trimmed == "---" {
                in_fm = false;
                fm_done = true;
                continue;
            }
            if trimmed.starts_with("status:") {
                *line = format!("status: {new_status}");
                fm_updated = true;
            }
            continue;
        }
        if fm_done && trimmed.starts_with("- **Status:**") {
            *line = format!("- **Status:** `{new_status}`");
            break;
        }
    }

    if !fm_updated && lines.first().map(|s| s.trim()) == Some("---") {
        // Insert status line right before closing `---`
        if let Some(end_idx) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            lines.insert(end_idx + 1, format!("status: {new_status}"));
        }
    }

    let mut out = lines.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    out
}

/// Marks a ticket `status: done` and moves it to `issues/archive/<filename>`.
pub fn accept_ticket(ticket_path: &Path) -> io::Result<PathBuf> {
    let content = fs::read_to_string(ticket_path)?;
    let updated = rewrite_ticket_status(&content, "done");
    let file_name = ticket_path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing filename"))?;
    let parent = ticket_path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent dir"))?;

    let archive_dir = if parent.file_name().and_then(|s| s.to_str()) == Some("archive") {
        parent.to_path_buf()
    } else {
        parent.join("archive")
    };
    fs::create_dir_all(&archive_dir)?;
    let dest = archive_dir.join(file_name);

    atomic_write_string(&dest, &updated)?;
    if dest != ticket_path {
        fs::remove_file(ticket_path)?;
    }
    Ok(dest)
}

/// Marks a ticket `status: ready` and moves it out of `issues/archive/` back to `issues/` if archived.
pub fn reopen_ticket(ticket_path: &Path) -> io::Result<PathBuf> {
    let content = fs::read_to_string(ticket_path)?;
    let updated = rewrite_ticket_status(&content, "ready");
    let file_name = ticket_path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing filename"))?;
    let parent = ticket_path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent dir"))?;

    let dest = if parent.file_name().and_then(|s| s.to_str()) == Some("archive") {
        let issues_dir = parent
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing issues dir"))?;
        issues_dir.join(file_name)
    } else {
        ticket_path.to_path_buf()
    };

    atomic_write_string(&dest, &updated)?;
    if dest != ticket_path {
        fs::remove_file(ticket_path)?;
    }
    Ok(dest)
}

/// Appends a bullet item to `.scratch/<app>/inbox.md`, creating it if absent.
pub fn append_inbox_item(inbox_path: &Path, text: &str) -> io::Result<()> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "inbox item cannot be empty",
        ));
    }
    let mut content = fs::read_to_string(inbox_path).unwrap_or_else(|_| "# Inbox\n".to_string());
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    content.push_str("- ");
    content.push_str(trimmed);
    content.push('\n');
    atomic_write_string(inbox_path, &content)
}

/// Archives a `.scratch/_feedback/<file>.md` entry into `.scratch/_feedback/archive/<file>.md`.
pub fn archive_feedback_item(feedback_path: &Path) -> io::Result<PathBuf> {
    let file_name = feedback_path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing filename"))?;
    let parent = feedback_path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent dir"))?;
    let archive_dir = parent.join("archive");
    fs::create_dir_all(&archive_dir)?;
    let dest = archive_dir.join(file_name);
    let content = fs::read_to_string(feedback_path)?;
    atomic_write_string(&dest, &content)?;
    fs::remove_file(feedback_path)?;
    Ok(dest)
}

/// Launches `$VISUAL`, `$EDITOR`, or `xdg-open` for the given file path.
pub fn open_in_editor(path: &Path) -> io::Result<String> {
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("EDITOR")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });

    if let Some(cmd_str) = editor {
        let mut parts = cmd_str.split_whitespace();
        let bin = parts.next().unwrap_or("xdg-open");
        let mut cmd = Command::new(bin);
        for arg in parts {
            cmd.arg(arg);
        }
        cmd.arg(path);
        cmd.spawn()?;
        Ok(format!("Opened {} with {}", path.display(), bin))
    } else {
        Command::new("xdg-open").arg(path).spawn()?;
        Ok(format!("Opened {} with xdg-open", path.display()))
    }
}

/// Launches the system browser (`xdg-open`) for the given HTML report path.
pub fn open_in_browser(path: &Path) -> io::Result<String> {
    Command::new("xdg-open").arg(path).spawn()?;
    Ok(format!("Opened {} in browser", path.display()))
}
