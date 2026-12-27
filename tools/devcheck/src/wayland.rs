//! A visible niri inside the user's Wayland session. Only the compositor
//! gets the parent display. Never send IPC to an inherited NIRI_SOCKET.
use super::*;
use desktop::Display;
use std::collections::BTreeMap;
use std::os::unix::fs::FileTypeExt;

const BTN_LEFT: u32 = 0x110;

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

fn wl_msg(obj: u32, op: u16, payload: &[u8]) -> Vec<u8> {
    let size = (8 + payload.len()) as u32;
    let mut buf = Vec::with_capacity(size as usize);
    buf.extend_from_slice(&obj.to_ne_bytes());
    buf.extend_from_slice(&((size << 16) | u32::from(op)).to_ne_bytes());
    buf.extend_from_slice(payload);
    buf
}

fn wl_str(s: &str) -> Vec<u8> {
    let len = (s.len() + 1) as u32;
    let pad = (4 - (len as usize % 4)) % 4;
    let mut buf = Vec::with_capacity(4 + len as usize + pad);
    buf.extend_from_slice(&len.to_ne_bytes());
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
    buf.resize(buf.len() + pad, 0);
    buf
}

fn wl_u32s(vals: &[u32]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(vals.len() * 4);
    for v in vals {
        buf.extend_from_slice(&v.to_ne_bytes());
    }
    buf
}

fn wl_wait_sync(
    stream: &mut UnixStream,
    buf: &mut Vec<u8>,
    sync_id: u32,
    mut on_event: impl FnMut(u32, u16, &[u8]),
) -> Result<()> {
    let mut tmp = [0u8; 4096];
    loop {
        while buf.len() >= 8 {
            let obj = u32::from_ne_bytes(buf[0..4].try_into().unwrap());
            let word = u32::from_ne_bytes(buf[4..8].try_into().unwrap());
            let size = (word >> 16) as usize;
            let op = (word & 0xffff) as u16;
            ensure!(size >= 8, "invalid Wayland message size");
            if buf.len() < size {
                break;
            }
            let body = buf[8..size].to_vec();
            buf.drain(..size);
            if obj == 1 && op == 0 {
                bail!("Wayland protocol error from nested compositor");
            }
            if obj == sync_id && op == 0 {
                return Ok(());
            }
            on_event(obj, op, &body);
        }
        let n = stream.read(&mut tmp)?;
        ensure!(n > 0, "nested Wayland display disconnected");
        buf.extend_from_slice(&tmp[..n]);
    }
}

type WlGlobals = BTreeMap<String, (u32, u32)>;

fn wl_globals(stream: &mut UnixStream) -> Result<(WlGlobals, Vec<u8>)> {
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut out = wl_msg(1, 1, &wl_u32s(&[2])); // wl_display.get_registry(2)
    out.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[3]))); // wl_display.sync(3)
    stream.write_all(&out)?;
    let mut globals = BTreeMap::new();
    let mut buf = Vec::new();
    wl_wait_sync(stream, &mut buf, 3, |obj, op, body| {
        if obj == 2 && op == 0 && body.len() >= 12 {
            let name = u32::from_ne_bytes(body[0..4].try_into().unwrap());
            let slen = u32::from_ne_bytes(body[4..8].try_into().unwrap()) as usize;
            let pad = (4 - (slen % 4)) % 4;
            if slen > 0 && 8 + slen + pad + 4 <= body.len() {
                let iface = String::from_utf8_lossy(&body[8..8 + slen - 1]).into_owned();
                let ver =
                    u32::from_ne_bytes(body[8 + slen + pad..12 + slen + pad].try_into().unwrap());
                globals.insert(iface, (name, ver));
            }
        }
    })?;
    Ok((globals, buf))
}

fn virtual_pointer_click(
    mut stream: UnixStream,
    x_scaled: u32,
    y_scaled: u32,
    x_ext: u32,
    y_ext: u32,
) -> Result<()> {
    let (globals, mut buf) = wl_globals(&mut stream)?;
    let &(mgr_name, mgr_ver) = globals
        .get("zwlr_virtual_pointer_manager_v1")
        .context("nested compositor lacks zwlr_virtual_pointer_manager_v1")?;
    let mut bind = wl_u32s(&[mgr_name]);
    bind.extend_from_slice(&wl_str("zwlr_virtual_pointer_manager_v1"));
    bind.extend_from_slice(&wl_u32s(&[mgr_ver.min(2), 4]));

    let mut out = Vec::new();
    out.extend_from_slice(&wl_msg(2, 0, &bind)); // wl_registry.bind -> id 4
    out.extend_from_slice(&wl_msg(4, 0, &wl_u32s(&[0, 5]))); // create_virtual_pointer(seat=0, id=5)
    out.extend_from_slice(&wl_msg(5, 1, &wl_u32s(&[1, x_scaled, y_scaled, x_ext, y_ext]))); // motion_absolute
    out.extend_from_slice(&wl_msg(5, 4, &[])); // frame
    out.extend_from_slice(&wl_msg(5, 2, &wl_u32s(&[2, BTN_LEFT, 1]))); // button press
    out.extend_from_slice(&wl_msg(5, 4, &[])); // frame
    out.extend_from_slice(&wl_msg(5, 2, &wl_u32s(&[3, BTN_LEFT, 0]))); // button release
    out.extend_from_slice(&wl_msg(5, 4, &[])); // frame
    out.extend_from_slice(&wl_msg(5, 8, &[])); // vptr.destroy
    out.extend_from_slice(&wl_msg(4, 1, &[])); // mgr.destroy
    out.extend_from_slice(&wl_msg(1, 0, &wl_u32s(&[6]))); // wl_display.sync(6)
    stream.write_all(&out)?;
    wl_wait_sync(&mut stream, &mut buf, 6, |_, _, _| {})?;
    Ok(())
}

