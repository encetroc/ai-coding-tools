use anyhow::{Context, Result, bail, ensure};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn print_migrate_help() {
    println!(
        "\
rig migrate · state-based, idempotent repo migration checker
  rig migrate [PROJECT_DIR] [--check] [--apply]

Inspects PROJECT_DIR (default: current directory) for outdated rig conventions:
  - Legacy devcheck / devprotocol references in Cargo.toml and AGENTS.md (manual review)
  - Outdated rig-bridge feature `features = [\"desktop\"]` -> `[\"desktop-egui\"]`
  - Outdated `rig_bridge::desktop::` imports -> `rig_bridge::desktop_egui::`
  - Outdated `rig:desktop` rows in GLOSSARY-MAP.md -> `rig:desktop-egui`
  - Missing `.scratch/_feedback/` or `.scratch/<app>/issues/archive/` directories

Options:
  --check   Read-only check mode (default)
  --apply   Apply safe mechanical fixes and report remaining manual items"
    );
}

enum FixAction {
    CreateDir {
        path: PathBuf,
        rel: String,
        desc: String,
    },
    RewriteFile {
        path: PathBuf,
        rel: String,
        desc: String,
        new_content: String,
    },
}

struct ManualNote {
    rel: String,
    desc: String,
}

fn rel_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// Replaces bare `rig:desktop` tokens (not already `rig:desktop-egui` or another
/// hyphenated suffix) with `rig:desktop-egui`.
fn replace_glossary_desktop_app_type(content: &str) -> (String, usize) {
    let needle = "rig:desktop";
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    let mut count = 0usize;

    while let Some(idx) = rest.find(needle) {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + needle.len()..];
        let next_char = after.chars().next();
        let is_bare =
            !matches!(next_char, Some(c) if c == '-' || c.is_ascii_alphanumeric() || c == '_');
        if is_bare {
            out.push_str("rig:desktop-egui");
            count += 1;
        } else {
            out.push_str(needle);
        }
        rest = after;
    }
    out.push_str(rest);
    (out, count)
}

/// Rewrites `rig-bridge` `features = ["desktop"]` (inline or under a
/// `[dependencies.rig-bridge]` / `[workspace.dependencies.rig-bridge]` table)
/// to `features = ["desktop-egui"]`.
fn migrate_cargo_toml(content: &str) -> (String, usize) {
    let mut out = String::with_capacity(content.len());
    let mut count = 0usize;
    let mut in_rig_bridge_table = false;

    for segment in content.split_inclusive('\n') {
        let trimmed = segment.trim();
        if trimmed.starts_with('[') && !trimmed.starts_with("[[") {
            in_rig_bridge_table = trimmed == "[dependencies.rig-bridge]"
                || trimmed == "[dev-dependencies.rig-bridge]"
                || trimmed == "[workspace.dependencies.rig-bridge]";
        }

        let is_inline_rig_bridge = trimmed.contains("rig-bridge") && trimmed.contains("features");
        let is_table_features = in_rig_bridge_table && trimmed.starts_with("features");

        if (is_inline_rig_bridge || is_table_features) && segment.contains("\"desktop\"") {
            let replaced = segment.replace("\"desktop\"", "\"desktop-egui\"");
            if replaced != segment {
                count += 1;
            }
            out.push_str(&replaced);
        } else {
            out.push_str(segment);
        }
    }

    (out, count)
}

fn migrate_rust_source(content: &str) -> (String, usize) {
    let count = content.matches("rig_bridge::desktop::").count();
    if count == 0 {
        return (content.to_string(), 0);
    }
    (
        content.replace("rig_bridge::desktop::", "rig_bridge::desktop_egui::"),
        count,
    )
}

fn contains_legacy_tokens(content: &str) -> Vec<&'static str> {
    let lower = content.to_ascii_lowercase();
    let mut found = Vec::new();
    if lower.contains("devcheck") {
        found.push("devcheck");
    }
    if lower.contains("devprotocol") {
        found.push("devprotocol");
    }
    found
}

