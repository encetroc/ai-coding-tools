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
    json!({"os":env::consts::OS,"arch":env::consts::ARCH,"distribution":fs::read_to_string("/etc/os-release").unwrap_or_default().lines().find(|l|l.starts_with("PRETTY_NAME=")),"package_manager":if present("apt-get"){"apt"}else{"unknown"},"gpu":gpu,"host_renderer":"unknown"})
}
fn packages() -> Vec<(&'static str, &'static str)> {
    vec![("Xvfb", "xvfb"), ("ffmpeg", "ffmpeg"), ("xauth", "xauth")]
}
fn probe(gui: bool, v: &mut V) -> Result<()> {
    let dir = runtime()?.join(random()?);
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
        if gui {
            let mut x = desktop::Display::new(&dir)?;
            x.probe(&dir)?;
            v["host_renderer"] = x.renderer();
        }
        Ok(())
    })();
    fs::remove_dir_all(&dir)?;
    ensure!(!dir.exists(), "cleanup failed");
    result
}
pub fn doctor(a: &Args) -> Result<V> {
    let gui = has(a, "--gui");
    let setup = a[0] == "setup";
    let mut v = host();
    v["cli"] = json!(env!("CARGO_PKG_VERSION"));
    v["protocol"] = json!(1);
    v["schema"] = json!(1);
    let missing: Vec<_> = packages()
        .into_iter()
        .filter(|(k, _)| !present(k))
        .map(|(_, p)| p)
        .collect();
    if setup && gui && !missing.is_empty() {
        eprintln!(
            "Proposed Ubuntu install: sudo -n apt-get install -y --no-install-recommends {}",
            missing.join(" ")
        );
        if !has(a, "--preview")
            && uid() != 0
            && fs::read_to_string("/etc/os-release")?
                .lines()
                .any(|l| l == "ID=ubuntu")
            && Command::new("/usr/bin/sudo")
                .args([
                    "-n",
                    "/usr/bin/apt-get",
                    "install",
                    "-y",
                    "--no-install-recommends",
                ])
                .args(&missing)
                .stdout(std::fs::File::options().write(true).open("/dev/stderr")?)
                .status()
                .is_ok_and(|s| s.success())
        {
            v["installation"] = json!("installed")
        } else {
            v["installation"] = json!(
                "not installed. Review preview and authorize Ubuntu packages as a non-root user"
            )
        }
    }
    for (k, _) in
        packages()
            .into_iter()
            .chain([("python3", ""), ("cargo", ""), ("git", ""), ("sudo", "")])
    {
        v["commands"][k] = json!(if present(k) {
            "present, untested"
        } else {
            "missing"
        })
    }
    v["x11grab"] = json!(if !present("ffmpeg") {
        "missing"
    } else if Command::new("ffmpeg")
        .arg("-devices")
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("x11grab"))
    {
        "verified"
    } else {
        "blocked"
    });
    for (name, enabled) in [("cli", true), ("gui", gui)] {
        v["checks"][name] = if !enabled {
            json!("not applicable")
        } else if let Err(e) = probe(name == "gui", &mut v) {
            v["status"] = json!("failed");
            v["errors"][name] = json!(format!("{e:#}"));
            json!("blocked")
        } else {
            json!("verified")
        };
    }
    if v["checks"]["gui"] == "verified" {
        for (k, _) in packages() {
            v["commands"][k] = json!("verified")
        }
    }
    Ok(v)
}
#[test]
fn missing_gpu() {
    assert_eq!(device(Path::new("/dev/no-devcheck-gpu")), "missing");
}
