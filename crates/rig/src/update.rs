use anyhow::{Context, Result, bail, ensure};
use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

fn print_update_help() {
    println!(
        "\
rig update · rebuild and install rig, rig-verify & rig-studio from the local checkout
  rig update [--source DIR]

Resolves the rig checkout from --source DIR or
~/.local/state/rig/source, rebuilds rig, rig-verify, and rig-studio in release
mode, atomically installs all three as plain executables into ~/.local/bin, updates
the saved source path, and refreshes global skill symlinks in ~/.agents/skills.

Options:
  --source DIR    Path to the rig checkout"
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

fn is_valid_checkout(dir: &Path) -> bool {
    dir.join("Cargo.toml").is_file()
        && dir.join("crates/rig/Cargo.toml").is_file()
        && dir.join("skills/implement/SKILL.md").is_file()
}

fn resolve_checkout(explicit: Option<&str>, home: &Path) -> Result<PathBuf> {
    if let Some(dir) = explicit {
        let p = PathBuf::from(dir);
        ensure!(
            p.is_dir(),
            "Checkout directory does not exist: {}",
            p.display()
        );
        let canon =
            fs::canonicalize(&p).with_context(|| format!("canonicalize {}", p.display()))?;
        ensure!(
            is_valid_checkout(&canon),
            "Directory is not a valid rig checkout (missing Cargo.toml, crates/rig/Cargo.toml, or skills/implement/SKILL.md): {}",
            canon.display()
        );
        return Ok(canon);
    }

    let state_file = home.join(".local/state/rig/source");
    let raw = fs::read_to_string(&state_file).with_context(|| {
        format!(
            "Could not read saved source path at {}. Pass --source DIR or run `./install tools` from the rig checkout.",
            state_file.display()
        )
    })?;
    let trimmed = raw.trim();
    ensure!(
        !trimmed.is_empty(),
        "Saved source path in {} is empty. Pass --source DIR.",
        state_file.display()
    );
    let p = PathBuf::from(trimmed);
    ensure!(
        p.is_dir(),
        "Saved checkout directory does not exist: {}. Pass --source DIR to update it.",
        p.display()
    );
    let canon = fs::canonicalize(&p).with_context(|| format!("canonicalize {}", p.display()))?;
    ensure!(
        is_valid_checkout(&canon),
        "Saved checkout is not a valid rig checkout: {}. Pass --source DIR.",
        canon.display()
    );
    Ok(canon)
}

fn build_binaries(checkout: &Path) -> Result<PathBuf> {
    let offline = Command::new("cargo")
        .current_dir(checkout)
        .args([
            "build",
            "--offline",
            "--locked",
            "--release",
            "--bin",
            "rig",
            "--bin",
            "rig-verify",
            "--bin",
            "rig-studio",
        ])
        .output()
        .context("run cargo build --offline")?;

    if !offline.status.success() {
        let fetch = Command::new("cargo")
            .current_dir(checkout)
            .args(["fetch", "--locked"])
            .status()
            .context("run cargo fetch --locked")?;
        ensure!(fetch.success(), "cargo fetch --locked failed");

        let online = Command::new("cargo")
            .current_dir(checkout)
            .args([
                "build",
                "--locked",
                "--release",
                "--bin",
                "rig",
                "--bin",
                "rig-verify",
                "--bin",
                "rig-studio",
            ])
            .status()
            .context("run cargo build --locked --release")?;
        ensure!(
            online.success(),
            "cargo build --locked --release --bin rig --bin rig-verify --bin rig-studio failed"
        );
    }

    let target_dir = match env::var_os("CARGO_TARGET_DIR") {
        Some(val) if !val.is_empty() => PathBuf::from(val),
        _ => checkout.join("target"),
    };
    let release_dir = target_dir.join("release");
    ensure!(
        release_dir.join("rig").is_file()
            && release_dir.join("rig-verify").is_file()
            && release_dir.join("rig-studio").is_file(),
        "Expected built binaries in {}",
        release_dir.display()
    );
    Ok(release_dir)
}

fn atomic_install_bin(src: &Path, dst_dir: &Path, name: &str) -> Result<PathBuf> {
    let dst = dst_dir.join(name);
    let tmp = dst_dir.join(format!(
        ".{name}.update.{}.{}",
        std::process::id(),
        random_hex(4)?
    ));
    fs::copy(src, &tmp).with_context(|| format!("copy {} to {}", src.display(), tmp.display()))?;
    fs::set_permissions(&tmp, fs::Permissions::from_mode(0o755))
        .with_context(|| format!("chmod {}", tmp.display()))?;
    fs::rename(&tmp, &dst).with_context(|| {
        let _ = fs::remove_file(&tmp);
        format!("install {}", dst.display())
    })?;
    Ok(dst)
}

fn check_safe_dir(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(
                !meta.file_type().is_symlink() && meta.is_dir(),
                "Unsafe directory: {}",
                path.display()
            );
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("inspect {}", path.display())),
    }
}

