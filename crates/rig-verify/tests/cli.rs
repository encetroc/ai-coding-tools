use std::process::Command;
#[test]
fn cli() {
    let root = std::env::temp_dir().join(format!("dc-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_rig-verify"))
            .current_dir(&root)
            .env("PATH", "/nonexistent")
            .args(args)
            .output()
            .unwrap()
    };
    assert!(String::from_utf8_lossy(&run(&["--version"]).stdout).contains("rig-verify 1."));
    assert!(
        run(&[
            "run",
            "--contains",
            "data",
            "$HOME",
            "--exit",
            "3",
            "--",
            "/bin/sh",
            "-c",
            "echo \"$1\" >data; exit 3",
            "sh",
            "$HOME"
        ])
        .status
        .success()
    );
    assert!(
        !run(&["run", "--file", "missing", "--", "/bin/true"])
            .status
            .success()
    );
    assert!(
        !run(&["run", "--app", "../bad", "--", "/bin/true"])
            .status
            .success()
    );
    std::os::unix::fs::symlink("/tmp", root.join("unsafe")).unwrap();
    assert!(
        !run(&["run", "--out", "unsafe", "--", "/bin/true"])
            .status
            .success()
    );
    std::fs::remove_dir_all(root).unwrap();
}