fn resolve_click_target(node: &V, focused: &V, windows: &[V], outputs: &V) -> Result<(u32, u32, u32, u32)> {
    ensure!(node["occluded"] != true, "covered or stale target");
    ensure!(focused.is_object(), "no focused window");
    let focused_id = focused["id"].as_u64().context("missing focused window id")?;
    if let Some(want_id) = node["window"].as_u64() {
        ensure!(want_id == focused_id, "covered or stale target");
    } else if let Some(want_name) = node["window"].as_str() {
        let title_match = focused["title"].as_str() == Some(want_name);
        let app_match = focused["app_id"].as_str() == Some(want_name);
        ensure!(title_match || app_match, "covered or stale target");
    }
    if windows
        .iter()
        .any(|w| w["is_floating"] == true && w["id"].as_u64() != Some(focused_id))
    {
        bail!("covered or stale target");
    }

    let b = node["bounds"].as_array().context("missing bounds")?;
    let b = b
        .iter()
        .map(|n| n.as_f64().context("invalid geometry"))
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        b.len() == 4 && b.iter().all(|n| n.is_finite()) && b[2] > 0.0 && b[3] > 0.0,
        "invalid bounds"
    );

    let out_obj = outputs
        .as_object()
        .and_then(|m| m.values().next())
        .context("missing nested output")?;
    let logical = &out_obj["logical"];
    let out_w = logical["width"].as_f64().context("missing output width")?;
    let out_h = logical["height"].as_f64().context("missing output height")?;
    let out_scale = logical["scale"].as_f64().unwrap_or(1.0);
    ensure!(out_w > 0.0 && out_h > 0.0 && out_scale > 0.0, "invalid output geometry");

    let div = if node["coordinate_space"].as_str() == Some("physical") {
        let s = node["scale"].as_f64().unwrap_or(out_scale);
        ensure!(s.is_finite() && s > 0.0, "invalid scale");
        s
    } else {
        1.0
    };
    let cx = (b[0] + b[2] / 2.0) / div;
    let cy = (b[1] + b[3] / 2.0) / div;

    let layout = &focused["layout"];
    let win_size = layout["window_size"]
        .as_array()
        .context("missing window_size")?;
    let ww = win_size.first().and_then(V::as_f64).context("invalid window width")?;
    let wh = win_size.get(1).and_then(V::as_f64).context("invalid window height")?;
    ensure!(
        cx >= 0.0 && cx < ww && cy >= 0.0 && cy < wh,
        "stale or clipped target bounds"
    );

    let (ox, oy) = if let Some(pos) = layout["tile_pos_in_workspace_view"].as_array() {
        (
            pos.first().and_then(V::as_f64).unwrap_or(0.0),
            pos.get(1).and_then(V::as_f64).unwrap_or(0.0),
        )
    } else if layout["pos_in_scrolling_layout"] == json!([1, 1]) {
        (0.0, 0.0)
    } else {
        bail!("cannot resolve non-origin tiled window position");
    };
    let (dx, dy) = if let Some(off) = layout["window_offset_in_tile"].as_array() {
        (
            off.first().and_then(V::as_f64).unwrap_or(0.0),
            off.get(1).and_then(V::as_f64).unwrap_or(0.0),
        )
    } else {
        (0.0, 0.0)
    };

    let gx = ox + dx + cx;
    let gy = oy + dy + cy;
    ensure!(gx >= 0.0 && gx < out_w && gy >= 0.0 && gy < out_h, "offscreen");

    Ok((
        (gx * 1000.0).round() as u32,
        (gy * 1000.0).round() as u32,
        (out_w * 1000.0).round() as u32,
        (out_h * 1000.0).round() as u32,
    ))
}

