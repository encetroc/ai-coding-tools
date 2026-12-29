use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

pub const DEFAULT_SKILLS: &[&str] = &[
    "implement",
    "research",
    "review",
    "roadmap",
    "setup",
    "ticket",
];

fn is_skills_root(dir: &Path) -> bool {
    dir.is_dir() && dir.join("implement/SKILL.md").is_file()
}

pub fn resolve_skills_dir(explicit: Option<&str>) -> Result<PathBuf> {
    if let Some(dir) = explicit {
        let p = PathBuf::from(dir);
        ensure!(
            p.is_dir(),
            "Skills source directory does not exist: {}",
            p.display()
        );
        return fs::canonicalize(&p).with_context(|| format!("canonicalize {}", p.display()));
    }

    if let Some(val) = env::var_os("RIG_SKILLS_DIR")
        && !val.is_empty()
    {
        let p = PathBuf::from(val);
        ensure!(p.is_dir(), "RIG_SKILLS_DIR does not exist: {}", p.display());
        return fs::canonicalize(&p).with_context(|| format!("canonicalize {}", p.display()));
    }

    if let Ok(cwd) = env::current_dir() {
        let cand = cwd.join("skills");
        if is_skills_root(&cand) {
            return fs::canonicalize(&cand).context("canonicalize cwd/skills");
        }
    }

    if let Ok(exe) = env::current_exe()
        && let Ok(exe_real) = fs::canonicalize(&exe)
        && let Some(dir) = exe_real.parent()
    {
        for rel in ["../../skills", "../../../skills"] {
            let cand = dir.join(rel);
            if is_skills_root(&cand) {
                return fs::canonicalize(&cand).context("canonicalize exe skills");
            }
        }
    }

    if let Some(home) = env::var_os("HOME") {
        let state = PathBuf::from(home).join(".local/state/ai-coding-tools/source");
        if let Ok(raw) = fs::read_to_string(&state) {
            let root = PathBuf::from(raw.trim());
            let cand = root.join("skills");
            if is_skills_root(&cand) {
                return fs::canonicalize(&cand).context("canonicalize saved skills root");
            }
        }
    }

    let manifest_cand = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    if is_skills_root(&manifest_cand) {
        return fs::canonicalize(&manifest_cand).context("canonicalize manifest skills");
    }

    bail!(
        "Could not locate rig skills directory. Run from the ai-coding-tools checkout, pass --source DIR, or set RIG_SKILLS_DIR."
    )
}

pub fn skills_status() -> Value {
    let Some(home) = env::var_os("HOME") else {
        return json!({
            "dir": "~/.agents/skills",
            "installed": [],
            "missing": DEFAULT_SKILLS,
        });
    };
    let target = PathBuf::from(home).join(".agents/skills");
    let mut installed = Vec::new();
    let mut missing = Vec::new();
    for &name in DEFAULT_SKILLS {
        let skill_md = target.join(name).join("SKILL.md");
        if skill_md.is_file() {
            installed.push(name);
        } else {
            missing.push(name);
        }
    }
    json!({
        "dir": target.display().to_string(),
        "installed": installed,
        "missing": missing,
    })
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

fn dirs_equal(a: &Path, b: &Path) -> Result<bool> {
    let meta_a = fs::symlink_metadata(a)?;
    let meta_b = fs::symlink_metadata(b)?;
    if meta_a.file_type().is_symlink() || meta_b.file_type().is_symlink() {
        if !(meta_a.file_type().is_symlink() && meta_b.file_type().is_symlink()) {
            return Ok(false);
        }
        return Ok(fs::read_link(a)? == fs::read_link(b)?);
    }
    if meta_a.is_file() && meta_b.is_file() {
        if meta_a.len() != meta_b.len() {
            return Ok(false);
        }
        return Ok(fs::read(a)? == fs::read(b)?);
    }
    if !(meta_a.is_dir() && meta_b.is_dir()) {
        return Ok(false);
    }
    let mut names_a = BTreeSet::new();
    for entry in fs::read_dir(a)? {
        names_a.insert(entry?.file_name());
    }
    let mut names_b = BTreeSet::new();
    for entry in fs::read_dir(b)? {
        names_b.insert(entry?.file_name());
    }
    if names_a != names_b {
        return Ok(false);
    }
    for name in names_a {
        if !dirs_equal(&a.join(&name), &b.join(&name))? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        symlink(&target, dst)?;
        return Ok(());
    }
    if meta.is_file() {
        fs::copy(src, dst)?;
        let perms = fs::Permissions::from_mode(meta.permissions().mode());
        let _ = fs::set_permissions(dst, perms);
        return Ok(());
    }
    ensure!(meta.is_dir(), "Unsupported entry type: {}", src.display());
    fs::create_dir(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        copy_dir_recursive(&src.join(&name), &dst.join(&name))?;
    }
    Ok(())
}

fn move_dir(src: &Path, dst: &Path) -> Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(18) => {
            // EXDEV cross-device fallback
            copy_dir_recursive(src, dst)?;
            fs::remove_dir_all(src)?;
            Ok(())
        }
        Err(e) => Err(e).with_context(|| format!("move {} to {}", src.display(), dst.display())),
    }
}

