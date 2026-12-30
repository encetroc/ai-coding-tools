use anyhow::{Context, Result, bail, ensure};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const RESERVED_APP_NAMES: &[&str] = &["workspace", "_feedback", "apps", "shared"];

fn print_new_help() {
    println!(
        "\
rig new · bootstrap an empty Rust monorepo
  rig new <repo_name>

Creates <repo_name>/ with workspace Cargo.toml, .gitignore, AGENTS.md,
GLOSSARY-MAP.md (pre-seeded with the `workspace` row), apps/,
.scratch/_feedback/, and .scratch/workspace/ starter templates."
    );
}

fn print_add_help() {
    println!(
        "\
rig add · add components to an existing Rust monorepo
  rig add app --desktop-egui <app_name> [--rig-bridge-path DIR]

Run `rig add app --help` for options."
    );
}

fn print_add_app_help() {
    println!(
        "\
rig add app · scaffold a new app under apps/<app_name>
  rig add app --desktop-egui <app_name> [--rig-bridge-path DIR]

Options:
  --desktop-egui           Scaffold a Wayland egui/eframe app wired to rig-bridge
  --rig-bridge-path DIR    Override the local path to the rig-bridge crate"
    );
}

pub fn run_new(args: &[String]) -> Result<()> {
    let mut repo_arg: Option<String> = None;

    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => {
                print_new_help();
                return Ok(());
            }
            s if s.starts_with('-') => bail!("Unexpected option for `rig new`: {s}"),
            s => {
                ensure!(
                    repo_arg.is_none(),
                    "Unexpected extra argument for `rig new`: {s}"
                );
                repo_arg = Some(s.to_string());
            }
        }
    }

    let raw_target = repo_arg.context("Missing <repo_name> (usage: rig new <repo_name>)")?;
    ensure!(
        !raw_target.trim().is_empty(),
        "Repository name cannot be empty."
    );

    let target = PathBuf::from(&raw_target);
    if target.exists() {
        ensure!(
            target.is_dir(),
            "Refusing to overwrite existing file: {}",
            target.display()
        );
        let mut entries = fs::read_dir(&target)
            .with_context(|| format!("read directory {}", target.display()))?;
        ensure!(
            entries.next().is_none(),
            "Refusing to overwrite existing non-empty directory: {}",
            target.display()
        );
    }

    let repo_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("monorepo");

    fs::create_dir_all(target.join("apps"))
        .with_context(|| format!("create {}", target.join("apps").display()))?;
    fs::create_dir_all(target.join(".scratch/_feedback"))?;

    fs::write(target.join("Cargo.toml"), root_cargo_toml())?;
    fs::write(target.join(".gitignore"), root_gitignore())?;
    fs::write(target.join("AGENTS.md"), root_agents_md(repo_name))?;
    fs::write(target.join("GLOSSARY-MAP.md"), root_glossary_map_md())?;

    init_scratch_tracker(&target.join(".scratch/workspace"), "workspace", true)?;

    println!("Created Rust monorepo at {}", target.display());
    println!(
        "Next: cd {} && rig add app --desktop-egui <app_name>",
        raw_target
    );
    Ok(())
}

pub fn run_add(args: &[String]) -> Result<()> {
    let Some(sub) = args.first().map(String::as_str) else {
        print_add_help();
        bail!("Missing subcommand for `rig add` (expected `app`)");
    };

    match sub {
        "-h" | "--help" | "help" => {
            print_add_help();
            Ok(())
        }
        "app" => run_add_app(&args[1..]),
        other => bail!("Unknown `rig add` subcommand `{other}` (expected `app`)"),
    }
}

