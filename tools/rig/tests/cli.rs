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
    for expected in ["doctor", "skills", "new", "update", "migrate", "studio"] {
        assert!(help_out.contains(expected), "help missing {expected}");
    }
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
    for sub in ["new", "update", "migrate", "studio"] {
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
