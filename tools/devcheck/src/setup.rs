use super::*;
fn present(c: &str) -> bool {
    env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| {
        p.join(c)
            .metadata()
            .is_ok_and(|m| m.is_file() && m.mode() & 0o111 != 0)
    })
}
fn device(p: &Path) -> V {
    if !p.exists() {
        return json!("missing");
    }
    match fs::OpenOptions::new().read(true).write(true).open(p) {
        Ok(_) => json!("present, untested"),
        Err(_) => json!("blocked"),
    }
}
pub fn host() -> V {
    let mut gpu = json!({"dxg":device(Path::new("/dev/dxg")),"dri":"missing"});
    if let Ok(entries) = fs::read_dir("/dev/dri") {
        gpu["dri"] = json!("present, untested");
        for e in entries.flatten() {
            gpu[e.file_name().to_string_lossy().to_string()] = device(&e.path());
        }
    }
    let os_release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let kernel = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let manager = if present("pacman") {
        "pacman"
    } else {
        "unknown"
    };
    json!({
        "os": env::consts::OS,
        "arch": env::consts::ARCH,
        "distribution": os_release.lines().find(|l|l.starts_with("PRETTY_NAME=")),
        "package_manager": manager,
        "gpu": gpu,
        "host_renderer": "unknown",
        "wayland_display_set": env::var_os("WAYLAND_DISPLAY").is_some(),
        "niri_socket_set": env::var_os("NIRI_SOCKET").is_some(),
        "wsl": kernel.to_lowercase().contains("microsoft")
    })
}
fn probe(name: &str, v: &mut V) -> Result<()> {
    // Leave room for niri’s IPC filename within sockaddr_un.sun_path.
    let dir = runtime()?.join(&random()?[..20]);
    fs::create_dir(&dir)?;
    let result = (|| -> Result<()> {
        let mut c = owned(Command::new("/bin/true").env_clear())?;
        ensure!(c.wait()?.success(), "child failed");
        let d = json!({"schema":1,"steps":[],"status":"passed"});
        atomic(&dir.join("results.json"), d.to_string())?;
        report::render(&dir, &report::load(&dir)?)?;
        ensure!(
            fs::read_to_string(dir.join("report.html"))?.contains("Manual acceptance pending"),
            "report failed"
        );
        if name == "wayland" {
            wayland::Nested::new(&dir)?.probe(&dir, v)?;
        }
        Ok(())
    })();
    fs::remove_dir_all(&dir)?;
    ensure!(!dir.exists(), "cleanup failed");
    result
}
pub fn doctor(a: &Args) -> Result<V> {
    let mut v = host();
    let wayland = has(a, "--wayland") || has(a, "--gui");
    v["x11_compiled"] = json!(false);
    if wayland {
        for name in ["niri", "wayland-info", "vulkaninfo", "pipewire", "pacman"] {
            v["commands"][name] = json!(present(name));
        }
        v["packages"] = json!(["niri", "wayland-utils"]);
        v["installation"] =
            json!("manual. On CachyOS use sudo pacman -S --needed niri wayland-utils");
        v["input"] = json!("zwlr_virtual_pointer_v1 (requires verified nested niri)");
    }
    v["cli"] = json!(env!("CARGO_PKG_VERSION"));
    v["protocol"] = json!(1);
    v["schema"] = json!(1);
    for (name, enabled) in [
        ("cli", true),
        ("gui", false),
        ("wayland", wayland && !has(a, "--preview")),
    ] {
        v["checks"][name] = if !enabled {
            json!("not applicable")
        } else if let Err(e) = probe(name, &mut v) {
            v["status"] = json!("failed");
            v["errors"][name] = json!(format!("{e:#}"));
            json!("blocked")
        } else {
            json!("verified")
        };
    }
    Ok(v)
}
#[test]
fn missing_gpu() {
    assert_eq!(device(Path::new("/dev/no-devcheck-gpu")), "missing");
}