fn run_add_app(args: &[String]) -> Result<()> {
    let mut desktop_egui = false;
    let mut rig_bridge_override: Option<String> = None;
    let mut app_name: Option<String> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" => {
                print_add_app_help();
                return Ok(());
            }
            "--desktop-egui" => {
                desktop_egui = true;
                i += 1;
            }
            "--rig-bridge-path" => {
                let val = args
                    .get(i + 1)
                    .context("Missing directory path after --rig-bridge-path")?;
                rig_bridge_override = Some(val.clone());
                i += 2;
            }
            s if s.starts_with('-') => bail!("Unexpected option for `rig add app`: {s}"),
            s => {
                ensure!(
                    app_name.is_none(),
                    "Unexpected extra argument for `rig add app`: {s}"
                );
                app_name = Some(s.to_string());
                i += 1;
            }
        }
    }

    ensure!(
        desktop_egui,
        "Specify an app type (currently supported: --desktop-egui)."
    );
    let app_name =
        app_name.context("Missing <app_name> (usage: rig add app --desktop-egui <app_name>)")?;
    validate_app_name(&app_name)?;

    let cwd = env::current_dir().context("determine current directory")?;
    let ws_root = find_workspace_root(&cwd)?;
    let rig_bridge_path = resolve_rig_bridge_path(rig_bridge_override.as_deref())?;

    let app_dir = ws_root.join("apps").join(&app_name);
    ensure!(
        !app_dir.exists(),
        "App directory already exists: {}",
        app_dir.display()
    );

    let root_cargo_path = ws_root.join("Cargo.toml");
    let root_cargo_raw = fs::read_to_string(&root_cargo_path)
        .with_context(|| format!("read {}", root_cargo_path.display()))?;
    let updated_cargo = update_workspace_cargo_toml(&root_cargo_raw, &app_name, &rig_bridge_path)?;

    let glossary_map_path = ws_root.join("GLOSSARY-MAP.md");
    let existing_map = if glossary_map_path.is_file() {
        Some(
            fs::read_to_string(&glossary_map_path)
                .with_context(|| format!("read {}", glossary_map_path.display()))?,
        )
    } else {
        None
    };
    let updated_map = update_glossary_map(existing_map.as_deref(), &app_name);

    // Pre-flight checks passed; write files now.
    fs::create_dir_all(app_dir.join("src"))
        .with_context(|| format!("create {}", app_dir.join("src").display()))?;
    fs::write(app_dir.join("Cargo.toml"), app_cargo_toml(&app_name))?;
    fs::write(app_dir.join("src/main.rs"), app_main_rs(&app_name))?;
    fs::write(&root_cargo_path, updated_cargo)?;
    fs::write(&glossary_map_path, updated_map)?;

    init_scratch_tracker(&ws_root.join(".scratch").join(&app_name), &app_name, false)?;

    println!(
        "Added rig:desktop-egui app `{app_name}` at {}",
        app_dir.display()
    );
    Ok(())
}

pub fn validate_app_name(name: &str) -> Result<()> {
    ensure!(!name.is_empty(), "App name cannot be empty.");
    ensure!(
        !RESERVED_APP_NAMES.contains(&name),
        "App name `{name}` is reserved."
    );
    let bytes = name.as_bytes();
    ensure!(
        bytes[0].is_ascii_lowercase(),
        "Invalid app name `{name}`: must start with a lowercase ASCII letter (a-z)."
    );
    ensure!(
        !name.ends_with('-'),
        "Invalid app name `{name}`: cannot end with `-`."
    );
    ensure!(
        !name.contains("--"),
        "Invalid app name `{name}`: cannot contain consecutive hyphens `--`."
    );
    for b in bytes {
        ensure!(
            b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-',
            "Invalid app name `{name}`: use lowercase ASCII letters, digits, and `-` only."
        );
    }
    Ok(())
}

