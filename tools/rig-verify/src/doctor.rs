use crate::core::report;
use crate::core::*;
use crate::desktop::wayland;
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
    let mut gpu = json!({"dri": "missing"});
    if let Ok(entries) = fs::read_dir("/dev/dri") {
        gpu["dri"] = json!("present, untested");
        for e in entries.flatten() {
            gpu[e.file_name().to_string_lossy().to_string()] = device(&e.path());
        }
    }
    let os_release = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let manager = if present("pacman") {
        "pacman"
    } else {
        "unknown"
    };
    json!({
        "os": env::consts::OS,
        "arch": env::consts::ARCH,
        "distribution": os_release.lines().find(|l| l.starts_with("PRETTY_NAME=")),
        "package_manager": manager,
        "gpu": gpu,
        "host_renderer": host_renderer(),
        "wayland_display_set": env::var_os("WAYLAND_DISPLAY").is_some(),
        "niri_socket_set": env::var_os("NIRI_SOCKET").is_some(),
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
            let mut sub = json!({});
            wayland::Nested::new(&dir)?.probe(&dir, &mut sub)?;
            if let Some(obj) = sub.as_object() {
                for (k, val) in obj {
                    v[k] = val.clone();
                }
            }
            if let Some(out) = sub.get("output") {
                v["wayland_output"] = out.clone();
            }
        }
        if name == "headless" {
            let mut sub = json!({});
            wayland::Headless::new(&dir)?.probe(&dir, &mut sub)?;
            if let Some(obj) = sub.as_object() {
                for (k, val) in obj {
                    v[k] = val.clone();
                }
            }
            if let Some(out) = sub.get("output") {
                v["headless_output"] = out.clone();
            }
        }
        Ok(())
    })();
    fs::remove_dir_all(&dir)?;
    ensure!(!dir.exists(), "cleanup failed");
    result
}
pub fn doctor(a: &Args) -> Result<V> {
    let mut v = host();
    let only_headless = has(a, "--headless");
    let only_wayland = has(a, "--wayland") || has(a, "--gui") || has(a, "--desktop");
    let check_all = !only_headless && !only_wayland;
    let want_wayland = check_all || only_wayland;
    let want_headless = check_all || only_headless;
    let preview = has(a, "--preview");

    for name in [
        "niri",
        "labwc",
        "wayland-info",
        "vulkaninfo",
        "pipewire",
        "pacman",
    ] {
        v["commands"][name] = json!(present(name));
    }

    let mut packages: Vec<&str> = Vec::new();
    if want_wayland {
        packages.push("niri");
    }
    if want_headless {
        packages.push("labwc");
    }
    packages.push("wayland-utils");
    v["packages"] = json!(packages);
    v["installation"] = json!(format!(
        "manual. On CachyOS use sudo pacman -S --needed {}",
        packages.join(" ")
    ));
    v["input"] = if only_headless {
        json!("zwlr_virtual_pointer_v1 + zwp_virtual_keyboard_v1 (requires labwc)")
    } else if only_wayland {
        json!("zwlr_virtual_pointer_v1 (requires verified nested niri)")
    } else {
        json!("zwlr_virtual_pointer_v1 + zwp_virtual_keyboard_v1 (niri / labwc)")
    };
    v["cli"] = json!(env!("CARGO_PKG_VERSION"));
    v["protocol"] = json!(1);
    v["schema"] = json!(1);
    v["preview"] = json!(preview);
    v["scope"] = json!(if only_headless {
        "headless"
    } else if only_wayland {
        "wayland"
    } else {
        "all"
    });

    for (name, enabled) in [
        ("cli", true),
        ("wayland", want_wayland && !preview),
        ("headless", want_headless && !preview),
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

fn color_enabled() -> bool {
    env::var_os("NO_COLOR").is_none() && unsafe { libc::isatty(1) != 0 }
}

pub fn print_human(v: &V, tool: &str) {
    let color = color_enabled();
    let ok_mark = if color { "\x1b[32m✔\x1b[0m" } else { "✔" };
    let fail_mark = if color { "\x1b[31m✖\x1b[0m" } else { "✖" };
    let skip_mark = if color { "\x1b[33m–\x1b[0m" } else { "-" };
    let bold = |s: &str| {
        if color {
            format!("\x1b[1m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    };
    let dim = |s: &str| {
        if color {
            format!("\x1b[2m{s}\x1b[0m")
        } else {
            s.to_string()
        }
    };

    let version = if tool == "rig" {
        v["rig"]
            .as_str()
            .or_else(|| v["cli"].as_str())
            .unwrap_or(env!("CARGO_PKG_VERSION"))
    } else {
        v["cli"].as_str().unwrap_or(env!("CARGO_PKG_VERSION"))
    };
    let preview = v["preview"].as_bool().unwrap_or(false);
    let scope = v["scope"].as_str().unwrap_or("all");
    let want_wayland = scope == "all" || scope == "wayland";
    let want_headless = scope == "all" || scope == "headless";

    println!(
        "{} {}",
        bold(&format!("{tool} {version}")),
        dim("(protocol 1, evidence 1)")
    );

    let mut missing_pkgs: Vec<&str> = Vec::new();
    let mut actions: Vec<String> = Vec::new();
    let add_pkg = |pkg: &'static str, list: &mut Vec<&str>| {
        if !list.contains(&pkg) {
            list.push(pkg);
        }
    };

    println!("\n{}", bold("Core"));
    let cli_ok = v["checks"]["cli"] == "verified";
    if cli_ok {
        println!("  {ok_mark} CLI runner & offline report generation");
    } else {
        let err = v["errors"]["cli"].as_str().unwrap_or("failed");
        println!("  {fail_mark} CLI runner & offline report generation ({err})");
    }

    let dri_ok = v["gpu"]["dri"].as_str() == Some("present, untested");
    if dri_ok {
        println!("  {ok_mark} GPU devices (/dev/dri)");
    } else {
        println!("  {fail_mark} GPU devices (/dev/dri missing)");
    }

    if let Some(devs) = v["host_renderer"]["devices"].as_array() {
        let names: Vec<&str> = devs.iter().filter_map(|d| d["name"].as_str()).collect();
        println!("  {ok_mark} Vulkan adapters ({})", names.join(", "));
    } else if v["commands"]["vulkaninfo"] == true {
        println!("  {skip_mark} Vulkan adapters (none reported by vulkaninfo)");
    } else {
        println!("  {skip_mark} Vulkan adapters (install vulkan-tools for GPU diagnostics)");
    }

    let has_wl_info = v["commands"]["wayland-info"] == true;
    let has_niri = v["commands"]["niri"] == true;
    let has_labwc = v["commands"]["labwc"] == true;
    let has_wl_display = v["wayland_display_set"] == true;

    if want_wayland {
        println!(
            "\n{}",
            bold("Visible GUI (--gui / --wayland · nested niri)")
        );
        if has_wl_display {
            println!("  {ok_mark} WAYLAND_DISPLAY is set");
        } else {
            println!("  {fail_mark} WAYLAND_DISPLAY is not set");
            actions.push(
                "Run inside an active Wayland session to use visible nested niri (--gui / --wayland)."
                    .into(),
            );
        }
        if has_niri {
            println!("  {ok_mark} niri");
        } else {
            println!("  {fail_mark} niri (missing)");
            add_pkg("niri", &mut missing_pkgs);
        }
        if has_wl_info {
            println!("  {ok_mark} wayland-info (wayland-utils)");
        } else {
            println!("  {fail_mark} wayland-info (missing wayland-utils)");
            add_pkg("wayland-utils", &mut missing_pkgs);
        }
        match v["checks"]["wayland"].as_str() {
            Some("verified") => {
                let geom = format_output(&v["wayland_output"]);
                println!("  {ok_mark} Nested niri session, IPC, input & screenshot{geom}");
            }
            Some("blocked") => {
                let err = v["errors"]["wayland"].as_str().unwrap_or("blocked");
                println!("  {fail_mark} Nested niri probe failed: {err}");
            }
            _ if preview => {
                println!("  {skip_mark} Live nested niri probe skipped (--preview)");
            }
            _ => {}
        }
    }

    if want_headless {
        println!("\n{}", bold("Headless GUI (--headless · labwc)"));
        if has_labwc {
            println!("  {ok_mark} labwc");
        } else {
            println!("  {fail_mark} labwc (missing)");
            add_pkg("labwc", &mut missing_pkgs);
        }
        if has_wl_info {
            println!("  {ok_mark} wayland-info (wayland-utils)");
        } else {
            println!("  {fail_mark} wayland-info (missing wayland-utils)");
            add_pkg("wayland-utils", &mut missing_pkgs);
        }
        match v["checks"]["headless"].as_str() {
            Some("verified") => {
                let geom = format_output(&v["headless_output"]);
                println!("  {ok_mark} Headless labwc session, screencopy & input{geom}");
            }
            Some("blocked") => {
                let err = v["errors"]["headless"].as_str().unwrap_or("blocked");
                println!("  {fail_mark} Headless labwc probe failed: {err}");
            }
            _ if preview => {
                println!("  {skip_mark} Live headless labwc probe skipped (--preview)");
            }
            _ => {}
        }
    }

    if let Some(skills) = v.get("skills").and_then(V::as_object) {
        println!("\n{}", bold("Skills"));
        let dir = skills
            .get("dir")
            .and_then(V::as_str)
            .unwrap_or("~/.agents/skills");
        let installed = skills
            .get("installed")
            .and_then(V::as_array)
            .map(|a| a.len())
            .unwrap_or(0);
        let missing = skills
            .get("missing")
            .and_then(V::as_array)
            .cloned()
            .unwrap_or_default();
        if missing.is_empty() && installed > 0 {
            println!("  {ok_mark} {installed} skills ready in {dir}");
        } else {
            let names: Vec<&str> = missing.iter().filter_map(V::as_str).collect();
            println!(
                "  {skip_mark} {installed} skills in {dir} (missing: {})",
                if names.is_empty() {
                    "none".into()
                } else {
                    names.join(", ")
                }
            );
            actions.push("Run `rig skills -g` to link global skills into ~/.agents/skills.".into());
        }
    }

    println!("\n{}", bold("Optional"));
    if v["commands"]["vulkaninfo"] == true {
        println!("  {ok_mark} vulkaninfo (vulkan-tools)");
    } else {
        println!("  {skip_mark} vulkaninfo (optional: sudo pacman -S --needed vulkan-tools)");
    }
    if v["commands"]["pipewire"] == true {
        println!("  {ok_mark} pipewire");
    } else {
        println!("  {skip_mark} pipewire (not found)");
    }

    if !missing_pkgs.is_empty() {
        actions.insert(
            0,
            format!("sudo pacman -S --needed {}", missing_pkgs.join(" ")),
        );
    }

    println!();
    if v["status"] == "failed" {
        println!("{} Some checks failed.", fail_mark);
    } else if !missing_pkgs.is_empty() || !actions.is_empty() {
        println!("{} Missing requirements detected.", fail_mark);
    } else if preview {
        println!(
            "{} Preview passed (run `{tool} doctor` without --preview to run live GUI probes).",
            ok_mark
        );
    } else {
        println!("{} All checks passed.", ok_mark);
    }

    if !actions.is_empty() {
        println!("\n{}", bold("What to do:"));
        for step in actions {
            println!("  • {step}");
        }
    }
}

fn format_output(out: &V) -> String {
    let w = out["logical"]["width"].as_u64();
    let h = out["logical"]["height"].as_u64();
    let s = out["logical"]["scale"].as_f64();
    match (w, h, s) {
        (Some(w), Some(h), Some(s)) => format!(" ({w}x{h} @ {s}x)"),
        _ => String::new(),
    }
}

#[test]
fn missing_gpu() {
    assert_eq!(device(Path::new("/dev/no-rig-verify-gpu")), "missing");
}
