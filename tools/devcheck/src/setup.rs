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
fn host_renderer() -> V {
    if !present("vulkaninfo") {
        return json!("unknown");
    }
    let Ok(out) = Command::new("vulkaninfo").arg("--summary").output() else {
        return json!("unknown");
    };
    if !out.status.success() {
        return json!("unknown");
    }
    parse_vulkan_summary(&String::from_utf8_lossy(&out.stdout))
}
fn parse_vulkan_summary(text: &str) -> V {
    let mut devices = Vec::new();
    let mut name: Option<String> = None;
    let mut driver: Option<String> = None;
    let mut kind: Option<String> = None;
    let flush = |devices: &mut Vec<V>,
                 name: &mut Option<String>,
                 driver: &mut Option<String>,
                 kind: &mut Option<String>| {
        if let Some(n) = name.take() {
            let k = kind.take().unwrap_or_else(|| "unknown".into());
            let class = if k.contains("CPU") || n.to_lowercase().contains("llvmpipe") {
                "software"
            } else if k.contains("GPU") {
                "hardware"
            } else {
                "unknown"
            };
            devices.push(json!({
                "name": n,
                "driver": driver.take().unwrap_or_else(|| "unknown".into()),
                "type": k,
                "class": class,
            }));
        }
    };
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("GPU") && t.ends_with(':') {
            flush(&mut devices, &mut name, &mut driver, &mut kind);
        } else if let Some(val) = t
            .strip_prefix("deviceName")
            .and_then(|v| v.split_once('='))
            .map(|(_, v)| v.trim())
        {
            name = Some(val.to_string());
        } else if let Some(val) = t
            .strip_prefix("driverInfo")
            .and_then(|v| v.split_once('='))
            .map(|(_, v)| v.trim())
        {
            driver = Some(val.to_string());
        } else if let Some(val) = t
            .strip_prefix("deviceType")
            .and_then(|v| v.split_once('='))
            .map(|(_, v)| v.trim())
        {
            kind = Some(val.to_string());
        }
    }
    flush(&mut devices, &mut name, &mut driver, &mut kind);
    if devices.is_empty() {
        json!("unknown")
    } else {
        json!({"api": "vulkan", "devices": devices})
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
        "host_renderer": host_renderer(),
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
        if name == "headless" {
            wayland::Headless::new(&dir)?.probe(&dir, v)?;
        }
        Ok(())
    })();
    fs::remove_dir_all(&dir)?;
    ensure!(!dir.exists(), "cleanup failed");
    result
}
pub fn doctor(a: &Args) -> Result<V> {
    let mut v = host();
    let headless = has(a, "--headless");
    let wayland = !headless && (has(a, "--wayland") || has(a, "--gui"));
    v["x11_compiled"] = json!(false);
    if headless {
        for name in ["labwc", "wayland-info", "vulkaninfo", "pacman"] {
            v["commands"][name] = json!(present(name));
        }
        v["packages"] = json!(["labwc", "wayland-utils"]);
        v["installation"] =
            json!("manual. On CachyOS use sudo pacman -S --needed labwc wayland-utils");
        v["input"] = json!("zwlr_virtual_pointer_v1 + zwp_virtual_keyboard_v1 (requires labwc)");
    } else if wayland {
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
        ("headless", headless && !has(a, "--preview")),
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