fn find_workspace_root(start: &Path) -> Result<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let candidate = dir.join("Cargo.toml");
        if candidate.is_file()
            && let Ok(text) = fs::read_to_string(&candidate)
            && has_toml_section(&text, "[workspace]")
        {
            return Ok(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    bail!(
        "No Rust workspace Cargo.toml found in {} or its parent directories. Run `rig new <repo_name>` first.",
        start.display()
    )
}

fn is_rig_bridge_dir(dir: &Path) -> bool {
    dir.is_dir() && dir.join("Cargo.toml").is_file()
}

fn resolve_rig_bridge_path(explicit: Option<&str>) -> Result<PathBuf> {
    if let Some(dir) = explicit {
        let p = PathBuf::from(dir);
        ensure!(
            is_rig_bridge_dir(&p),
            "--rig-bridge-path does not contain Cargo.toml: {}",
            p.display()
        );
        return fs::canonicalize(&p).with_context(|| format!("canonicalize {}", p.display()));
    }

    if let Some(val) = env::var_os("RIG_BRIDGE_PATH")
        && !val.is_empty()
    {
        let p = PathBuf::from(val);
        ensure!(
            is_rig_bridge_dir(&p),
            "RIG_BRIDGE_PATH does not contain Cargo.toml: {}",
            p.display()
        );
        return fs::canonicalize(&p).with_context(|| format!("canonicalize {}", p.display()));
    }

    if let Ok(cwd) = env::current_dir() {
        let cand = cwd.join("tools/rig-bridge");
        if is_rig_bridge_dir(&cand) {
            return fs::canonicalize(&cand).context("canonicalize cwd/tools/rig-bridge");
        }
    }

    if let Ok(exe) = env::current_exe()
        && let Ok(exe_real) = fs::canonicalize(&exe)
        && let Some(dir) = exe_real.parent()
    {
        for rel in [
            "../../rig-bridge",
            "../../../tools/rig-bridge",
            "../../tools/rig-bridge",
        ] {
            let cand = dir.join(rel);
            if is_rig_bridge_dir(&cand) {
                return fs::canonicalize(&cand).context("canonicalize exe rig-bridge");
            }
        }
    }

    if let Some(home) = env::var_os("HOME") {
        let state = PathBuf::from(home).join(".local/state/ai-coding-tools/source");
        if let Ok(raw) = fs::read_to_string(&state) {
            let cand = PathBuf::from(raw.trim()).join("tools/rig-bridge");
            if is_rig_bridge_dir(&cand) {
                return fs::canonicalize(&cand).context("canonicalize saved rig-bridge");
            }
        }
    }

    let manifest_cand = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rig-bridge");
    if is_rig_bridge_dir(&manifest_cand) {
        return fs::canonicalize(&manifest_cand).context("canonicalize manifest rig-bridge");
    }

    bail!(
        "Could not locate local rig-bridge crate. Pass --rig-bridge-path DIR or set RIG_BRIDGE_PATH."
    )
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_string = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

fn section_header_name(line: &str) -> Option<&str> {
    let clean = strip_toml_comment(line).trim();
    if clean.starts_with('[') && !clean.starts_with("[[") && clean.ends_with(']') {
        Some(clean)
    } else {
        None
    }
}

fn has_toml_section(content: &str, header: &str) -> bool {
    content
        .lines()
        .any(|line| section_header_name(line) == Some(header))
}

fn escape_toml_string(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn extract_quoted_strings(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '#' {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            continue;
        }
        if ch == '"' {
            let mut val = String::new();
            let mut escaped = false;
            for c in chars.by_ref() {
                if escaped {
                    val.push(c);
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    break;
                } else {
                    val.push(c);
                }
            }
            out.push(val);
        }
    }
    out
}

fn line_has_toml_key(line: &str, key: &str) -> bool {
    let clean = strip_toml_comment(line).trim_start();
    if let Some(rest) = clean.strip_prefix(key) {
        matches!(rest.chars().next(), Some(' ' | '\t' | '=' | '.'))
    } else {
        false
    }
}

pub fn update_workspace_cargo_toml(
    content: &str,
    app_name: &str,
    rig_bridge_path: &Path,
) -> Result<String> {
    let member_entry = format!("apps/{app_name}");
    let with_member = insert_workspace_member(content, &member_entry)?;
    Ok(ensure_workspace_dependencies(&with_member, rig_bridge_path))
}

fn insert_workspace_member(content: &str, member_entry: &str) -> Result<String> {
    let mut in_workspace = false;
    let mut offset = 0usize;
    let mut members_line_start: Option<usize> = None;

    for raw_line in content.split_inclusive('\n') {
        if let Some(sec) = section_header_name(raw_line) {
            in_workspace = sec == "[workspace]";
        } else if in_workspace && line_has_toml_key(raw_line, "members") {
            members_line_start = Some(offset);
            break;
        }
        offset += raw_line.len();
    }

    let Some(start) = members_line_start else {
        // [workspace] exists without `members`: insert `members = [...]` right after `[workspace]` line.
        let mut out = String::with_capacity(content.len() + 64);
        let mut inserted = false;
        for raw_line in content.split_inclusive('\n') {
            out.push_str(raw_line);
            if !inserted && section_header_name(raw_line) == Some("[workspace]") {
                if !raw_line.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&format!("members = [\n    \"{member_entry}\",\n]\n"));
                inserted = true;
            }
        }
        ensure!(
            inserted,
            "Root Cargo.toml is missing a [workspace] section."
        );
        return Ok(out);
    };

    // Locate the `[` and matching `]` of `members = [...]`.
    let tail = &content[start..];
    let mut open_rel = None;
    let mut close_rel = None;
    let mut in_string = false;
    let mut escaped = false;
    let mut in_comment = false;

    for (idx, ch) in tail.char_indices() {
        if in_comment {
            if ch == '\n' {
                in_comment = false;
            }
            continue;
        }
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '#' => in_comment = true,
            '"' => in_string = true,
            '[' if open_rel.is_none() => open_rel = Some(idx),
            ']' if open_rel.is_some() => {
                close_rel = Some(idx);
                break;
            }
            _ => {}
        }
    }

    let (open_rel, close_rel) = match (open_rel, close_rel) {
        (Some(o), Some(c)) => (o, c),
        _ => bail!("Could not parse `[workspace].members` array in root Cargo.toml."),
    };

    let open_abs = start + open_rel;
    let close_abs = start + close_rel;
    let inside = &content[open_abs + 1..close_abs];
    let existing = extract_quoted_strings(inside);
    ensure!(
        !existing.iter().any(|m| m == member_entry),
        "Workspace already contains member `{member_entry}`."
    );

    let replacement = if existing.is_empty() {
        format!("[\n    \"{member_entry}\",\n]")
    } else if inside.contains('\n') {
        let trimmed_end = inside.trim_end();
        let needs_comma = !trimmed_end.ends_with(',');
        let trailing_ws = &inside[trimmed_end.len()..];
        let indent = trailing_ws
            .rsplit('\n')
            .next()
            .filter(|s| s.chars().all(|c| c == ' ' || c == '\t'))
            .unwrap_or("");
        let mut inner = trimmed_end.to_string();
        if needs_comma {
            inner.push(',');
        }
        format!("[{inner}\n    \"{member_entry}\",\n{indent}]")
    } else {
        let trimmed = inside.trim().trim_end_matches(',');
        format!("[{trimmed}, \"{member_entry}\"]")
    };

    let mut out = String::with_capacity(content.len() + replacement.len());
    out.push_str(&content[..open_abs]);
    out.push_str(&replacement);
    out.push_str(&content[close_abs + 1..]);
    Ok(out)
}

