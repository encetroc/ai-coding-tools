//! A visible niri inside the user's Wayland session. Only the compositor
//! gets the parent display. Never send IPC to an inherited NIRI_SOCKET.
use super::*;
use desktop::Display;
use std::os::unix::fs::FileTypeExt;

pub struct Nested {
    child: Child,
    display: PathBuf,
    ipc: PathBuf,
}

impl Drop for Nested {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn parent_display() -> Result<PathBuf> {
    let name = PathBuf::from(
        env::var_os("WAYLAND_DISPLAY").context("WAYLAND_DISPLAY required for nested niri")?,
    );
    let path = if name.is_absolute() {
        name
    } else {
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").context("missing parent runtime")?).join(name)
    };
    ensure!(
        path.is_absolute() && path.metadata()?.file_type().is_socket(),
        "invalid parent Wayland socket"
    );
    Ok(path)
}

fn bind_client(cmd: &mut Command, display: &Path) {
    for key in [
        "DISPLAY",
        "XAUTHORITY",
        "NIRI_SOCKET",
        "WAYLAND_SOCKET",
        "DBUS_SESSION_BUS_ADDRESS",
    ] {
        cmd.env_remove(key);
    }
    cmd.env("WAYLAND_DISPLAY", display)
        .env("XDG_SESSION_TYPE", "wayland")
        .env("GDK_BACKEND", "wayland")
        .env("QT_QPA_PLATFORM", "wayland")
        .env("WINIT_UNIX_BACKEND", "wayland")
        .env("SDL_VIDEODRIVER", "wayland")
        .env("SDL_VIDEO_DRIVER", "wayland");
}

fn request(socket: UnixStream, msg: V) -> Result<V> {
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    exchange(&socket, &socket, msg)
}
fn exchange(mut writer: impl Write, reader: impl Read, msg: V) -> Result<V> {
    writeln!(writer, "{msg}")?;
    let reply = frame(reader)?;
    reply
        .get("Ok")
        .cloned()
        .with_context(|| format!("niri IPC error: {}", reply["Err"]))
}

impl Nested {
    pub fn new(dir: &Path) -> Result<Self> {
        let parent = parent_display()?;
        let runtime = dir.join("wl");
        private(&runtime)?;
        let config = runtime.join("config.kdl");
        fs::write(
            &config,
            "xwayland-satellite { off; }\nanimations { off; }\nhotkey-overlay { skip-at-startup; }\n",
        )?;
        let log = runtime.join("log");
        let mut cmd = Command::new("niri");
        cmd.env_clear()
            .env("PATH", env::var_os("PATH").unwrap_or_default())
            .env("HOME", &runtime)
            .env("XDG_RUNTIME_DIR", &runtime)
            .env("WAYLAND_DISPLAY", parent)
            .arg("--config")
            .arg(config)
            .stdout(Stdio::null())
            .stderr(fs::File::create_new(&log)?);
        let mut n = Self {
            child: owned(&mut cmd).context("launch nested niri")?,
            display: PathBuf::new(),
            ipc: PathBuf::new(),
        };
        let start = Instant::now();
        loop {
            ensure!(!stopped(), "interrupted");
            ensure!(
                n.child.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(5),
                "nested niri startup failed: {}",
                fs::read_to_string(&log).unwrap_or_default()
            );
            for e in fs::read_dir(&runtime)? {
                let e = e?;
                if !e.file_type()?.is_socket() {
                    continue;
                }
                let name = e.file_name();
                let name = name.to_string_lossy();
                if name.starts_with("wayland-") {
                    n.display = e.path()
                }
                if name.starts_with("niri.") && name.ends_with(".sock") {
                    n.ipc = e.path()
                }
            }
            if !n.display.as_os_str().is_empty() && !n.ipc.as_os_str().is_empty() {
                n.verify()?;
                n.windows()?;
                return Ok(n);
            }
            sleep(Duration::from_millis(40));
        }
    }
    fn connect(&self, path: &Path) -> Result<UnixStream> {
        let s = UnixStream::connect(path)?;
        ensure!(peer(&s)? == self.child.id(), "wrong nested compositor");
        Ok(s)
    }
    fn ipc(&self, msg: V) -> Result<V> {
        request(self.connect(&self.ipc)?, msg)
    }
    fn windows(&self) -> Result<V> {
        let reply = self.ipc(json!("Windows"))?;
        ensure!(reply["Windows"].is_array(), "invalid niri Windows reply");
        Ok(reply)
    }
    pub fn probe(&mut self, dir: &Path, v: &mut V) -> Result<()> {
        let mut cmd = Command::new("timeout");
        self.bind(&mut cmd);
        let out = cmd
            .env("XDG_RUNTIME_DIR", dir)
            .args(["4", "wayland-info"])
            .output()?;
        let globals = String::from_utf8_lossy(&out.stdout);
        ensure!(
            out.status.success()
                && globals.contains("xdg_wm_base")
                && globals.contains("wl_output"),
            "nested wayland-info failed, check wayland-utils and output availability"
        );
        let version = self.ipc(json!("Version"))?;
        v["niri_version"] = version["Version"].clone();
        v["niri_ipc"] = json!("verified");
        self.capture(&dir.join("probe.png"))?;
        v["nested_capture"] = json!("decoded PNG");
        Ok(())
    }
}

impl Display for Nested {
    fn bind(&self, c: &mut Command) {
        bind_client(c, &self.display)
    }
    fn check(&mut self) -> Result<()> {
        ensure!(self.child.try_wait()?.is_none(), "nested niri exited");
        Ok(())
    }
    fn verify(&mut self) -> Result<()> {
        self.check()?;
        self.connect(&self.display)?;
        Ok(())
    }
    fn visible(&self) -> Result<bool> {
        Ok(!self.windows()?["Windows"].as_array().unwrap().is_empty())
    }
    fn click(&mut self, _: &V) -> Result<()> {
        bail!("nested niri physical clicks unsupported; use semantic invoke if advertised")
    }
    fn capture(&mut self, path: &Path) -> Result<()> {
        self.verify()?;
        // Never allow an output path to be interpreted as a strftime template.
        let tmp = self.display.with_file_name(format!("{}.png", random()?));
        self.ipc(json!({"Action":{"ScreenshotScreen":{"write_to_disk":true,"show_pointer":false,"path":tmp}}}))?;
        let t = Instant::now();
        loop {
            self.check()?;
            if let Ok(bytes) = fs::read(&tmp)
                && image::load_from_memory_with_format(&bytes, image::ImageFormat::Png).is_ok()
            {
                fs::File::create_new(path)?.write_all(&bytes)?;
                fs::remove_file(tmp)?;
                return Ok(());
            }
            ensure!(
                t.elapsed() < Duration::from_secs(4),
                "nested screenshot did not produce a valid PNG"
            );
            sleep(Duration::from_millis(40));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn client_routes_only_to_nested_display() {
        let mut cmd = Command::new("/usr/bin/env");
        cmd.env_clear();
        for key in [
            "DISPLAY",
            "NIRI_SOCKET",
            "WAYLAND_DISPLAY",
            "WAYLAND_SOCKET",
            "XAUTHORITY",
            "DBUS_SESSION_BUS_ADDRESS",
        ] {
            cmd.env(key, "outer");
        }
        bind_client(&mut cmd, Path::new("/private/wayland-1"));
        let output = cmd.output().unwrap();
        let vars = String::from_utf8_lossy(&output.stdout);
        assert!(
            vars.lines()
                .any(|s| s == "WAYLAND_DISPLAY=/private/wayland-1")
        );
        assert!(vars.lines().any(|s| s == "GDK_BACKEND=wayland"));
        assert!(!vars.lines().any(|s| s.ends_with("=outer")));
    }

    #[test]
    fn ipc_frames_and_errors() {
        for reply in [
            json!({"Ok":{"Windows":[{"id":42}]}}),
            json!({"Err":"denied"}),
            json!({}),
        ] {
            let mut sent = Vec::new();
            let response = exchange(&mut sent, format!("{reply}\n").as_bytes(), json!("Windows"));
            assert_eq!(sent, b"\"Windows\"\n");
            if reply.get("Ok").is_some() {
                assert_eq!(response.unwrap()["Windows"][0]["id"], 42)
            } else {
                assert!(response.is_err())
            }
        }
    }
}
