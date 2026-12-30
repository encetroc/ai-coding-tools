use serde_json::Value;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

fn rig() -> Command {
    Command::new(env!("CARGO_BIN_EXE_rig"))
}

fn temp_dir(name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "rig-cli-test-{name}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn assert_ok(out: &Output, label: &str) {
    assert!(
        out.status.success(),
        "{label} failed ({:?}):\nstdout: {}\nstderr: {}",
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn version_and_help() {
    let ver = rig().arg("--version").output().unwrap();
    assert_ok(&ver, "rig --version");
    let stdout = String::from_utf8_lossy(&ver.stdout);
    assert!(stdout.trim().starts_with("rig 0.1."), "got: {stdout}");

    let help = rig().arg("--help").output().unwrap();
    assert_ok(&help, "rig --help");
    let help_out = String::from_utf8_lossy(&help.stdout);
    for expected in [
        "doctor",
        "skills",
        "new",
        "add app",
        "--desktop-egui",
        "update",
        "migrate",
        "studio",
    ] {
        assert!(help_out.contains(expected), "help missing {expected}");
    }

    let new_help = rig().args(["new", "--help"]).output().unwrap();
    assert_ok(&new_help, "rig new --help");
    assert!(String::from_utf8_lossy(&new_help.stdout).contains("rig new <repo_name>"));

    let add_help = rig().args(["add", "--help"]).output().unwrap();
    assert_ok(&add_help, "rig add --help");
    assert!(String::from_utf8_lossy(&add_help.stdout).contains("rig add app --desktop-egui"));

    let add_app_help = rig().args(["add", "app", "--help"]).output().unwrap();
    assert_ok(&add_app_help, "rig add app --help");
    assert!(String::from_utf8_lossy(&add_app_help.stdout).contains("--rig-bridge-path"));
}

#[test]
fn doctor_preview_json_and_human() {
    let home = temp_dir("doctor-home");
    let out = rig()
        .env("HOME", &home)
        .args(["doctor", "--preview", "--json"])
        .output()
        .unwrap();
    assert_ok(&out, "rig doctor --preview --json");
    let v: Value = serde_json::from_slice(&out.stdout).expect("valid json");
    assert_eq!(v["protocol"], 1);
    assert_eq!(v["schema"], 1);
    assert_eq!(v["preview"], true);
    assert_eq!(v["checks"]["cli"], "verified");
    assert!(v["skills"].is_object(), "expected skills object in {v}");

    let human = rig()
        .env("HOME", &home)
        .args(["doctor", "--preview", "--desktop"])
        .output()
        .unwrap();
    assert_ok(&human, "rig doctor --preview --desktop");
    let text = String::from_utf8_lossy(&human.stdout);
    assert!(
        text.contains("rig 0.1."),
        "expected rig 0.1.x header in: {text}"
    );
    assert!(
        text.contains("Skills"),
        "expected Skills section in: {text}"
    );

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn planned_subcommands_fail_with_not_yet_implemented() {
    for sub in ["update", "migrate", "studio"] {
        let out = rig().arg(sub).output().unwrap();
        assert!(!out.status.success(), "{sub} should fail");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.to_lowercase().contains("not yet implemented"),
            "{sub} stderr missing message: {stderr}"
        );
    }
}

#[test]
fn new_creates_empty_monorepo_and_refuses_non_empty_target() {
    let root = temp_dir("new-mono");
    let repo = root.join("demo-mono");

    let out = rig()
        .args(["new", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert_ok(&out, "rig new demo-mono");

    // Root files and directories
    let cargo_toml = fs::read_to_string(repo.join("Cargo.toml")).unwrap();
    assert!(cargo_toml.contains("[workspace]"));
    assert!(cargo_toml.contains("members = []"));
    assert!(cargo_toml.contains("resolver = \"2\""));
    assert!(cargo_toml.contains("[workspace.dependencies]"));

    let gitignore = fs::read_to_string(repo.join(".gitignore")).unwrap();
    assert!(gitignore.contains("/target"));
    assert!(gitignore.contains("/.scratch/*/verification/"));

    let agents = fs::read_to_string(repo.join("AGENTS.md")).unwrap();
    assert!(agents.contains("GLOSSARY-MAP.md"));
    assert!(agents.contains("rig:desktop-egui"));
    assert!(agents.contains("rig:workspace"));

    let map = fs::read_to_string(repo.join("GLOSSARY-MAP.md")).unwrap();
    assert!(map.contains("| Slug | App-type | Source | Planning | Glossary | Tests |"));
    assert!(map.contains("| workspace | rig:workspace | `.` | `.scratch/workspace/` | `.scratch/workspace/GLOSSARY.md` | `cargo test --workspace` |"));

    assert!(repo.join("apps").is_dir());
    assert!(repo.join(".scratch/_feedback").is_dir());
    assert!(repo.join(".scratch/workspace/roadmap.md").is_file());
    assert!(repo.join(".scratch/workspace/GLOSSARY.md").is_file());
    assert!(repo.join(".scratch/workspace/inbox.md").is_file());
    assert!(repo.join(".scratch/workspace/issues").is_dir());
    assert!(repo.join(".scratch/workspace/issues/archive").is_dir());

    // Refuses to overwrite existing non-empty directory
    let rerun = rig()
        .args(["new", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!rerun.status.success(), "expected non-empty dir rejection");
    let stderr = String::from_utf8_lossy(&rerun.stderr);
    assert!(
        stderr.to_lowercase().contains("exists") || stderr.to_lowercase().contains("non-empty"),
        "unexpected stderr: {stderr}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn add_app_desktop_egui_scaffolds_first_and_second_apps_and_rejects_invalid() {
    let root = temp_dir("add-app");
    let repo = root.join("demo");

    let new_out = rig()
        .args(["new", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert_ok(&new_out, "rig new demo");

    // Add unrelated workspace config to verify Cargo.toml preservation.
    let cargo_path = repo.join("Cargo.toml");
    let mut cargo_content = fs::read_to_string(&cargo_path).unwrap();
    cargo_content.push_str("\n[profile.release]\nlto = true\n");
    fs::write(&cargo_path, &cargo_content).unwrap();

    // Add first app
    let add1 = rig()
        .current_dir(&repo)
        .args(["add", "app", "--desktop-egui", "sample-app"])
        .output()
        .unwrap();
    assert_ok(&add1, "rig add app --desktop-egui sample-app");

    assert!(repo.join("apps/sample-app/Cargo.toml").is_file());
    assert!(repo.join("apps/sample-app/src/main.rs").is_file());
    let app_cargo = fs::read_to_string(repo.join("apps/sample-app/Cargo.toml")).unwrap();
    assert!(app_cargo.contains("features = [\"desktop-egui\"]"));
    assert!(app_cargo.contains("eframe.workspace = true"));
    assert!(app_cargo.contains("serde_json.workspace = true"));

    let app_main = fs::read_to_string(repo.join("apps/sample-app/src/main.rs")).unwrap();
    assert!(app_main.contains("rig_bridge::desktop_egui::"));
    assert!(app_main.contains("begin_frame"));
    assert!(app_main.contains("take_mutations"));
    assert!(app_main.contains("finish_frame"));

    assert!(repo.join(".scratch/sample-app/roadmap.md").is_file());
    assert!(repo.join(".scratch/sample-app/GLOSSARY.md").is_file());
    assert!(repo.join(".scratch/sample-app/inbox.md").is_file());
    assert!(repo.join(".scratch/sample-app/issues").is_dir());
    assert!(repo.join(".scratch/sample-app/issues/archive").is_dir());

    // Add second app and verify no duplication in [workspace.dependencies]
    let add2 = rig()
        .current_dir(&repo)
        .args(["add", "app", "--desktop-egui", "second-app"])
        .output()
        .unwrap();
    assert_ok(&add2, "rig add app --desktop-egui second-app");

    let root_cargo = fs::read_to_string(&cargo_path).unwrap();
    assert!(root_cargo.contains("\"apps/sample-app\""));
    assert!(root_cargo.contains("\"apps/second-app\""));
    assert!(root_cargo.contains("[profile.release]\nlto = true"));
    assert_eq!(root_cargo.matches("rig-bridge =").count(), 1);
    assert_eq!(root_cargo.matches("eframe =").count(), 1);
    assert_eq!(root_cargo.matches("serde_json =").count(), 1);

    let map = fs::read_to_string(repo.join("GLOSSARY-MAP.md")).unwrap();
    assert!(map.contains("| sample-app | rig:desktop-egui | `apps/sample-app/` | `.scratch/sample-app/` | `.scratch/sample-app/GLOSSARY.md` | `cargo test -p sample-app` |"));
    assert!(map.contains("| second-app | rig:desktop-egui | `apps/second-app/` | `.scratch/second-app/` | `.scratch/second-app/GLOSSARY.md` | `cargo test -p second-app` |"));

    // Snapshot files before invalid invocations to verify no partial writes
    let cargo_before = fs::read_to_string(&cargo_path).unwrap();
    let map_before = fs::read_to_string(repo.join("GLOSSARY-MAP.md")).unwrap();

    // Duplicate name rejected
    let dup = rig()
        .current_dir(&repo)
        .args(["add", "app", "--desktop-egui", "sample-app"])
        .output()
        .unwrap();
    assert!(!dup.status.success(), "duplicate app should fail");

    // Reserved name rejected
    let reserved = rig()
        .current_dir(&repo)
        .args(["add", "app", "--desktop-egui", "workspace"])
        .output()
        .unwrap();
    assert!(!reserved.status.success(), "reserved name should fail");
    assert!(!repo.join("apps/workspace").exists());

    // Invalid name rejected
    for bad_name in ["BadName", "1app", "bad/name", "bad..name", "-leading"] {
        let bad = rig()
            .current_dir(&repo)
            .args(["add", "app", "--desktop-egui", bad_name])
            .output()
            .unwrap();
        assert!(!bad.status.success(), "invalid name {bad_name} should fail");
    }

    assert_eq!(fs::read_to_string(&cargo_path).unwrap(), cargo_before);
    assert_eq!(
        fs::read_to_string(repo.join("GLOSSARY-MAP.md")).unwrap(),
        map_before
    );

    // Outside workspace rejected
    let outside = root.join("not-a-workspace");
    fs::create_dir_all(&outside).unwrap();
    let out_ws = rig()
        .current_dir(&outside)
        .args(["add", "app", "--desktop-egui", "orphan-app"])
        .output()
        .unwrap();
    assert!(!out_ws.status.success(), "outside workspace should fail");
    assert!(!outside.join("apps/orphan-app").exists());

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn add_app_respects_rig_bridge_path_override() {
    let root = temp_dir("bridge-override");
    let repo = root.join("demo");
    let fake_bridge = root.join("custom-bridge");
    fs::create_dir_all(&fake_bridge).unwrap();
    fs::write(
        fake_bridge.join("Cargo.toml"),
        "[package]\nname = \"rig-bridge\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();

    let new_out = rig()
        .args(["new", repo.to_str().unwrap()])
        .output()
        .unwrap();
    assert_ok(&new_out, "rig new demo");

    let add = rig()
        .current_dir(&repo)
        .args([
            "add",
            "app",
            "--desktop-egui",
            "custom-app",
            "--rig-bridge-path",
            fake_bridge.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_ok(&add, "rig add app with --rig-bridge-path");

    let root_cargo = fs::read_to_string(repo.join("Cargo.toml")).unwrap();
    let canonical = fs::canonicalize(&fake_bridge).unwrap();
    assert!(
        root_cargo.contains(&format!("path = \"{}\"", canonical.display())),
        "expected custom bridge path in:\n{root_cargo}"
    );

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn skills_folder_conflict_backup_and_idempotence() {
    let root = temp_dir("skills-folder");
    let home = root.join("home");
    let project = root.join("project");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(project.join(".agents/skills/unrelated")).unwrap();
    fs::create_dir_all(project.join(".agents/skills/ticket")).unwrap();
    fs::write(
        project.join(".agents/skills/ticket/SKILL.md"),
        "custom ticket skill\n",
    )
    .unwrap();

    // Conflict without --replace must fail and leave other skills untouched.
    let fail = rig()
        .env("HOME", &home)
        .args(["skills", "-f", project.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!fail.status.success(), "expected conflict failure");
    assert!(!project.join(".agents/skills/implement").exists());

    // With --replace: backs up custom skill and installs all skills.
    let ok = rig()
        .env("HOME", &home)
        .args(["skills", "-f", project.to_str().unwrap(), "--replace"])
        .output()
        .unwrap();
    assert_ok(&ok, "rig skills -f --replace");
    assert!(project.join(".agents/skills/implement/SKILL.md").is_file());
    assert!(project.join(".agents/skills/unrelated").is_dir());

    // Verify backup contains the original custom text.
    let state_dir = home.join(".local/state/ai-coding-tools");
    let mut found_backup = false;
    for entry in fs::read_dir(&state_dir).unwrap() {
        let p = entry.unwrap().path().join("ticket/SKILL.md");
        if p.is_file() && fs::read_to_string(&p).unwrap() == "custom ticket skill\n" {
            found_backup = true;
        }
    }
    assert!(found_backup, "backup of custom ticket/SKILL.md not found");

    // Rerun is idempotent (0 updated).
    let rerun = rig()
        .env("HOME", &home)
        .args(["skills", "-f", project.to_str().unwrap()])
        .output()
        .unwrap();
    assert_ok(&rerun, "rig skills -f idempotent");
    let stdout = String::from_utf8_lossy(&rerun.stdout);
    assert!(stdout.contains("0 updated"), "expected 0 updated: {stdout}");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn skills_global_links_and_refuses_foreign_symlinks() {
    let root = temp_dir("skills-global");
    let home = root.join("home");
    let foreign = root.join("foreign");
    fs::create_dir_all(home.join(".agents/skills")).unwrap();
    fs::create_dir_all(&foreign).unwrap();

    // Foreign symlink must be refused even with --replace.
    symlink(&foreign, home.join(".agents/skills/review")).unwrap();
    let refused = rig()
        .env("HOME", &home)
        .args(["skills", "-g", "--replace"])
        .output()
        .unwrap();
    assert!(!refused.status.success(), "must refuse foreign symlink");
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("Refusing to overwrite symlink"),
        "unexpected stderr: {stderr}"
    );

    // Removing foreign symlink allows global install.
    fs::remove_file(home.join(".agents/skills/review")).unwrap();
    let ok = rig()
        .env("HOME", &home)
        .args(["skills", "--global"])
        .output()
        .unwrap();
    assert_ok(&ok, "rig skills --global");
    let link = home.join(".agents/skills/review");
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink(),
        "expected symlink"
    );
    assert!(Path::new(&link).join("SKILL.md").is_file());

    // Conflicting flags must fail.
    let bad = rig()
        .env("HOME", &home)
        .args(["skills", "-g", "-f", root.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!bad.status.success(), "expected -g -f to fail");

    let _ = fs::remove_dir_all(&root);
}