struct SkillRefreshSummary {
    total: usize,
    added: usize,
    kept: usize,
    updated: usize,
    removed_dangling: usize,
}

fn refresh_global_skills(checkout: &Path, home: &Path) -> Result<SkillRefreshSummary> {
    let agents_dir = home.join(".agents");
    let target = agents_dir.join("skills");
    check_safe_dir(&agents_dir)?;
    check_safe_dir(&target)?;
    fs::create_dir_all(&target)?;

    let skills_root = checkout.join("skills");
    let mut removed_dangling = 0usize;

    // Remove dangling symlinks that pointed into this checkout.
    for entry in fs::read_dir(&target).with_context(|| format!("read {}", target.display()))? {
        let entry = entry?;
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink()
            && !path.exists()
            && let Ok(link_target) = fs::read_link(&path)
            && link_target.starts_with(checkout)
        {
            fs::remove_file(&path)
                .with_context(|| format!("remove dangling skill symlink {}", path.display()))?;
            removed_dangling += 1;
        }
    }

    let mut skill_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in
        fs::read_dir(&skills_root).with_context(|| format!("read {}", skills_root.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() && path.join("SKILL.md").is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            let real = fs::canonicalize(&path)?;
            skill_dirs.push((name, real));
        }
    }
    skill_dirs.sort_by(|a, b| a.0.cmp(&b.0));

    // Pre-flight check for conflicts before mutating symlinks.
    for (name, src_dir) in &skill_dirs {
        let dest = target.join(name);
        match fs::symlink_metadata(&dest) {
            Ok(meta) if meta.file_type().is_symlink() => {
                if let Ok(dest_real) = fs::canonicalize(&dest)
                    && dest_real == *src_dir
                {
                    continue;
                }
                if let Ok(link_target) = fs::read_link(&dest)
                    && link_target.starts_with(checkout)
                {
                    continue;
                }
                bail!(
                    "Refusing to overwrite unrelated symlink: {}",
                    dest.display()
                );
            }
            Ok(_) => {
                bail!(
                    "Existing non-symlink skill at {}. Inspect it or run `rig skills -g --replace`.",
                    dest.display()
                );
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).with_context(|| format!("inspect {}", dest.display())),
        }
    }

    let mut added = 0usize;
    let mut kept = 0usize;
    let mut updated = 0usize;

    for (name, src_dir) in &skill_dirs {
        let dest = target.join(name);
        match fs::symlink_metadata(&dest) {
            Ok(_) => {
                if let Ok(dest_real) = fs::canonicalize(&dest)
                    && dest_real == *src_dir
                {
                    kept += 1;
                } else {
                    fs::remove_file(&dest)?;
                    symlink(src_dir, &dest)?;
                    updated += 1;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                symlink(src_dir, &dest)?;
                added += 1;
            }
            Err(e) => return Err(e).with_context(|| format!("inspect {}", dest.display())),
        }
    }

    Ok(SkillRefreshSummary {
        total: skill_dirs.len(),
        added,
        kept,
        updated,
        removed_dangling,
    })
}

fn binary_version(path: &Path) -> String {
    Command::new(path)
        .arg("--version")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path.display().to_string())
}

pub fn run_update(args: &[String]) -> Result<()> {
    let mut source: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_update_help();
                return Ok(());
            }
            "--source" => {
                let val = args
                    .get(i + 1)
                    .context("Missing checkout directory after --source")?;
                source = Some(val.clone());
                i += 2;
            }
            other => bail!("Unexpected option for `rig update`: {other}"),
        }
    }

    let home = PathBuf::from(env::var_os("HOME").context("Missing HOME directory")?);
    let checkout = resolve_checkout(source.as_deref(), &home)?;
    let release_dir = build_binaries(&checkout)?;

    let bin_dir = home.join(".local/bin");
    let state_dir = home.join(".local/state/rig");
    fs::create_dir_all(&bin_dir)?;
    fs::create_dir_all(&state_dir)?;

    let rig_dst = atomic_install_bin(&release_dir.join("rig"), &bin_dir, "rig")?;
    let rv_dst = atomic_install_bin(&release_dir.join("rig-verify"), &bin_dir, "rig-verify")?;
    let rs_dst = atomic_install_bin(&release_dir.join("rig-studio"), &bin_dir, "rig-studio")?;

    fs::write(
        state_dir.join("source"),
        format!("{}\n", checkout.display()),
    )?;

    let skills = refresh_global_skills(&checkout, &home)?;

    println!("Updated from {}", checkout.display());
    println!("  {} ({})", binary_version(&rig_dst), rig_dst.display());
    println!("  {} ({})", binary_version(&rv_dst), rv_dst.display());
    println!("  {} ({})", binary_version(&rs_dst), rs_dst.display());
    println!(
        "  Skills: {} linked ({} added, {} updated, {} unchanged, {} dangling removed)",
        skills.total, skills.added, skills.updated, skills.kept, skills.removed_dangling
    );
    Ok(())
}
