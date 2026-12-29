use serde_json::Value;
use std::process::Command;

fn check(args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rig-verify"))
        .env_remove("WAYLAND_DISPLAY")
        .env("PATH", "/nonexistent")
        .args(args)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(code));
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn preview_and_missing_parent() {
    let preview = check(&["doctor", "--wayland", "--preview", "--json"], 0);
    assert_eq!(preview["checks"]["wayland"], "not applicable");
    assert_eq!(preview["commands"]["niri"], false);
    assert!(preview.get("x11_compiled").is_none());
    assert!(preview.get("wsl").is_none());
    assert!(preview["gpu"].get("dxg").is_none());

    let failure = check(&["doctor", "--wayland", "--json"], 1);
    assert_eq!(failure["checks"]["cli"], "verified");
    assert_eq!(failure["checks"]["wayland"], "blocked");
    assert!(
        failure["errors"]["wayland"]
            .as_str()
            .unwrap()
            .contains("WAYLAND_DISPLAY")
    );
    assert_eq!(
        check(&["doctor", "--gui", "--json"], 1)["checks"]["wayland"],
        "blocked"
    );
}

#[test]
fn doctor_human_checklist() {
    let output = Command::new(env!("CARGO_BIN_EXE_rig-verify"))
        .env_remove("WAYLAND_DISPLAY")
        .env("PATH", "/nonexistent")
        .args(["doctor", "--preview"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("✔ CLI runner"));
    assert!(text.contains("✖ niri"));
    assert!(text.contains("✖ labwc"));
    assert!(text.contains("sudo pacman -S --needed niri wayland-utils labwc"));
}

#[test]
fn no_ambiguous_routes() {
    for args in [
        ["start", "--cli", "--wayland"],
        ["doctor", "--gui", "--wayland"],
        ["start", "--wayland", "--headless"],
    ] {
        assert_eq!(check(&args, 2)["error"], "conflicting display modes");
    }
    let headless_preview = check(&["doctor", "--headless", "--preview", "--json"], 0);
    assert_eq!(headless_preview["checks"]["headless"], "not applicable");
    assert_eq!(headless_preview["commands"]["labwc"], false);
    let headless_fail = check(&["doctor", "--headless", "--json"], 1);
    assert_eq!(headless_fail["checks"]["headless"], "blocked");
}

#[test]
fn failed_wayland_launch_records_backend_and_never_runs_child() {
    let root = std::env::temp_dir().join(format!("rig-verify-wayland-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rig-verify"))
        .current_dir(&root)
        .env_remove("WAYLAND_DISPLAY")
        .args(["run", "--wayland", "--", "/usr/bin/touch", "unexpected"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!root.join("unexpected").exists());
    let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
    let path = root
        .join(summary["report"].as_str().unwrap())
        .with_file_name("results.json");
    let report: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert_eq!(report["environment"]["display_backend"], "nested-niri");
    assert_eq!(report["status"], "failed");
    std::fs::remove_dir_all(root).unwrap();
}