fn should_skip_dir(root: &Path, path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if matches!(name, ".git" | "target" | "node_modules") {
        return true;
    }
    if name == "verification"
        && let Ok(rel) = path.strip_prefix(root)
    {
        let comps: Vec<_> = rel.components().collect();
        if comps.len() == 3 && comps[0].as_os_str() == ".scratch" {
            return true;
        }
    }
    false
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .with_context(|| format!("read {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();

    for path in entries {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if !should_skip_dir(root, &path) {
                collect_files(root, &path, out)?;
            }
        } else if meta.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

pub fn run_migrate(args: &[String]) -> Result<()> {
    let mut project_arg: Option<String> = None;
    let mut apply = false;
    let mut explicit_check = false;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print_migrate_help();
                return Ok(());
            }
            "--apply" => apply = true,
            "--check" => explicit_check = true,
            s if s.starts_with('-') => bail!("Unexpected option for `rig migrate`: {s}"),
            s => {
                ensure!(
                    project_arg.is_none(),
                    "Unexpected extra argument for `rig migrate`: {s}"
                );
                project_arg = Some(s.to_string());
            }
        }
    }

    ensure!(
        !(apply && explicit_check),
        "Choose either --check or --apply, not both."
    );

    let target = match project_arg {
        Some(p) => PathBuf::from(p),
        None => env::current_dir().context("resolve current directory")?,
    };
    ensure!(
        target.is_dir(),
        "Project directory does not exist: {}",
        target.display()
    );
    let root =
        fs::canonicalize(&target).with_context(|| format!("canonicalize {}", target.display()))?;

    let mut fixes: Vec<FixAction> = Vec::new();
    let mut manuals: Vec<ManualNote> = Vec::new();

    // 1. GLOSSARY-MAP.md
    let glossary_map = root.join("GLOSSARY-MAP.md");
    if glossary_map.is_file() {
        let content = fs::read_to_string(&glossary_map)
            .with_context(|| format!("read {}", glossary_map.display()))?;
        let (updated, count) = replace_glossary_desktop_app_type(&content);
        if count > 0 {
            fixes.push(FixAction::RewriteFile {
                rel: rel_display(&root, &glossary_map),
                path: glossary_map,
                desc: format!("update {count} `rig:desktop` row(s) to `rig:desktop-egui`"),
                new_content: updated,
            });
        }
    }

    // 2. Walk Cargo.toml, AGENTS.md, and .rs files.
    let mut files = Vec::new();
    collect_files(&root, &root, &mut files)?;

    for path in files {
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let ext = path.extension().and_then(|e| e.to_str());

        if file_name == "Cargo.toml" {
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let rel = rel_display(&root, &path);
            let (updated, count) = migrate_cargo_toml(&content);
            if count > 0 {
                fixes.push(FixAction::RewriteFile {
                    path: path.clone(),
                    rel: rel.clone(),
                    desc: format!(
                        "update {count} `rig-bridge` feature(s) from `\"desktop\"` to `\"desktop-egui\"`"
                    ),
                    new_content: updated,
                });
            }
            let legacy = contains_legacy_tokens(&content);
            if !legacy.is_empty() {
                manuals.push(ManualNote {
                    rel,
                    desc: format!(
                        "contains legacy {} reference(s) (review and migrate to rig-verify / rig-bridge)",
                        legacy.join("/")
                    ),
                });
            }
        } else if file_name == "AGENTS.md" {
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let legacy = contains_legacy_tokens(&content);
            if !legacy.is_empty() {
                manuals.push(ManualNote {
                    rel: rel_display(&root, &path),
                    desc: format!(
                        "contains legacy {} reference(s) (update prose manually)",
                        legacy.join("/")
                    ),
                });
            }
        } else if ext == Some("rs") {
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let (updated, count) = migrate_rust_source(&content);
            if count > 0 {
                fixes.push(FixAction::RewriteFile {
                    rel: rel_display(&root, &path),
                    path,
                    desc: format!(
                        "update {count} `rig_bridge::desktop::` reference(s) to `rig_bridge::desktop_egui::`"
                    ),
                    new_content: updated,
                });
            }
        }
    }

    // 3. Scaffolding directories for existing rig monorepos.
    let scratch_dir = root.join(".scratch");
    if scratch_dir.is_dir() || root.join("GLOSSARY-MAP.md").is_file() {
        let feedback_dir = scratch_dir.join("_feedback");
        if !feedback_dir.exists() {
            fixes.push(FixAction::CreateDir {
                rel: ".scratch/_feedback/".to_string(),
                path: feedback_dir,
                desc: "create missing `.scratch/_feedback/` directory".to_string(),
            });
        }

        if scratch_dir.is_dir() {
            let mut app_dirs: Vec<PathBuf> = fs::read_dir(&scratch_dir)?
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_dir())
                .collect();
            app_dirs.sort();

            for app_dir in app_dirs {
                let Some(name) = app_dir.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name == "_feedback" || name.starts_with('.') {
                    continue;
                }
                let looks_like_app = app_dir.join("issues").is_dir()
                    || app_dir.join("roadmap.md").is_file()
                    || app_dir.join("GLOSSARY.md").is_file()
                    || app_dir.join("inbox.md").is_file();
                if looks_like_app {
                    let archive_dir = app_dir.join("issues/archive");
                    if !archive_dir.exists() {
                        fixes.push(FixAction::CreateDir {
                            rel: format!(".scratch/{name}/issues/archive/"),
                            path: archive_dir,
                            desc: format!(
                                "create missing `.scratch/{name}/issues/archive/` directory"
                            ),
                        });
                    }
                }
            }
        }
    }

    if fixes.is_empty() && manuals.is_empty() {
        println!("Clean: no migration issues detected in {}.", root.display());
        return Ok(());
    }

    if apply {
        for fix in &fixes {
            match fix {
                FixAction::CreateDir { path, rel, desc } => {
                    fs::create_dir_all(path)
                        .with_context(|| format!("create {}", path.display()))?;
                    println!("[applied] {rel}: {desc}");
                }
                FixAction::RewriteFile {
                    path,
                    rel,
                    desc,
                    new_content,
                } => {
                    fs::write(path, new_content)
                        .with_context(|| format!("write {}", path.display()))?;
                    println!("[applied] {rel}: {desc}");
                }
            }
        }
        for note in &manuals {
            println!("[manual] {}: {}", note.rel, note.desc);
        }
        println!(
            "Applied {} mechanical fix(es); {} manual review item(s) remaining.",
            fixes.len(),
            manuals.len()
        );
    } else {
        for fix in &fixes {
            let (rel, desc) = match fix {
                FixAction::CreateDir { rel, desc, .. } => (rel, desc),
                FixAction::RewriteFile { rel, desc, .. } => (rel, desc),
            };
            println!("[fixable] {rel}: {desc}");
        }
        for note in &manuals {
            println!("[manual] {}: {}", note.rel, note.desc);
        }
        if fixes.is_empty() {
            println!(
                "No mechanical drift detected ({} manual review item(s) remaining).",
                manuals.len()
            );
        } else {
            println!(
                "Found {} fixable item(s) and {} manual review item(s). Re-run with --apply to apply safe mechanical fixes.",
                fixes.len(),
                manuals.len()
            );
        }
    }

    Ok(())
}
