use serde_json::Value;
use std::process::Command;

fn check(args: &[&str], code: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_devcheck"))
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
    let preview = check(&["setup", "--wayland", "--preview"], 0);
    assert_eq!(preview["checks"]["wayland"], "not applicable");
    assert_eq!(preview["commands"]["niri"], false);
    assert!(preview.get("x11grab").is_none());
    let failure = check(&["doctor", "--wayland"], 1);
    assert_eq!(failure["checks"]["cli"], "verified");
    assert_eq!(failure["checks"]["wayland"], "blocked");
    assert!(
        failure["errors"]["wayland"]
            .as_str()
            .unwrap()
            .contains("WAYLAND_DISPLAY")
    );
    assert_eq!(
        check(&["doctor", "--gui"], 1)["checks"]["wayland"],
        "blocked"
    );
}

#[test]
fn no_ambiguous_routes() {
    for args in [
        ["start", "--cli", "--wayland"],
        ["setup", "--gui", "--wayland"],
        ["start", "--wayland", "--headless"],
    ] {
        assert_eq!(check(&args, 2)["error"], "conflicting display modes");
    }
    let headless_preview = check(&["setup", "--headless", "--preview"], 0);
    assert_eq!(headless_preview["checks"]["headless"], "not applicable");
    assert_eq!(headless_preview["commands"]["labwc"], false);
    let headless_fail = check(&["doctor", "--headless"], 1);
    assert_eq!(headless_fail["checks"]["headless"], "blocked");
}

#[test]
fn failed_wayland_launch_records_backend_and_never_runs_child() {
    let root = std::env::temp_dir().join(format!("devcheck-wayland-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_devcheck"))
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