fn ensure_workspace_dependencies(content: &str, rig_bridge_path: &Path) -> String {
    let bridge_escaped = escape_toml_string(&rig_bridge_path.display().to_string());
    let desired = [
        (
            "rig-bridge",
            format!("rig-bridge = {{ path = \"{bridge_escaped}\" }}"),
        ),
        (
            "eframe",
            "eframe = { version = \"0.31\", default-features = false, features = [\"default_fonts\", \"glow\", \"wayland\"] }".to_string(),
        ),
        ("serde_json", "serde_json = \"1\"".to_string()),
    ];

    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let mut section_start: Option<usize> = None;
    let mut section_end: usize = lines.len();

    for (idx, line) in lines.iter().enumerate() {
        if let Some(sec) = section_header_name(line) {
            if section_start.is_none() {
                if sec == "[workspace.dependencies]" {
                    section_start = Some(idx);
                }
            } else {
                section_end = idx;
                break;
            }
        }
    }

    if let Some(start_idx) = section_start {
        let section_lines = &lines[start_idx + 1..section_end];
        let mut to_add = Vec::new();
        for (key, decl) in &desired {
            let exists = section_lines.iter().any(|l| line_has_toml_key(l, key));
            if !exists {
                to_add.push(decl.as_str());
            }
        }
        if to_add.is_empty() {
            return content.to_string();
        }

        // Insert right after the last non-blank line in [workspace.dependencies].
        let mut insert_at = start_idx + 1;
        for (rel, line) in section_lines.iter().enumerate() {
            if !line.trim().is_empty() {
                insert_at = start_idx + 1 + rel + 1;
            }
        }

        let mut out = String::with_capacity(content.len() + 256);
        for line in &lines[..insert_at] {
            out.push_str(line);
        }
        if !out.ends_with('\n') && !out.is_empty() {
            out.push('\n');
        }
        for decl in to_add {
            out.push_str(decl);
            out.push('\n');
        }
        for line in &lines[insert_at..] {
            out.push_str(line);
        }
        out
    } else {
        let mut out = content.to_string();
        if !out.ends_with('\n') && !out.is_empty() {
            out.push('\n');
        }
        if !out.ends_with("\n\n") && !out.is_empty() {
            out.push('\n');
        }
        out.push_str("[workspace.dependencies]\n");
        for (_, decl) in &desired {
            out.push_str(decl);
            out.push('\n');
        }
        out
    }
}

