use anyhow::{Context, Result, bail, ensure};
use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn print_cleanup_help() {
    println!(
        "\
rig cleanup · remove legacy and versioned rig/devcheck artifacts
  rig cleanup [--dry-run] [--bin-dir DIR] [--state-dir DIR] [--source DIR]

Removes:
  - devcheck, devcheck.previous, devcheck-* in BIN_DIR (default: ~/.local/bin)
  - rig-verify.previous and versioned rig-verify-* in BIN_DIR
    (materializing a rig-verify symlink into a plain executable first)
  - STATE_DIR/devcheck, STATE_DIR/ai-coding-tools, and STATE_DIR/rig/backup.* (default: ~/.local/state)
  - Legacy SOURCE/tools/rig-verify/dist or SOURCE/crates/rig-verify/dist if present

Options:
  --dry-run         List what would be removed without modifying anything
  --bin-dir DIR     Override binary directory (default: ~/.local/bin)
  --state-dir DIR   Override state root directory (default: ~/.local/state)
  --source DIR      Override rig checkout directory"
    );
}

fn random_hex(bytes: usize) -> Result<String> {
    let mut buf = vec![0u8; bytes];
    fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    let mut out = String::with_capacity(bytes * 2);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn resolve_saved_source(state_dir: &Path) -> Option<PathBuf> {
    for rel in ["rig/source", "ai-coding-tools/source"] {
        let state_file = state_dir.join(rel);
        if let Ok(raw) = fs::read_to_string(state_file) {
            let trimmed = raw.trim();
            if !trimmed.is_empty() {
                let p = PathBuf::from(trimmed);
                if p.is_dir() {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn materialize_symlink_file(link_path: &Path, target_path: &Path) -> Result<()> {
    let parent = link_path
        .parent()
        .context("rig-verify path has no parent directory")?;
    let tmp = parent.join(format!(
        ".rig-verify.materialize.{}.{}",
        std::process::id(),
        random_hex(4)?
    ));
    let src_meta = fs::metadata(target_path)
        .with_context(|| format!("inspect target {}", target_path.display()))?;
    fs::copy(target_path, &tmp)
        .with_context(|| format!("copy {} to {}", target_path.display(), tmp.display()))?;
    let mode = src_meta.permissions().mode() | 0o755;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(mode))
        .with_context(|| format!("chmod {}", tmp.display()))?;
    fs::rename(&tmp, link_path).with_context(|| {
        let _ = fs::remove_file(&tmp);
        format!("replace {} with plain executable", link_path.display())
    })?;
    Ok(())
}

fn remove_path(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path).with_context(|| format!("inspect {}", path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        fs::remove_file(path).with_context(|| format!("remove {}", path.display()))?;
    } else {
        fs::remove_dir_all(path).with_context(|| format!("remove {}", path.display()))?;
    }
    Ok(())
}

pub fn run_cleanup(args: &[String]) -> Result<()> {
    let mut dry_run = false;
    let mut bin_dir: Option<PathBuf> = None;
    let mut state_dir: Option<PathBuf> = None;
    let mut source_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_cleanup_help();
                return Ok(());
            }
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            "--bin-dir" => {
                let val = args
                    .get(i + 1)
                    .context("Missing directory after --bin-dir")?;
                bin_dir = Some(PathBuf::from(val));
                i += 2;
            }
            "--state-dir" => {
                let val = args
                    .get(i + 1)
                    .context("Missing directory after --state-dir")?;
                state_dir = Some(PathBuf::from(val));
                i += 2;
            }
            "--source" => {
                let val = args
                    .get(i + 1)
                    .context("Missing directory after --source")?;
                source_dir = Some(PathBuf::from(val));
                i += 2;
            }
            other => bail!("Unexpected option for `rig cleanup`: {other}"),
        }
    }

    let home = env::var_os("HOME").map(PathBuf::from);
    let bin_dir = match bin_dir {
        Some(p) => p,
        None => home
            .as_ref()
            .context("Missing HOME directory (or pass --bin-dir)")?
            .join(".local/bin"),
    };
    let state_dir = match state_dir {
        Some(p) => p,
        None => home
            .as_ref()
            .context("Missing HOME directory (or pass --state-dir)")?
            .join(".local/state"),
    };
    let source_dir = match source_dir {
        Some(p) => {
            ensure!(
                p.is_dir(),
                "Source directory does not exist: {}",
                p.display()
            );
            Some(p)
        }
        None => resolve_saved_source(&state_dir),
    };

    let mut materialize_target: Option<(PathBuf, PathBuf)> = None;
    let mut to_remove: Vec<PathBuf> = Vec::new();

    if bin_dir.is_dir() {
        let rv_link = bin_dir.join("rig-verify");
        if let Ok(meta) = fs::symlink_metadata(&rv_link)
            && meta.file_type().is_symlink()
            && let Ok(raw_target) = fs::read_link(&rv_link)
        {
            let resolved = if raw_target.is_absolute() {
                raw_target
            } else {
                bin_dir.join(raw_target)
            };
            let is_versioned = resolved
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("rig-verify-"));
            if is_versioned && resolved.is_file() {
                materialize_target = Some((rv_link, resolved));
            }
        }

        for entry in
            fs::read_dir(&bin_dir).with_context(|| format!("read {}", bin_dir.display()))?
        {
            let entry = entry?;
            let name = entry.file_name();
            let Some(name_str) = name.to_str() else {
                continue;
            };
            let is_legacy = name_str == "devcheck"
                || name_str == "devcheck.previous"
                || name_str.starts_with("devcheck-")
                || name_str == "rig-verify.previous"
                || name_str.starts_with("rig-verify-");
            if is_legacy {
                to_remove.push(entry.path());
            }
        }
    }

    let devcheck_state = state_dir.join("devcheck");
    if fs::symlink_metadata(&devcheck_state).is_ok() {
        to_remove.push(devcheck_state);
    }

    let legacy_state = state_dir.join("ai-coding-tools");
    if fs::symlink_metadata(&legacy_state).is_ok() {
        to_remove.push(legacy_state);
    }

    let rig_state = state_dir.join("rig");
    if rig_state.is_dir() {
        for entry in
            fs::read_dir(&rig_state).with_context(|| format!("read {}", rig_state.display()))?
        {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(name_str) = name.to_str()
                && name_str.starts_with("backup.")
            {
                to_remove.push(entry.path());
            }
        }
    }

    if let Some(src) = &source_dir {
        for rel in ["tools/rig-verify/dist", "crates/rig-verify/dist"] {
            let dist = src.join(rel);
            if fs::symlink_metadata(&dist).is_ok() {
                to_remove.push(dist);
            }
        }
    }

    to_remove.sort();

    if materialize_target.is_none() && to_remove.is_empty() {
        println!("Nothing to clean.");
        return Ok(());
    }

    if dry_run {
        if let Some((link, target)) = &materialize_target {
            println!(
                "[dry-run] materialize {} from {}",
                link.display(),
                target.display()
            );
        }
        for path in &to_remove {
            println!("[dry-run] remove {}", path.display());
        }
        println!("Dry run: {} item(s) would be removed.", to_remove.len());
        return Ok(());
    }

    if let Some((link, target)) = &materialize_target {
        materialize_symlink_file(link, target)?;
        println!("materialized {} from {}", link.display(), target.display());
    }

    for path in &to_remove {
        remove_path(path)?;
        println!("removed {}", path.display());
    }

    println!("Cleaned {} item(s).", to_remove.len());
    Ok(())
}