fn print_skills_help() {
    println!(
        "\
rig skills · install or update agent skills
  rig skills -g [--replace] [--source DIR]           Link skills into ~/.agents/skills
  rig skills -f PROJECT [--replace] [--source DIR]   Copy skills into PROJECT/.agents/skills

Options:
  -g, --global        Link skills into $HOME/.agents/skills
  -f, --folder DIR    Copy skills into DIR/.agents/skills
  --replace           Back up differing skill directories before replacing
  --source DIR        Override skills source directory"
    );
}

pub fn run_skills(args: &[String]) -> Result<()> {
    let mut global = false;
    let mut folder: Option<String> = None;
    let mut replace = false;
    let mut source: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_skills_help();
                return Ok(());
            }
            "-g" | "--global" => {
                global = true;
                i += 1;
            }
            "-f" | "--folder" => {
                let val = args.get(i + 1).context("Missing project folder after -f")?;
                folder = Some(val.clone());
                i += 2;
            }
            "--replace" => {
                replace = true;
                i += 1;
            }
            "--source" => {
                let val = args
                    .get(i + 1)
                    .context("Missing source directory after --source")?;
                source = Some(val.clone());
                i += 2;
            }
            other => bail!("Unexpected option for `rig skills`: {other}"),
        }
    }

    if global {
        ensure!(folder.is_none(), "Choose either --global or --folder.");
    } else {
        ensure!(
            folder.is_some(),
            "Use -g/--global or -f/--folder with an existing project directory."
        );
    }

    let home = env::var_os("HOME").context("Missing home directory")?;
    let home_path = PathBuf::from(&home);

    let base_dir = if global {
        home_path.clone()
    } else {
        PathBuf::from(folder.as_deref().unwrap())
    };
    ensure!(
        base_dir.is_dir(),
        "Use -g or -f with an existing project directory."
    );
    let project =
        fs::canonicalize(&base_dir).with_context(|| format!("resolve {}", base_dir.display()))?;
    let agents_dir = project.join(".agents");
    let target = agents_dir.join("skills");

    check_safe_dir(&agents_dir)?;
    check_safe_dir(&target)?;

    let skills_root = resolve_skills_dir(source.as_deref())?;
    let mut skill_dirs: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(&skills_root)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() && path.join("SKILL.md").is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            let real = fs::canonicalize(&path)?;
            skill_dirs.push((name, real));
        }
    }
    skill_dirs.sort_by(|a, b| a.0.cmp(&b.0));
    ensure!(
        !skill_dirs.is_empty(),
        "No skills found in {}",
        skills_root.display()
    );

    // Pre-flight validation across all skills before mutating anything.
    let mut pending: Vec<(String, PathBuf)> = Vec::new();
    for (name, src_dir) in &skill_dirs {
        let dest = target.join(name);
        match fs::symlink_metadata(&dest) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    if global
                        && let Ok(dest_real) = fs::canonicalize(&dest)
                        && dest_real == *src_dir
                    {
                        continue;
                    }
                    bail!("Refusing to overwrite symlink: {}", dest.display());
                }
                ensure!(meta.is_dir(), "Expected directory: {}", dest.display());
                if !global && dirs_equal(src_dir, &dest)? {
                    continue;
                }
                ensure!(
                    replace,
                    "Existing skill at {}. Inspect it or rerun with --replace.",
                    dest.display()
                );
                pending.push((name.clone(), src_dir.clone()));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                pending.push((name.clone(), src_dir.clone()));
            }
            Err(e) => return Err(e).with_context(|| format!("inspect {}", dest.display())),
        }
    }

    fs::create_dir_all(&target)?;
    let mut backup_dir: Option<PathBuf> = None;

    for (name, src_dir) in &pending {
        let dest = target.join(name);
        if dest.exists() {
            let bdir = match &backup_dir {
                Some(b) => b.clone(),
                None => {
                    let state = home_path.join(".local/state/ai-coding-tools");
                    fs::create_dir_all(&state)?;
                    let b = state.join(format!("backup.{}", random_hex(4)?));
                    fs::create_dir(&b)?;
                    println!("Previous skills saved in {}", b.display());
                    backup_dir = Some(b.clone());
                    b
                }
            };
            move_dir(&dest, &bdir.join(name))?;
        }
        if global {
            symlink(src_dir, &dest)?;
        } else {
            copy_dir_recursive(src_dir, &dest)?;
        }
    }

    println!(
        "Skills ready in {} ({} updated)",
        target.display(),
        pending.len()
    );
    Ok(())
}