fn update_glossary_map(existing: Option<&str>, app_name: &str) -> String {
    let row = format!(
        "| {app_name} | rig:desktop-egui | `apps/{app_name}/` | `.scratch/{app_name}/` | `.scratch/{app_name}/GLOSSARY.md` | `cargo test -p {app_name}` |"
    );
    match existing {
        Some(text) => {
            let prefix = format!("| {app_name} |");
            if text.lines().any(|l| l.trim_start().starts_with(&prefix)) {
                return text.to_string();
            }
            let mut out = text.to_string();
            if !out.ends_with('\n') && !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&row);
            out.push('\n');
            out
        }
        None => format!(
            "# Glossary Map\n\n| Slug | App-type | Source | Planning | Glossary | Tests |\n| --- | --- | --- | --- | --- | --- |\n{row}\n"
        ),
    }
}

fn init_scratch_tracker(dir: &Path, slug: &str, is_workspace: bool) -> Result<()> {
    fs::create_dir_all(dir.join("issues/archive"))
        .with_context(|| format!("create {}", dir.join("issues/archive").display()))?;

    let roadmap_path = dir.join("roadmap.md");
    if !roadmap_path.exists() {
        let content = if is_workspace {
            "# Roadmap — workspace\n\n\
             Repository-wide work: cross-app refactors, retiring shared code, and workspace-level features.\n\n\
             ## Now\n\n\
             _Define the current workspace milestone._\n\n\
             ## Next\n\n\
             _Upcoming workspace outcomes._\n\n\
             ## Later\n\n\
             _Future ideas._\n\n\
             ## Out of scope\n\n\
             - Per-app feature tickets (track those under `.scratch/<app>/`).\n"
                .to_string()
        } else {
            format!(
                "# Roadmap — {slug}\n\n\
                 ## Purpose\n\n\
                 _Describe what `{slug}` does and who benefits._\n\n\
                 ## Now\n\n\
                 _Define the current milestone._\n\n\
                 ## Next\n\n\
                 _Upcoming outcomes._\n\n\
                 ## Later\n\n\
                 _Future ideas._\n\n\
                 ## Out of scope\n\n\
                 _Explicit exclusions._\n"
            )
        };
        fs::write(&roadmap_path, content)?;
    }

    let glossary_path = dir.join("GLOSSARY.md");
    if !glossary_path.exists() {
        fs::write(
            &glossary_path,
            format!(
                "# Glossary — {slug}\n\n\
                 _Record durable domain terms for `{slug}` as they are confirmed._\n"
            ),
        )?;
    }

    let inbox_path = dir.join("inbox.md");
    if !inbox_path.exists() {
        fs::write(
            &inbox_path,
            format!(
                "# Inbox — {slug}\n\n\
                 Quick capture for bugs and ideas before promoting selected items to tickets in `issues/`.\n"
            ),
        )?;
    }

    Ok(())
}

