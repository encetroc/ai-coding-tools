use super::*;
use x11rb::{
    connection::Connection,
    protocol::{xproto::*, xtest::ConnectionExt as _},
    rust_connection::RustConnection,
};
pub struct Display {
    child: Child,
    name: String,
    auth: PathBuf,
    key: Vec<u8>,
    conn: Option<RustConnection>,
}
impl Drop for Display {
    fn drop(&mut self) {
        unsafe {
            libc::kill(self.child.id() as i32, libc::SIGTERM);
        }
        for _ in 0..50 {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Display {
    pub fn new(p: &Path) -> Result<Self> {
        let name = format!(
            ":{}",
            1000 + u16::from_str_radix(&random()?[..4], 16)? % 50000
        );
        let auth = p.join("authority");
        fs::File::create_new(&auth)?;
        let mut c = Command::new("xauth")
            .arg("-f")
            .arg(&auth)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        writeln!(c.stdin.take().unwrap(), "add {name} . {}", random()?)?;
        ensure!(c.wait()?.success(), "xauth failed");
        let key = fs::read(&auth)?;
        ensure!(key.len() > 16, "empty X authority");
        let child = owned(
            Command::new("Xvfb")
                .args([
                    &name,
                    "-screen",
                    "0",
                    "960x640x24",
                    "-nolisten",
                    "tcp",
                    "-noreset",
                    "-auth",
                ])
                .arg(&auth)
                .stdout(Stdio::null())
                .stderr(fs::File::create_new(p.join("xlog"))?),
        )?;
        let mut x = Self {
            child,
            name,
            auth,
            key,
            conn: None,
        };
        // This CLI is single threaded. x11rb reads XAUTHORITY at connection time.
        unsafe {
            env::set_var("XAUTHORITY", &x.auth);
        }
        let t = Instant::now();
        loop {
            if x.child.try_wait()?.is_some() {
                bail!("Xvfb failed: {}", fs::read_to_string(p.join("xlog"))?)
            }
            if let Ok((conn, _)) = x11rb::connect(Some(&x.name)) {
                ensure!(peer(conn.stream())? == x.child.id(), "wrong display owner");
                conn.xtest_get_version(2, 2)?.reply()?;
                x.conn = Some(conn);
                return Ok(x);
            }
            ensure!(
                t.elapsed() < Duration::from_secs(5),
                "private display timeout"
            );
            sleep(Duration::from_millis(30));
        }
    }
    fn conn(&self) -> &RustConnection {
        self.conn.as_ref().unwrap()
    }
    fn root(&self) -> u32 {
        self.conn().setup().roots[0].root
    }
    pub fn bind(&self, c: &mut Command) {
        c.env("DISPLAY", &self.name)
            .env("XAUTHORITY", &self.auth)
            .env("GDK_BACKEND", "x11")
            .env("QT_QPA_PLATFORM", "xcb")
            .env("WINIT_UNIX_BACKEND", "x11");
    }
    pub fn check(&mut self) -> Result<()> {
        ensure!(self.child.try_wait()?.is_none(), "display lost");
        ensure!(
            self.auth.symlink_metadata()?.is_file() && fs::read(&self.auth)? == self.key,
            "stale display credentials"
        );
        Ok(())
    }
    pub fn verify(&mut self) -> Result<()> {
        self.check()?;
        let (c, _) = x11rb::connect(Some(&self.name))?;
        ensure!(peer(c.stream())? == self.child.id(), "wrong server");
        Ok(())
    }
    pub fn visible(&self) -> Result<bool> {
        let c = self.conn();
        for w in c.query_tree(self.root())?.reply()?.children {
            if c.get_window_attributes(w)?.reply()?.map_state == MapState::VIEWABLE {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn click(&mut self, node: &V) -> Result<()> {
        self.verify()?;
        let b = node["bounds"].as_array().context("missing bounds")?;
        let b = b
            .iter()
            .map(|n| n.as_i64().context("invalid geometry"))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            b.len() == 4 && b[2] > 0 && b[3] > 0 && b.iter().all(|n| i16::try_from(*n).is_ok()),
            "invalid bounds"
        );
        let x = i16::try_from(b[0] + b[2] / 2)?;
        let y = i16::try_from(b[1] + b[3] / 2)?;
        ensure!((0..960).contains(&x) && (0..640).contains(&y), "offscreen");
        let c = self.conn();
        let root = self.root();
        let window = u32::try_from(node["window"].as_u64().context("missing window")?)?;
        c.xtest_fake_input(MOTION_NOTIFY_EVENT, 0, 0, root, x, y, 0)?
            .check()?;
        let mut w = root;
        for _ in 0..32 {
            let q = c.query_pointer(w)?.reply()?;
            ensure!(q.root_x == x && q.root_y == y, "pointer moved");
            if q.child == 0 {
                break;
            }
            w = q.child;
        }
        ensure!(w == window, "covered or stale target");
        for kind in [BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT] {
            c.xtest_fake_input(kind, 1, 0, root, 0, 0, 0)?.check()?
        }
        Ok(())
    }
    fn capture(&mut self, p: &Path) -> Result<()> {
        self.verify()?;
        let mut c = Command::new("ffmpeg");
        self.bind(&mut c);
        let mut f = owned(
            c.args([
                "-nostdin",
                "-loglevel",
                "error",
                "-f",
                "x11grab",
                "-draw_mouse",
                "0",
                "-video_size",
                "960x640",
                "-i",
                &self.name,
                "-frames:v",
                "1",
                "-threads",
                "1",
                "-n",
            ])
            .arg(p)
            .stdout(Stdio::null()),
        )?;
        let t = Instant::now();
        loop {
            if let Some(s) = f.try_wait()? {
                ensure!(s.success(), "X11 capture failed");
                break;
            }
            if t.elapsed() > Duration::from_secs(6) {
                f.kill()?;
                f.wait()?;
                bail!("capture timeout")
            }
            sleep(Duration::from_millis(20));
        }
        self.check()?;
        Ok(())
    }
    pub fn renderer(&self) -> V {
        let mut c = Command::new("timeout");
        self.bind(&mut c);
        let Ok(o) = c.args(["3", "glxinfo", "-B"]).output() else {
            return json!("unknown");
        };
        let text = String::from_utf8_lossy(&o.stdout);
        let Some(name) = text
            .lines()
            .find_map(|s| s.strip_prefix("OpenGL renderer string: "))
        else {
            return json!("unknown");
        };
        let class = if ["llvmpipe", "softpipe", "swrast", "software"]
            .iter()
            .any(|k| name.to_lowercase().contains(k))
            || text.contains("Accelerated: no")
        {
            "software"
        } else if text.contains("Accelerated: yes") {
            "hardware"
        } else {
            "unknown"
        };
        json!({"name":name,"class":class,"scope":"private Xvfb GLX"})
    }
    pub fn probe(&mut self, p: &Path) -> Result<()> {
        // Negative check on this display only. Restore the credential path before input.
        unsafe {
            env::set_var("XAUTHORITY", p.join("missing"));
        }
        let accepted = x11rb::connect(Some(&self.name)).is_ok();
        unsafe {
            env::set_var("XAUTHORITY", &self.auth);
        }
        ensure!(!accepted, "X server accepted unauthenticated access");
        let c = self.conn();
        let w = c.generate_id()?;
        c.create_window(
            0,
            w,
            self.root(),
            20,
            20,
            180,
            120,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &CreateWindowAux::new()
                .background_pixel(0x35cc72)
                .event_mask(EventMask::BUTTON_PRESS),
        )?
        .check()?;
        c.map_window(w)?.check()?;
        self.click(&json!({"bounds":[20,20,180,120],"window":w}))?;
        let mut hit = false;
        while let Some(e) = self.conn().poll_for_event()? {
            if matches!(e, x11rb::protocol::Event::ButtonPress(_)) {
                hit = true
            }
        }
        ensure!(hit, "input missing");
        let img = p.join("probe.png");
        self.capture(&img)?;
        let i = image::open(img)?.to_rgb8();
        ensure!(i[(60, 60)].0 == [53, 204, 114], "incorrect screenshot");
        Ok(())
    }
}
impl Run {
    pub fn rpc(&mut self, op: &str, id: &str, value: V) -> Result<V> {
        if op != "hello" {
            ensure!(
                self.cap
                    .as_array()
                    .is_some_and(|c| c.iter().any(|v| v == op)),
                "unsupported capability {op}"
            )
        }
        let mut s = UnixStream::connect(self.tmp.join("api"))?;
        ensure!(
            peer(&s)? == self.app.as_ref().context("app gone")?.id(),
            "wrong app owner"
        );
        s.set_write_timeout(Some(Duration::from_secs(2)))?;
        self.seq += 1;
        let q =
            json!({"version":1,"seq":self.seq,"token":self.token,"op":op,"id":id,"value":value})
                .to_string();
        ensure!(q.len() < 65536, "message too large");
        writeln!(s, "{q}")?;
        let v = line(&s)?;
        ensure!(
            v["version"] == 1 && v["seq"] == self.seq,
            "wrong protocol version or sequence"
        );
        ensure!(v["error"].is_null(), "{}", v["error"]);
        let mut result = v.get("result").context("missing result")?.clone();
        fn scrub(v: &mut V) {
            if v["sensitive"] == true
                && let Some(o) = v.as_object_mut()
            {
                o.remove("value");
            }
            match v {
                V::Array(a) => a.iter_mut().for_each(scrub),
                V::Object(o) => o.values_mut().for_each(scrub),
                _ => (),
            }
        }
        scrub(&mut result);
        if op == "get" {
            ensure!(
                result["id"] == id || result["state"] == "absent",
                "stale response"
            );
        }
        Ok(result)
    }
    fn semantic(&mut self, a: &Args) -> Result<V> {
        let k = &a[0];
        let id = arg(a, 1)?;
        if k == "get" {
            return self.rpc("get", id, V::Null);
        }
        if k == "expect" || k == "wait" {
            let pred = arg(a, 2)?;
            let want = parse(arg(a, 3)?);
            let limit = if k == "wait" {
                timeout(a)?
            } else {
                Duration::ZERO
            };
            let t = Instant::now();
            loop {
                self.running()?;
                let v = self.rpc("get", id, V::Null)?;
                let key = match pred {
                    "equals" => "value",
                    "enabled" | "visible" | "selected" | "focused" | "state" => pred,
                    _ => bail!("unsupported predicate"),
                };
                if v.get(key) == Some(&want) {
                    return Ok(v);
                }
                ensure!(t.elapsed() < limit, "predicate failed, observed {v}");
                sleep(Duration::from_millis(30));
            }
        }
        let n = self.rpc("get", id, V::Null)?;
        ensure!(n["state"] != "absent", "absent element");
        ensure!(n["state"] != "stale" && n["id"] == id, "stale element");
        ensure!(n["visible"] == true, "hidden element");
        ensure!(n["enabled"] == true, "disabled element");
        ensure!(n["sensitive"] != true, "sensitive input unsupported");
        ensure!(
            n["actions"]
                .as_array()
                .is_some_and(|v| v.iter().any(|x| x == k)),
            "unsupported action"
        );
        if k == "click" {
            let revision = n["revision"]
                .as_u64()
                .context("click requires observable revision")?;
            self.x.as_mut().context("no private display")?.click(&n)?;
            let t = Instant::now();
            let limit = timeout(a)?;
            loop {
                self.running()?;
                let v = self.rpc("get", id, V::Null)?;
                if v["revision"].as_u64().is_some_and(|r| r > revision) {
                    return Ok(v);
                }
                ensure!(t.elapsed() < limit, "click had no observable effect");
                sleep(Duration::from_millis(30));
            }
        }
        let val = match k.as_str() {
            "invoke" => V::Null,
            "text" => json!(arg(a, 2)?),
            _ => parse(arg(a, 2)?),
        };
        self.rpc(k, id, val)
    }
    pub fn action(&mut self, a: &Args) -> Result<V> {
        let k = arg(a, 0)?;
        let mut status = "passed";
        let mut image = None;
        let result = match k {
            "status" => return Ok(self.summary()),
            "capture" => {
                let caption = arg(a, 1)?;
                let n = format!(
                    "{}.png",
                    self.seq + self.data["steps"].as_array().unwrap().len() as u64
                );
                report::path(self.dir.to_str().context("output path")?, false)?;
                self.x
                    .as_mut()
                    .context("no private display")?
                    .capture(&self.dir.join(&n))?;
                image = Some(n.clone());
                status = "evidence";
                json!({"caption":caption,"file":self.dir.join(n)})
            }
            "note" | "skip" => {
                status = if k == "note" {
                    "observation"
                } else {
                    "unavailable"
                };
                json!(arg(a, 1)?)
            }
            "inspect" => {
                status = "inspection";
                self.rpc("inspect", opt(a, "--scope").unwrap_or(""), V::Null)?
            }
            "get" | "expect" | "wait" | "click" | "invoke" | "set" | "text" | "select" | "seek" => {
                if k == "get" {
                    status = "inspection"
                } else if !matches!(k, "expect" | "wait" | "click") {
                    status = "action"
                }
                self.semantic(a)?
            }
            _ => bail!("unknown operation"),
        };
        self.event(k, expected(a), result.clone(), status)?;
        let e = self.data["steps"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap();
        if let Some(n) = image {
            e["image"] = json!(n)
        }
        if let Some(id) = opt(a, "--criterion") {
            e["criterion"] = json!(safe(id)?)
        }
        self.save()?;
        Ok(report::clean(result))
    }
}
fn parse(s: &str) -> V {
    serde_json::from_str(s).unwrap_or_else(|_| json!(s))
}

pub fn expected(a: &Args) -> V {
    if a.len() > 1 && matches!(a[0].as_str(), "text" | "set") {
        json!([a[0], a[1], "[input omitted]"])
    } else {
        json!(a)
    }
}