impl Nested {
    pub fn new(dir: &Path) -> Result<Self> {
        let parent = parent_display()?;
        let runtime = dir.join("wl");
        private(&runtime)?;
        let config = runtime.join("config.kdl");
        fs::write(
            &config,
            concat!(
                "xwayland-satellite { off; }\n",
                "animations { off; }\n",
                "hotkey-overlay { skip-at-startup; }\n",
                "layout {\n",
                "    gaps 0\n",
                "    border { off; }\n",
                "    focus-ring { off; }\n",
                "}\n",
            ),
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
    fn outputs(&self) -> Result<V> {
        let reply = self.ipc(json!("Outputs"))?;
        ensure!(reply["Outputs"].is_object(), "invalid niri Outputs reply");
        Ok(reply)
    }
    fn focused_window(&self) -> Result<V> {
        let reply = self.ipc(json!("FocusedWindow"))?;
        ensure!(
            reply.get("FocusedWindow").is_some(),
            "invalid niri FocusedWindow reply"
        );
        Ok(reply["FocusedWindow"].clone())
    }
    pub fn output_info(&self) -> Result<V> {
        let outputs = self.outputs()?["Outputs"].clone();
        let out = outputs
            .as_object()
            .and_then(|m| m.values().next())
            .cloned()
            .unwrap_or(V::Null);
        Ok(json!({
            "name": out["name"],
            "logical": out["logical"],
            "compositor": "niri",
            "mode": "nested-winit",
            "headless_supported": false
        }))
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
        let has_vptr = globals.contains("zwlr_virtual_pointer_manager_v1");
        let has_vkbd = globals.contains("zwp_virtual_keyboard_manager_v1");
        v["input"] = json!(match (has_vptr, has_vkbd) {
            (true, true) => "zwlr_virtual_pointer_v1 + zwp_virtual_keyboard_manager_v1 (private nested niri)",
            (true, false) => "zwlr_virtual_pointer_v1 (private nested niri)",
            _ => "physical click unsupported",
        });
        let version = self.ipc(json!("Version"))?;
        v["niri_version"] = version["Version"].clone();
        v["niri_ipc"] = json!("verified");
        v["output"] = self.output_info()?;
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
    fn click(&mut self, node: &V) -> Result<()> {
        self.verify()?;
        let focused = self.focused_window()?;
        let windows = self.windows()?;
        let outputs = self.outputs()?;
        let (x, y, x_ext, y_ext) = resolve_click_target(
            node,
            &focused,
            windows["Windows"].as_array().unwrap(),
            &outputs["Outputs"],
        )?;
        virtual_pointer_click(self.connect(&self.display)?, x, y, x_ext, y_ext)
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

    #[test]
    fn click_target_resolution_and_rejection() {
        let focused = json!({
            "id": 7,
            "title": "Counter",
            "app_id": "devcheck.counter",
            "is_floating": false,
            "layout": {
                "pos_in_scrolling_layout": [1, 1],
                "window_size": [600, 400],
                "tile_pos_in_workspace_view": null,
                "window_offset_in_tile": [10.0, 20.0]
            }
        });
        let outputs = json!({
            "winit": {
                "logical": { "width": 1200, "height": 800, "scale": 1.5 }
            }
        });
        let node = json!({
            "window": "devcheck.counter",
            "bounds": [100, 50, 80, 40],
            "occluded": false
        });
        // center = (140, 70) + offset (10, 20) = (150, 90)
        assert_eq!(
            resolve_click_target(&node, &focused, std::slice::from_ref(&focused), &outputs).unwrap(),
            (150_000, 90_000, 1_200_000, 800_000)
        );

        // Physical scale conversion
        let phys = json!({
            "bounds": [150, 75, 120, 60],
            "coordinate_space": "physical",
            "scale": 1.5
        });
        assert_eq!(
            resolve_click_target(&phys, &focused, std::slice::from_ref(&focused), &outputs).unwrap(),
            (150_000, 90_000, 1_200_000, 800_000)
        );

        // Occluded node rejected
        let occluded = json!({ "bounds": [100, 50, 80, 40], "occluded": true });
        assert!(resolve_click_target(&occluded, &focused, std::slice::from_ref(&focused), &outputs).is_err());

        // Floating window covering focused window rejected
        let floating = json!({ "id": 99, "is_floating": true });
        assert!(resolve_click_target(&node, &focused, &[focused.clone(), floating], &outputs).is_err());

        // Stale window id rejected
        let stale = json!({ "window": 999, "bounds": [100, 50, 80, 40] });
        assert!(resolve_click_target(&stale, &focused, std::slice::from_ref(&focused), &outputs).is_err());

        // Out-of-window bounds rejected
        let clipped = json!({ "bounds": [700, 50, 80, 40] });
        assert!(resolve_click_target(&clipped, &focused, std::slice::from_ref(&focused), &outputs).is_err());
    }
}