fn root_cargo_toml() -> &'static str {
    "[workspace]\nresolver = \"2\"\nmembers = []\n\n[workspace.dependencies]\n"
}

fn root_gitignore() -> &'static str {
    "/target\n/.scratch/*/verification/\n"
}

fn root_glossary_map_md() -> &'static str {
    "# Glossary Map\n\n\
     | Slug | App-type | Source | Planning | Glossary | Tests |\n\
     | --- | --- | --- | --- | --- | --- |\n\
     | workspace | rig:workspace | `.` | `.scratch/workspace/` | `.scratch/workspace/GLOSSARY.md` | `cargo test --workspace` |\n"
}

fn root_agents_md(repo_name: &str) -> String {
    format!(
        "# AGENTS.md — {repo_name}\n\n\
         - For planning and ticket work, resolve the app and its `App-type` from an explicit name, ticket path, or unambiguous context. Ask if ambiguous. Use `GLOSSARY-MAP.md` to locate just that app's files (`workspace` / `rig:workspace` owns repo-wide refactors, retiring shared code, and global features).\n\
         - Default to `roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, and `issues/archive/` under `.scratch/<app>/`. One local Markdown ticket per outcome with minimal YAML frontmatter (`id`, `app`, `status`, `outcome`, `blocked_by`). Use `inbox.md` for quick bug or idea capture before promoting selected items to tickets. Ignore `issues/archive/` by default unless explicitly asked.\n\
         - Keep shared code in a single shared crate organized into domain modules with minimal library hygiene rules: clear module boundaries, no circular dependencies, and tests at public boundaries. Do not create a separate planning tracker or maintain manual consumer lists; identify affected consumers from the workspace and test affected boundaries when shared code changes.\n\
         - Keep only verification output (`/.scratch/*/verification/`) ignored under `.scratch` by default. Planning files and `.scratch/_feedback/` stay committable, so keep secrets, local absolute paths, and private log excerpts out of them.\n\
         - Use `ready -> verify -> done`. Only the user's acceptance moves `verify` to `done`, archives the accepted ticket to `issues/archive/`, and follows the user-driven `1 ticket = 1 commit` closeout rhythm. A failed manual check reopens the same ticket as `ready`.\n\
         - Log concrete gaps, bugs, or workarounds hit in `rig`, `rig-verify`, `rig-bridge`, scaffolding, or skills to `.scratch/_feedback/` without derailing the active ticket.\n\
         - For `rig:desktop-egui` apps (Rust + Wayland + `egui`/`eframe` + `rig-bridge` with `features = [\"desktop-egui\"]`), verify on a private Wayland display via `rig-verify start` with stable widget IDs and inspected captures. Never fall back to the user's desktop. Never auto-commit or publish.\n"
    )
}

fn app_cargo_toml(app_name: &str) -> String {
    format!(
        "[package]\n\
         name = \"{app_name}\"\n\
         version = \"0.1.0\"\n\
         edition = \"2021\"\n\n\
         [dependencies]\n\
         rig-bridge = {{ workspace = true, features = [\"desktop-egui\"] }}\n\
         eframe.workspace = true\n\
         serde_json.workspace = true\n"
    )
}

