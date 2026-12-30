pub(crate) use anyhow::{Context, Result, bail, ensure};
pub(crate) use serde_json::{Value as V, json};
pub(crate) use std::{
    env, fs,
    io::{BufRead, BufReader, Read, Write},
    os::unix::{
        fs::MetadataExt,
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Component, Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread::sleep,
    time::{Duration, Instant},
};

pub mod protocol;
pub mod report;

use crate::desktop::{self, wayland};
use crate::doctor;

pub(crate) type Args = [String];
fn option_index(a: &Args, k: &str) -> Option<usize> {
    let mut i = positional(a);
    while i < a.len() {
        if a[i] == k {
            return Some(i);
        }
        i += 1 + arity(&a[i]).ok()?;
    }
    None
}
pub(crate) fn opt<'a>(a: &'a Args, k: &str) -> Option<&'a str> {
    a.get(option_index(a, k)? + 1).map(String::as_str)
}
pub(crate) fn has(a: &Args, k: &str) -> bool {
    option_index(a, k).is_some()
}
pub(crate) fn arg(a: &Args, i: usize) -> Result<&str> {
    Ok(a.get(i).context("missing argument")?)
}
pub(crate) fn timeout(a: &Args) -> Result<Duration> {
    let n = opt(a, "--timeout").unwrap_or("10").parse()?;
    ensure!((1..=3600).contains(&n), "timeout 1..3600 seconds");
    Ok(Duration::from_secs(n))
}
pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
pub(crate) fn random() -> Result<String> {
    let mut b = [0; 16];
    fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    Ok(format!("{:032x}", u128::from_le_bytes(b)))
}
pub(crate) fn safe(s: &str) -> Result<&str> {
    ensure!(
        !s.is_empty()
            && s != "."
            && s != ".."
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)),
        "unsafe name"
    );
    Ok(s)
}
pub(crate) fn uid() -> u32 {
    unsafe { libc::geteuid() }
}
pub(crate) fn private(p: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if !p.try_exists()? {
        match fs::DirBuilder::new().mode(0o700).create(p) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e.into()),
            _ => (),
        }
    }
    let m = p.symlink_metadata()?;
    ensure!(
        m.is_dir() && m.uid() == uid() && m.mode() & 0o077 == 0,
        "unsafe directory {}",
        p.display()
    );
    Ok(())
}
pub(crate) fn runtime() -> Result<PathBuf> {
    let m = env::current_dir()?.metadata()?;
    let p = PathBuf::from(format!(
        "/tmp/rig-verify-{}-{:x}-{:x}",
        uid(),
        m.dev(),
        m.ino()
    ));
    private(&p)?;
    Ok(p)
}
pub(crate) fn atomic(p: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    let t = p.with_file_name(random()?);
    fs::File::create_new(&t)?.write_all(data.as_ref())?;
    fs::rename(t, p)?;
    Ok(())
}
fn line(s: &UnixStream) -> Result<V> {
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    frame(s)
}
pub(crate) fn frame(s: impl Read) -> Result<V> {
    let mut b = String::new();
    BufReader::new(s.take(65537)).read_line(&mut b)?;
    ensure!(
        b.len() <= 65536 && b.ends_with('\n'),
        "invalid frame or disconnect"
    );
    Ok(serde_json::from_str(&b)?)
}
pub(crate) fn peer(s: &impl std::os::fd::AsRawFd) -> Result<u32> {
    let mut c = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut n = size_of_val(&c) as u32;
    ensure!(
        unsafe {
            libc::getsockopt(
                s.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut c as *mut libc::ucred).cast(),
                &mut n,
            )
        } == 0
            && c.uid == uid(),
        "untrusted socket"
    );
    Ok(c.pid as u32)
}
static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn stop(_: i32) {
    STOP.store(true, Ordering::Relaxed)
}
pub(crate) fn stopped() -> bool {
    STOP.load(Ordering::Relaxed)
}
pub(crate) fn owned(cmd: &mut Command) -> Result<Child> {
    let parent = std::process::id();
    unsafe {
        cmd.process_group(0).pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() != parent as i32
            {
                return Err(std::io::Error::other("lost supervisor"));
            }
            Ok(())
        });
    }
    Ok(cmd.stdin(Stdio::null()).spawn()?)
}
pub(crate) fn signal_group(pid: u32, sig: i32) {
    unsafe {
        libc::kill(-(pid as i32), sig);
    }
}
struct Run {
    dir: PathBuf,
    tmp: PathBuf,
    data: V,
    start: Instant,
    app: Option<Child>,
    display: Option<Box<dyn desktop::Display>>,
    token: String,
    seq: u64,
    cap: V,
    peak: u64,
    cpu: u64,
}
impl Run {
    fn event(&mut self, kind: &str, expected: V, actual: V, status: &str) -> Result<()> {
        let e = json!({"ms":self.start.elapsed().as_millis(),"kind":kind,"expected":expected,"actual":actual,"status":status});
        self.data["steps"]
            .as_array_mut()
            .unwrap()
            .push(report::clean(e));
        if status == "failed" {
            self.data["status"] = json!("failed")
        }
        self.save()
    }
    fn associate(&mut self, a: &Args, index: usize) -> Result<()> {
        if let Some(id) = opt(a, "--criterion") {
            for e in &mut self.data["steps"].as_array_mut().unwrap()[index..] {
                e["criterion"] = report::clean(json!(id));
            }
        }
        self.save()
    }
    fn save(&self) -> Result<()> {
        report::path(self.dir.to_str().context("output path")?, false)?;
        atomic(
            &self.dir.join("results.json"),
            serde_json::to_vec_pretty(&self.data)?,
        )
    }
    fn sample(&mut self) {
        if let Some(c) = &self.app {
            let p = format!("/proc/{}", c.id());
            if let Ok(s) = fs::read_to_string(format!("{p}/stat"))
                && let Some((_, f)) = s.rsplit_once(')')
            {
                self.cpu = f
                    .split_whitespace()
                    .skip(11)
                    .take(2)
                    .filter_map(|s| s.parse::<u64>().ok())
                    .sum::<u64>()
                    * 1000
                    / unsafe { libc::sysconf(libc::_SC_CLK_TCK) } as u64;
            }
            if let Ok(s) = fs::read_to_string(format!("{p}/status"))
                && let Some(n) = s.lines().find_map(|l| l.strip_prefix("VmHWM:"))
            {
                self.peak = self.peak.max(
                    n.split_whitespace()
                        .next()
                        .unwrap_or("")
                        .parse()
                        .unwrap_or(0),
                );
            }
        }
    }
    fn launch(&mut self, a: &Args, argv: &Args) -> Result<V> {
        let interactive = a[0] == "start";
        let headless = has(a, "--headless");
        let gui = has(a, "--gui")
            || has(a, "--desktop")
            || (interactive && !has(a, "--cli") && !headless);
        let wayland = has(a, "--wayland") || gui;
        self.data["environment"]["display_backend"] = json!(if headless {
            "headless-labwc"
        } else if wayland {
            "nested-niri"
        } else {
            "none"
        });
        if headless {
            let h = wayland::Headless::new(&self.tmp)?;
            if let Ok(info) = h.output_info() {
                self.data["environment"]["output"] = info;
            }
            self.display = Some(Box::new(h));
        } else if wayland {
            let nested = wayland::Nested::new(&self.tmp)?;
            if let Ok(info) = nested.output_info() {
                self.data["environment"]["output"] = info;
            }
            self.display = Some(Box::new(nested));
        }
        if let Some(file) = opt(a, "--ready-file") {
            ensure!(
                !Path::new(opt(a, "--cwd").unwrap_or("."))
                    .join(file)
                    .try_exists()?,
                "ready file already exists"
            );
        }
        let mut cmd = Command::new(arg(argv, 0)?);
        cmd.args(&argv[1..])
            .current_dir(opt(a, "--cwd").unwrap_or("."));
        for k in [
            "DISPLAY",
            "XAUTHORITY",
            "WAYLAND_DISPLAY",
            "WAYLAND_SOCKET",
            "NIRI_SOCKET",
            "SWAYSOCK",
            "I3SOCK",
            "XDG_RUNTIME_DIR",
            "DBUS_SESSION_BUS_ADDRESS",
            "PULSE_SERVER",
            "RIG_VERIFY_SOCKET",
            "RIG_VERIFY_TOKEN",
            "_DC_SUPERVISE",
            "SESSION_MANAGER",
            "XDG_SESSION_TYPE",
            "QT_WAYLAND_SHELL_INTEGRATION",
            "WSL2_GUI_APPS_ENABLED",
        ] {
            cmd.env_remove(k);
        }
        for k in [
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_CACHE_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_RUNTIME_DIR",
            "TMPDIR",
        ] {
            cmd.env(k, self.tmp.join("data"));
        }
        if let Some(x) = &mut self.display {
            x.verify()?;
            x.bind(&mut cmd);
        }
        if interactive && !has(a, "--plain") {
            cmd.env("RIG_VERIFY_SOCKET", self.tmp.join("api"))
                .env("RIG_VERIFY_TOKEN", &self.token);
        }
        for k in ["stdout", "stderr"] {
            let f = fs::File::create_new(self.tmp.join(k))?;
            if k == "stdout" {
                cmd.stdout(f);
            } else {
                cmd.stderr(f);
            }
        }
        let t = Instant::now();
        self.app = Some(owned(&mut cmd).context("launch failed")?);
        self.sample();
        let limit = timeout(a)?;
        if !interactive {
            loop {
                self.alive()?;
                if let Some(exit) = self.app.as_mut().unwrap().try_wait()? {
                    let want: i32 = opt(a, "--exit").unwrap_or("0").parse()?;
                    self.event(
                        "exit",
                        json!(want),
                        json!(exit.to_string()),
                        if exit.code() == Some(want) {
                            "passed"
                        } else {
                            "failed"
                        },
                    )?;
                    let mut cursor = 1;
                    while cursor < a.len() {
                        let i = cursor;
                        let k = &a[i];
                        cursor += arity(k)? + 1;
                        if k == "--file" || k == "--contains" {
                            let f = arg(a, i + 1)?;
                            let path = Path::new(opt(a, "--cwd").unwrap_or(".")).join(f);
                            let needle = if k == "--contains" {
                                Some(arg(a, i + 2)?)
                            } else {
                                None
                            };
                            let ok = path.is_file()
                                && needle.is_none_or(|s| {
                                    fs::read_to_string(&path).is_ok_and(|v| v.contains(s))
                                });
                            self.event(
                                "file",
                                json!([f, needle]),
                                json!(ok),
                                if ok { "passed" } else { "failed" },
                            )?;
                        }
                    }
                    self.associate(a, 0)?;
                    return Ok(json!("completed"));
                }
                ensure!(t.elapsed() < limit, "process timeout");
                sleep(Duration::from_millis(10));
            }
        }
        loop {
            self.running()?;
            if has(a, "--plain") {
                if let Some(path) = opt(a, "--ready-file") {
                    if Path::new(opt(a, "--cwd").unwrap_or("."))
                        .join(path)
                        .is_file()
                    {
                        break;
                    }
                } else if let Some(x) = &self.display {
                    if x.visible()? {
                        break;
                    }
                } else {
                    bail!("plain CLI requires --ready-file")
                }
            } else if self.tmp.join("api").exists() {
                let h = match self.rpc("hello", "", V::Null) {
                    Err(e)
                        if t.elapsed() < limit
                            && e.downcast_ref::<std::io::Error>().is_some_and(|e| {
                                e.kind() == std::io::ErrorKind::ConnectionRefused
                            }) =>
                    {
                        sleep(Duration::from_millis(15));
                        continue;
                    }
                    other => other?,
                };
                ensure!(
                    h["version"] == 1 && h["capabilities"].is_array(),
                    "unsupported handshake"
                );
                if !h["renderer"].is_null() {
                    self.data["renderer"] = report::clean(h["renderer"].clone());
                }
                self.cap = h["capabilities"].clone();
                break;
            }
            ensure!(t.elapsed() < limit, "readiness timeout");
            sleep(Duration::from_millis(20));
        }
        self.data["metrics"]["startup_ms"] = json!(t.elapsed().as_millis());
        self.event(
            "ready",
            json!("application ready"),
            self.cap.clone(),
            "passed",
        )?;
        self.serve(a)
    }
    fn alive(&mut self) -> Result<()> {
        ensure!(!stopped(), "interrupted");
        self.sample();
        if let Some(x) = &mut self.display {
            x.check()?
        }
        Ok(())
    }
    fn running(&mut self) -> Result<()> {
        self.alive()?;
        if let Some(s) = self.app.as_mut().unwrap().try_wait()? {
            bail!("early exit {s}")
        }
        Ok(())
    }
    fn serve(&mut self, a: &Args) -> Result<V> {
        let l = UnixListener::bind(self.tmp.join("control"))?;
        l.set_nonblocking(true)?;
        let mut idle = Instant::now();
        let ttl = Duration::from_secs(opt(a, "--idle").unwrap_or("600").parse()?);
        loop {
            self.running()?;
            ensure!(idle.elapsed() < ttl, "idle timeout");
            match l.accept() {
                Ok((mut s, _)) => {
                    peer(&s)?;
                    s.set_write_timeout(Some(Duration::from_secs(2)))?;
                    let Ok(v) = line(&s) else { continue };
                    let Ok(args) = serde_json::from_value::<Vec<String>>(v) else {
                        continue;
                    };
                    let Some(k) = args.first() else { continue };
                    self.running()?;
                    if k == "finish" || k == "stop" {
                        if k == "stop" {
                            self.event("stop", json!("finish"), json!("interrupted"), "failed")?
                        }
                        self.complete(a)?;
                        fs::remove_dir_all(&self.tmp)?;
                        let _ = writeln!(s, "{}", self.summary());
                        return Ok(V::Null);
                    }
                    let index = self.data["steps"].as_array().unwrap().len();
                    let result = validate(&args).and_then(|_| self.action(&args));
                    let response = match result {
                        Ok(r) => r,
                        Err(e) => {
                            self.event(
                                k,
                                protocol::expected(&args),
                                json!(e.to_string()),
                                "failed",
                            )?;
                            self.associate(&args, index)?;
                            json!({"error":report::redact(&e.to_string())})
                        }
                    };
                    let _ = writeln!(s, "{response}");
                    idle = Instant::now();
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    sleep(Duration::from_millis(20))
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    fn summary(&self) -> V {
        json!({"session":self.data["run_id"],"report":self.dir.join("report.html"),"status":self.data["status"],"metrics":self.data["metrics"]})
    }
    fn cleanup(&mut self) {
        if let Some(mut c) = self.app.take() {
            signal_group(c.id(), libc::SIGTERM);
            sleep(Duration::from_millis(40));
            signal_group(c.id(), libc::SIGKILL);
            let _ = c.wait();
        }
        self.display.take();
    }
    fn complete(&mut self, a: &Args) -> Result<()> {
        self.sample();
        let elapsed = self.start.elapsed().as_millis();
        self.cleanup();
        report::path(self.dir.to_str().context("output path")?, false)?;
        for k in ["stdout", "stderr"] {
            if let Ok(f) = fs::File::open(self.tmp.join(k)) {
                let mut b = vec![];
                f.take(65536).read_to_end(&mut b)?;
                self.data["diagnostics"][k] = json!({"file":k,"limited":b.len()==65536});
                atomic(
                    &self.dir.join(k),
                    report::redact(&String::from_utf8_lossy(&b).replace(&self.token, "[redacted]")),
                )?;
            }
        }
        self.data["metrics"]["elapsed_ms"] = json!(elapsed);
        if self.peak > 0 {
            self.data["metrics"]["cpu_ms"] = json!(self.cpu);
            self.data["metrics"]["peak_kib"] = json!(self.peak);
        }
        self.thresholds(a)?;
        if self.data["status"] == "running" {
            self.data["status"] = json!("passed")
        }
        self.save()?;
        report::render(&self.dir, &self.data)
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        self.cleanup();
        let _ = fs::remove_dir_all(&self.tmp);
    }
}
fn new_run(id: &str) -> Result<Run> {
    let tmp = runtime()?.join(safe(id)?);
    fs::create_dir(&tmp)?;
    Ok(Run {
        dir: PathBuf::new(),
        tmp,
        data: V::Null,
        start: Instant::now(),
        app: None,
        display: None,
        token: random()?,
        seq: 0,
        cap: json!([]),
        peak: 0,
        cpu: 0,
    })
}
fn execute(a: &Args, argv: &Args, id: &str) -> Result<V> {
    let mut run = new_run(id)?;
    fs::create_dir(run.tmp.join("data"))?;
    run.init(a, argv, id)?;
    atomic(
        &run.tmp.join("state"),
        json!({"pid":std::process::id(),"dir":run.dir}).to_string(),
    )?;
    match run.launch(a, argv) {
        Ok(V::Null) => return Ok(V::Null),
        Ok(_) => (),
        Err(e) => run.event(
            "execution",
            json!("complete"),
            json!(format!("{e:#}")),
            "failed",
        )?,
    }
    run.complete(a)?;
    Ok(run.summary())
}
fn send(p: &Path, a: &Args) -> Result<V> {
    let mut s = UnixStream::connect(p.join("control"))?;
    let state: V = serde_json::from_slice(&fs::read(p.join("state"))?)?;
    ensure!(state["pid"] == peer(&s)?, "wrong supervisor");
    writeln!(s, "{}", json!(a))?;
    s.set_read_timeout(Some(timeout(a)? + Duration::from_secs(8)))?;
    let mut b = String::new();
    BufReader::new(s).read_line(&mut b)?;
    Ok(serde_json::from_str(&b)?)
}
fn positional(a: &Args) -> usize {
    match a[0].as_str() {
        "report" | "capture" | "note" | "skip" | "get" | "invoke" | "click" | "key" => 2,
        "compare" | "set" | "text" | "select" | "seek" => 3,
        "wait" | "expect" => 4,
        _ => 1,
    }
}
fn arity(flag: &str) -> Result<usize> {
    Ok(match flag {
        "--desktop" | "--wayland" | "--headless" | "--visual" | "--gui" | "--cli" | "--plain"
        | "--preview" | "--json" => 0,
        "--contains" => 2,
        "--app" | "--ticket" | "--out" | "--plan" | "--cwd" | "--timeout" | "--exit" | "--file"
        | "--ready-file" | "--idle" | "--max-ms" | "--max-startup" | "--max-kib" | "--max-cpu"
        | "--previous" | "--region" | "--ratio" | "--tolerance" | "--scope" | "--criterion"
        | "--ignore" | "--session" => 1,
        _ => bail!("unexpected option {flag}"),
    })
}
fn validate(a: &Args) -> Result<()> {
    let mut i = positional(a);
    ensure!(a.len() >= i, "missing arguments");
    while i < a.len() {
        let k = a[0].as_str();
        let launch = matches!(k, "start" | "run");
        let allowed = match a[i].as_str() {
            "--json" => true,
            "--app" | "--ticket" | "--out" | "--plan" | "--max-ms" | "--previous" => {
                launch || k == "compare"
            }
            "--max-kib" | "--max-cpu" | "--cwd" => launch,
            "--desktop" | "--wayland" | "--headless" | "--gui" => launch || k == "doctor",
            "--preview" => k == "doctor",
            "--cli" | "--plain" | "--idle" | "--ready-file" | "--max-startup" => k == "start",
            "--exit" | "--contains" | "--file" => k == "run",
            "--visual" | "--ignore" | "--region" | "--ratio" | "--tolerance" => k == "compare",
            "--scope" => k == "inspect",
            "--timeout" => launch || matches!(k, "click" | "wait"),
            "--criterion" => matches!(
                k,
                "run"
                    | "compare"
                    | "expect"
                    | "wait"
                    | "note"
                    | "skip"
                    | "capture"
                    | "click"
                    | "key"
                    | "invoke"
                    | "set"
                    | "text"
                    | "select"
                    | "seek"
                    | "get"
                    | "inspect"
            ),
            "--session" => !launch && !matches!(k, "compare" | "doctor" | "report" | "sessions"),
            _ => false,
        };
        ensure!(allowed, "unsupported option {} for {k}", a[i]);
        i += arity(&a[i])? + 1;
        ensure!(i <= a.len(), "missing option value");
    }
    if let Some(id) = opt(a, "--criterion") {
        safe(id)?;
    }
    if let Some(id) = opt(a, "--session") {
        safe(id)?;
    }
    ensure!(
        ["--cli", "--desktop", "--gui", "--wayland", "--headless"]
            .iter()
            .filter(|k| has(a, k))
            .count()
            <= 1,
        "conflicting display modes"
    );
    ensure!(
        !has(a, "--ready-file") || has(a, "--plain"),
        "--ready-file needs --plain"
    );
    timeout(a)?;
    Ok(())
}
fn main_result() -> Result<V> {
    let mut args = env::args().skip(1).collect::<Vec<_>>();
    let argv = if let Some(i) = args.iter().position(|k| k == "--") {
        args.split_off(i + 1)
    } else {
        vec![]
    };
    if args.last().is_some_and(|s| s == "--") {
        args.pop();
    }
    let a = &args;
    let k = arg(a, 0)?;
    validate(a)?;
    ensure!(
        argv.is_empty() || matches!(k, "run" | "start"),
        "unexpected program arguments"
    );
    match k {
        "--help" | "help" => {
            println!("{}", include_str!("../help.txt"));
            Ok(V::Null)
        }
        "--version" => {
            println!(
                "rig-verify {} protocol 1 evidence 1",
                env!("CARGO_PKG_VERSION")
            );
            Ok(V::Null)
        }
        "doctor" => doctor::doctor(a),
        "report" => {
            let p = report::path(arg(a, 1)?, false)?;
            let d = report::load(&p)?;
            report::render(&p, &d)?;
            Ok(json!({"report":p.join("report.html")}))
        }
        "run" | "start" | "compare" => {
            let id = format!("{}-{}", now(), &random()?[..10]);
            if k == "compare" {
                return report::compare_run(a, &id);
            }
            if k == "run" {
                return execute(a, &argv, &id);
            }
            if let Ok(id) = env::var("_DC_SUPERVISE") {
                return execute(a, &argv, &id);
            }
            let p = runtime()?.join(&id);
            let mut cmd = Command::new(env::current_exe()?);
            unsafe {
                cmd.pre_exec(|| {
                    if libc::setsid() < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    Ok(())
                });
            }
            let mut child = cmd
                .env("_DC_SUPERVISE", &id)
                .args(a)
                .arg("--")
                .args(argv)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let t = Instant::now();
            loop {
                if p.join("control").exists()
                    && let Ok(v) = send(&p, &["status".into()])
                {
                    return Ok(v);
                }
                if child.try_wait()?.is_some() {
                    let mut b = String::new();
                    child.stdout.take().unwrap().read_to_string(&mut b)?;
                    return serde_json::from_str(&b).context("supervisor exited");
                }
                if stopped() || t.elapsed() > timeout(a)? + Duration::from_secs(12) {
                    unsafe {
                        libc::kill(child.id() as i32, libc::SIGTERM);
                    }
                    bail!("supervisor timeout")
                }
                sleep(Duration::from_millis(25));
            }
        }
        _ => {
            let r = runtime()?;
            let mut list = vec![];
            for entry in fs::read_dir(&r)? {
                let p = entry?.path();
                if p.join("state").is_file() {
                    private(&p)?;
                    list.push(p)
                }
            }
            if k == "sessions" {
                return Ok(json!(
                    list.iter()
                        .map(|p| p.file_name().unwrap().to_string_lossy())
                        .collect::<Vec<_>>()
                ));
            }
            let p = if let Some(id) = opt(a, "--session") {
                r.join(safe(id)?)
            } else {
                ensure!(list.len() == 1, "select --session ID from sessions");
                list.remove(0)
            };
            ensure!(p.is_dir(), "unknown session");
            private(&p)?;
            if k == "recover" {
                let v: V = serde_json::from_slice(&fs::read(p.join("state"))?)?;
                let pid = v["pid"].as_u64().context("missing pid")?;
                ensure!(
                    fs::read_to_string(format!("/proc/{pid}/stat"))
                        .map_or(true, |s| s.contains(") Z ")),
                    "supervisor still present"
                );
                let dir = report::path(v["dir"].as_str().context("missing dir")?, false)?;
                let mut d = report::load(&dir)?;
                if d["status"] == "running" {
                    d["status"] = json!("failed");
                    d["steps"].as_array_mut().unwrap().push(
                        json!({"kind":"recovery","status":"failed","actual":"supervisor lost"}),
                    );
                    atomic(&dir.join("results.json"), serde_json::to_vec_pretty(&d)?)?;
                }
                report::render(&dir, &d)?;
                fs::remove_dir_all(p)?;
                return Ok(json!({"recovered":dir}));
            }
            send(&p, a)
        }
    }
}
pub fn run_cli() {
    unsafe {
        libc::umask(0o077);
        for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            libc::signal(sig, stop as *const () as usize);
        }
    }
    let doctor_human =
        env::args().nth(1).as_deref() == Some("doctor") && !env::args().any(|a| a == "--json");
    let v = main_result().unwrap_or_else(|e| json!({"error":report::redact(&format!("{e:#}"))}));
    if !v.is_null() {
        if doctor_human && v["error"].is_null() {
            doctor::print_human(&v, "rig-verify");
        } else {
            println!("{v}")
        }
    }
    if !v["error"].is_null() {
        std::process::exit(2)
    }
    if v["status"] == "failed" {
        std::process::exit(1)
    }
}