fn to_title_case(slug: &str) -> String {
    slug.split('-')
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn app_main_rs(app_name: &str) -> String {
    let title = to_title_case(app_name);
    let app_id = format!("rig.{app_name}");
    format!(
        "use eframe::egui::{{self, Color32, Margin, RichText, Vec2}};\n\
         use eframe::glow::HasContext;\n\
         use rig_bridge::core::RendererInfo;\n\
         use rig_bridge::desktop_egui::{{EguiBridge, MutationRequest}};\n\n\
         struct App {{\n\
             count: i64,\n\
             bridge: EguiBridge,\n\
         }}\n\n\
         impl App {{\n\
             fn new(cc: &eframe::CreationContext<'_>) -> Self {{\n\
                 let renderer = if let Some(gl) = &cc.gl {{\n\
                     let name = unsafe {{ gl.get_parameter_string(eframe::glow::RENDERER) }};\n\
                     let class = RendererInfo::classify_renderer(&name);\n\
                     RendererInfo::new(name, \"opengl\", class)\n\
                 }} else {{\n\
                     RendererInfo::new(\"unknown\", \"opengl\", \"unknown\")\n\
                 }};\n\n\
                 // Advertise standard protocol 1 capabilities here; add app-specific\n\
                 // custom capabilities as needed and handle them in `handle_mutation`.\n\
                 let capabilities = [\"inspect\", \"get\", \"invoke\"];\n\
                 let bridge = EguiBridge::new(\"{app_id}\", capabilities, renderer);\n\n\
                 Self {{ count: 0, bridge }}\n\
             }}\n\n\
             fn increment(&mut self) {{\n\
                 self.count += 1;\n\
             }}\n\n\
             fn handle_mutation(&mut self, req: &MutationRequest) -> Result<Option<&'static str>, String> {{\n\
                 match (req.op.as_str(), req.id.as_str()) {{\n\
                     (\"invoke\", \"main.increment\") => {{\n\
                         self.increment();\n\
                         Ok(Some(\"main.increment\"))\n\
                     }}\n\
                     // Add app-specific custom capabilities here, e.g.:\n\
                     // (\"custom_op\", \"target.id\") => {{ ... }}\n\
                     _ => Err(format!(\"unsupported operation `{{}}` on `{{}}`\", req.op, req.id)),\n\
                 }}\n\
             }}\n\
         }}\n\n\
         impl eframe::App for App {{\n\
             fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {{\n\
                 self.bridge.begin_frame(ctx);\n\n\
                 for pending in self.bridge.take_mutations() {{\n\
                     match self.handle_mutation(pending.request()) {{\n\
                         Ok(activated) => {{\n\
                             if let Some(id) = activated {{\n\
                                 self.bridge.record_activation(id);\n\
                             }}\n\
                             self.bridge.complete_mutation(pending, Ok(()));\n\
                         }}\n\
                         Err(err) => self.bridge.complete_mutation(pending, Err(err)),\n\
                     }}\n\
                 }}\n\n\
                 self.bridge.register_window(\"main\", \"{title}\");\n\n\
                 egui::CentralPanel::default()\n\
                     .frame(\n\
                         egui::Frame::NONE\n\
                             .fill(Color32::from_rgb(0x18, 0x24, 0x2e))\n\
                             .inner_margin(Margin::same(20)),\n\
                     )\n\
                     .show(ctx, |ui| {{\n\
                         ui.spacing_mut().item_spacing = Vec2::new(10.0, 12.0);\n\
                         ui.label(RichText::new(\"{title}\").color(Color32::WHITE).size(22.0).strong());\n\n\
                         let count_resp = ui.label(\n\
                             RichText::new(self.count.to_string())\n\
                                 .color(Color32::WHITE)\n\
                                 .size(32.0)\n\
                                 .strong(),\n\
                         );\n\
                         self.bridge\n\
                             .register_widget(\"main.count\", \"label\", \"Count\", &count_resp)\n\
                             .parent(\"main\")\n\
                             .value(self.count);\n\n\
                         let btn_resp = ui.add_sized(\n\
                             Vec2::new(200.0, 44.0),\n\
                             egui::Button::new(\n\
                                 RichText::new(\"Increment\")\n\
                                     .color(Color32::from_rgb(0x10, 0x20, 0x28))\n\
                                     .strong(),\n\
                             )\n\
                             .fill(Color32::from_rgb(0x54, 0xe1, 0xb5)),\n\
                         );\n\
                         let mut activated = false;\n\
                         if btn_resp.clicked() {{\n\
                             self.increment();\n\
                             activated = true;\n\
                         }}\n\
                         self.bridge\n\
                             .register_widget(\"main.increment\", \"button\", \"Increment\", &btn_resp)\n\
                             .parent(\"main\")\n\
                             .actions([\"click\", \"invoke\"])\n\
                             .activate_if(activated);\n\
                     }});\n\n\
                 self.bridge.finish_frame(ctx);\n\
             }}\n\
         }}\n\n\
         fn main() -> eframe::Result<()> {{\n\
             let options = eframe::NativeOptions {{\n\
                 viewport: egui::ViewportBuilder::default()\n\
                     .with_title(\"{title}\")\n\
                     .with_app_id(\"{app_id}\")\n\
                     .with_decorations(false)\n\
                     .with_inner_size([400.0, 260.0]),\n\
                 ..Default::default()\n\
             }};\n\n\
             eframe::run_native(\n\
                 \"{title}\",\n\
                 options,\n\
                 Box::new(|cc| Ok(Box::new(App::new(cc)))),\n\
             )\n\
         }}\n\n\
         #[cfg(test)]\n\
         mod tests {{\n\
             use super::*;\n\n\
             #[test]\n\
             fn increment_updates_count() {{\n\
                 let bridge = EguiBridge::new(\n\
                     \"{app_id}\",\n\
                     [\"inspect\", \"get\", \"invoke\"],\n\
                     RendererInfo::new(\"test\", \"opengl\", \"software\"),\n\
                 );\n\
                 let mut app = App {{ count: 0, bridge }};\n\
                 app.increment();\n\
                 assert_eq!(app.count, 1);\n\
             }}\n\
         }}\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_app_names() {
        for ok in ["a", "audio-lab", "app2", "my-cool-app-1"] {
            assert!(validate_app_name(ok).is_ok(), "expected valid: {ok}");
        }
        for bad in [
            "",
            "workspace",
            "_feedback",
            "apps",
            "shared",
            "AudioLab",
            "1app",
            "-app",
            "app-",
            "app--one",
            "app_one",
            "app/one",
            "../evil",
        ] {
            assert!(validate_app_name(bad).is_err(), "expected invalid: {bad}");
        }
    }

    #[test]
    fn updates_workspace_cargo_toml_without_clobbering_or_duplicating() {
        let initial = "\
[workspace]
resolver = \"2\"
members = []

[workspace.package]
edition = \"2021\"

[workspace.dependencies]
anyhow = \"1\"

[profile.release]
lto = true
";
        let bridge = Path::new("/opt/rig/tools/rig-bridge");
        let after_first = update_workspace_cargo_toml(initial, "app-one", bridge).unwrap();
        assert!(after_first.contains("\"apps/app-one\""));
        assert!(after_first.contains("[workspace.package]\nedition = \"2021\""));
        assert!(after_first.contains("anyhow = \"1\""));
        assert!(after_first.contains("[profile.release]\nlto = true"));
        assert_eq!(after_first.matches("rig-bridge =").count(), 1);
        assert_eq!(after_first.matches("eframe =").count(), 1);
        assert_eq!(after_first.matches("serde_json =").count(), 1);

        let after_second = update_workspace_cargo_toml(&after_first, "app-two", bridge).unwrap();
        assert!(after_second.contains("\"apps/app-one\""));
        assert!(after_second.contains("\"apps/app-two\""));
        assert_eq!(after_second.matches("rig-bridge =").count(), 1);
        assert_eq!(after_second.matches("eframe =").count(), 1);
        assert_eq!(after_second.matches("serde_json =").count(), 1);

        // Duplicate member fails
        assert!(update_workspace_cargo_toml(&after_second, "app-one", bridge).is_err());
    }
}
