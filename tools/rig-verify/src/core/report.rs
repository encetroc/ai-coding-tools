use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::fmt::Write as _;
pub fn redact(s: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)(?:[\w-]*(?:password|passwd|secret|token|api[_-]?key|authorization)|bearer)["']?\s*(?:[:=]\s*|\s+)(?:bearer\s+)?(?:"[^"]*"|'[^']*'|[^\s,;]+)"#).unwrap()
    });
    RE.replace_all(s, "[redacted]").into_owned()
}
pub fn clean(mut v: V) -> V {
    match &mut v {
        V::String(s) => *s = redact(s).chars().take(4096).collect(),
        V::Array(a) => {
            for x in a {
                *x = clean(x.take())
            }
        }
        V::Object(o) => {
            for (k, x) in o {
                let key = k.to_ascii_lowercase().replace(['_', '-'], "");
                *x = if [
                    "password",
                    "passwd",
                    "secret",
                    "token",
                    "apikey",
                    "authorization",
                ]
                .iter()
                .any(|suffix| key.ends_with(suffix))
                {
                    json!("[redacted]")
                } else {
                    clean(x.take())
                }
            }
        }
        _ => (),
    }
    v
}
pub fn path(s: &str, create: bool) -> Result<PathBuf> {
    let mut p = env::current_dir()?;
    let relative = Path::new(s).strip_prefix(&p).unwrap_or(Path::new(s));
    for c in relative.components() {
        match c {
            Component::Normal(n) => p.push(n),
            Component::CurDir => continue,
            _ => bail!("use workspace-relative paths without .."),
        }
        if create && !p.try_exists()? {
            fs::create_dir(&p)?
        }
        ensure!(p.symlink_metadata()?.is_dir(), "unsafe path")
    }
    Ok(p)
}
fn read(p: &Path) -> Result<Vec<u8>> {
    ensure!(p.symlink_metadata()?.is_file(), "unsafe asset");
    Ok(fs::read(p)?)
}
pub fn load(p: &Path) -> Result<V> {
    let d: V = serde_json::from_slice(&read(&p.join("results.json"))?)?;
    ensure!(
        d["schema"] == 1 && d["steps"].is_array(),
        "incompatible evidence"
    );
    Ok(d)
}
fn git(a: &[&str]) -> Option<String> {
    let o = Command::new("git").args(a).output().ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}
impl Run {
    pub fn init(&mut self, a: &Args, argv: &Args, id: &str) -> Result<()> {
        let app = safe(opt(a, "--app").unwrap_or("standalone"))?;
        let ticket = opt(a, "--ticket").unwrap_or("unticketed");
        let slug = safe(
            Path::new(ticket)
                .file_stem()
                .and_then(|v| v.to_str())
                .context("ticket slug")?,
        )?;
        let meta = if let Some(f) = opt(a, "--plan") {
            clean(serde_json::from_slice(&fs::read(f)?)?)
        } else {
            json!({})
        };
        ensure!(
            meta.is_object()
                && meta.get("criteria").is_none_or(V::is_object)
                && meta.get("manual").is_none_or(V::is_array),
            "invalid plan"
        );
        let rev = git(&["rev-parse", "HEAD"]);
        let dirty = git(&["status", "--porcelain"]).map(|s| !s.is_empty());
        let root = path(
            opt(a, "--out").unwrap_or(&format!(".scratch/{app}/verification")),
            true,
        )?;

        let parent = root.join(slug);
        if !parent.try_exists()? {
            fs::create_dir(&parent)?
        }
        ensure!(
            parent.symlink_metadata()?.is_dir(),
            "unsafe ticket directory"
        );
        self.dir = parent.join(id);
        fs::create_dir(&self.dir)?;
        fs::File::create_new(self.dir.join(".gitignore"))?.write_all(b"*\n")?;
        self.data = clean(
            json!({"schema":1,"run_id":id,"started_ms":now(),"app":app,"ticket":ticket,"revision":rev,"dirty":dirty,"environment":doctor::host(),"renderer":"unknown","metrics":{},"steps":[],"manual_acceptance":"pending","plan":meta,"status":"running","program":argv.first(),"cwd":opt(a,"--cwd").unwrap_or(".")}),
        );
        self.save()
    }
    pub fn thresholds(&mut self, a: &Args) -> Result<()> {
        for (flag, key) in [
            ("--max-ms", "elapsed_ms"),
            ("--max-startup", "startup_ms"),
            ("--max-cpu", "cpu_ms"),
            ("--max-kib", "peak_kib"),
        ] {
            if let Some(n) = opt(a, flag) {
                let val = self.data["metrics"][key].clone();
                let ok = val
                    .as_u64()
                    .zip(n.parse().ok())
                    .is_some_and(|(v, n)| v <= n);
                self.event(key, json!(n), val, if ok { "passed" } else { "failed" })?
            }
        }
        if let Some(old) = opt(a, "--previous") {
            match path(old, false).and_then(|p| load(&p)) {
                Ok(d) => self.event(
                    "previous → current",
                    d["metrics"].clone(),
                    self.data["metrics"].clone(),
                    "measurement",
                )?,
                Err(e) => self.event("previous", json!(old), json!(e.to_string()), "failed")?,
            }
        }
        if let Some(criteria) = self.data["plan"]["criteria"].as_object().cloned() {
            for (id, goal) in criteria {
                if !self.data["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|e| e["criterion"] == id && e["status"] == "passed")
                {
                    self.event("missing criterion", json!(id), goal, "failed")?
                }
            }
        }
        Ok(())
    }
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn show(v: &V) -> String {
    esc(&v
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string()))
}
fn img(p: &Path, n: &str) -> String {
    if let Ok(bytes) = safe(n).and_then(|n| read(&p.join(n))) {
        format!(
            "<img alt=\"{}\" src=\"data:image/png;base64,{}\">",
            esc(n),
            STANDARD.encode(bytes)
        )
    } else {
        "<b>Missing evidence</b>".into()
    }
}
pub fn render(p: &Path, d: &V) -> Result<()> {
    let mut h = String::from(
        r#"<!doctype html><meta charset=utf-8><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'"><title>rig-verify · verification</title><style>body{background:#f4f4ef;color:#162831;max-width:980px;margin:4% auto;padding:1em;font:17px/1.6 system-ui;overflow-wrap:anywhere}article,header{background:white;border-left:5px solid #477587;margin:12px 0;padding:16px}header{background:#133345;color:white}h1{margin:0}.failed{border-color:#b83217}.failed strong{color:#b83217}.passed{border-color:#168262}summary,label{cursor:pointer}pre{white-space:pre-wrap}img{max-width:100%}details[open] img{max-width:none}details{overflow:auto}.before:checked~.afterPic,.before:not(:checked)~.beforePic{display:none}small{opacity:.8}</style>"#,
    );
    write!(
        h,
        "<header>DEVCHECK / {} · {}<h1>{} — {}</h1>{}</header><h2>Criteria</h2>",
        show(&d["ticket"]),
        show(&d["run_id"]),
        show(&d["app"]),
        show(&d["status"]),
        show(&d["plan"]["goal"])
    )?;
    let steps = d["steps"].as_array().context("steps")?;
    if let Some(c) = d["plan"]["criteria"].as_object() {
        for (id, g) in c {
            let mut status = "missing";
            for e in steps.iter().filter(|e| e["criterion"] == *id) {
                if e["status"] == "failed" {
                    status = "failed";
                    break;
                }
                if e["status"] == "passed" {
                    status = "passed"
                }
            }
            write!(h, "<p>{} · {} — {status}", esc(id), show(g))?
        }
    }
    write!(
        h,
        "<p>Metrics {} · renderer {}<h2>Run history</h2>",
        show(&d["metrics"]),
        show(&d["renderer"])
    )?;
    let mut images = false;
    for e in steps {
        write!(
            h,
            "<article class=\"{}\"><strong>{} · {}</strong> <small>+{} ms {}</small><br>Expected {}<br>Actual {}",
            show(&e["status"]),
            show(&e["kind"]),
            show(&e["status"]),
            show(&e["ms"]),
            e["criterion"].as_str().map(esc).unwrap_or_default(),
            show(&e["expected"]),
            show(&e["actual"])
        )?;
        if let Some(n) = e["image"].as_str() {
            images = true;
            let i = img(p, n);
            write!(h, "{i}<details><summary>Full size</summary>{i}</details>")?
        }
        if let Some(files) = e["comparison"].as_array() {
            images = true;
            let mut pics = files.iter().map(|f| img(p, f.as_str().unwrap_or("")));
            write!(
                h,
                "<div><input type=checkbox class=before id=b{}><label for=b{}> Show baseline (unchecked shows candidate)</label><div class=beforePic>{}</div><div class=afterPic>{}</div>Difference {}</div>",
                h.len(),
                h.len(),
                pics.next().unwrap_or_default(),
                pics.next().unwrap_or_default(),
                pics.next().unwrap_or_default()
            )?
        }
        h.push_str("</article>")
    }
    h.push_str("<h2>Limitations</h2>Images alone establish no behavior. Hardware performance requires a verified hardware backend. ");
    if !images {
        h.push_str("No screenshot evidence. ")
    }
    h.push_str("<h2>Manual acceptance pending</h2>Only the user can accept. Local checkboxes do not change status.<ol>");
    if let Some(items) = d["plan"]["manual"].as_array() {
        for i in items {
            write!(
                h,
                "<li><label><input type=checkbox> {}</label></li>",
                show(i)
            )?
        }
    } else {
        h.push_str("<li>Review the outcome and missing checks with the user.</li>")
    }
    write!(
        h,
        "</ol><details><summary>Diagnostics</summary><pre>{}</pre>",
        show(&json!([
            d["environment"],
            d["revision"],
            d["dirty"],
            d["program"]
        ]))
    )?;
    for k in ["stdout", "stderr"] {
        let b = read(&p.join(k)).unwrap_or_else(|_| b"unavailable".to_vec());
        write!(
            h,
            "{k}<pre>{}</pre>",
            esc(&redact(&String::from_utf8_lossy(&b)))
        )?
    }
    h.push_str("</details>");
    atomic(&p.join("report.html"), h)
}
pub fn compare_run(a: &Args, id: &str) -> Result<V> {
    let mut run = new_run(id)?;
    run.init(a, &[], id)?;
    if let Err(e) = run.compare(a) {
        run.event("compare", json!(a), json!(format!("{e:#}")), "failed")?
    }
    run.associate(a, 0)?;
    run.complete(a)?;
    Ok(run.summary())
}

fn captures(dir: &str) -> Result<std::collections::BTreeMap<String, PathBuf>> {
    let root = path(dir, false)?;
    let data = load(&root)?;
    ensure!(
        data["status"] == "passed",
        "expected a completed passing run at {dir}"
    );
    let mut files = std::collections::BTreeMap::new();
    for step in data["steps"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["kind"] == "capture")
    {
        let caption = step["actual"]["caption"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .context("missing caption")?;
        let name = step["image"].as_str().context("missing image")?;
        ensure!(
            Path::new(name).file_name() == Some(name.as_ref()) && name.ends_with(".png"),
            "unsafe image name"
        );
        ensure!(
            files.insert(caption.to_owned(), root.join(name)).is_none(),
            "duplicate caption {caption} in {dir}"
        );
    }
    ensure!(!files.is_empty(), "no captures in {dir}");
    Ok(files)
}

fn rectangle(s: &str, w: u32, h: u32) -> Result<[u32; 4]> {
    let values = s
        .split(',')
        .map(str::parse::<u32>)
        .collect::<Result<Vec<_>, _>>()?;
    let [x, y, width, height]: [u32; 4] = values
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected X,Y,W,H"))?;
    ensure!(
        x < w && y < h && width > 0 && height > 0 && width <= w - x && height <= h - y,
        "invalid region"
    );
    Ok([x, y, width, height])
}

impl Run {
    fn compare(&mut self, a: &Args) -> Result<()> {
        if !has(a, "--visual") {
            return self.compare_pair(a, Path::new(&a[1]), Path::new(&a[2]), None);
        }
        let base = captures(&a[1])?;
        let mut new = captures(&a[2])?;
        for (caption, file) in base {
            let result = new
                .remove(&caption)
                .context("missing candidate capture")
                .and_then(|other| self.compare_pair(a, &file, &other, Some(&caption)));
            if let Err(e) = result {
                self.event(
                    "compare",
                    json!({"caption":caption}),
                    json!(format!("{e:#}")),
                    "failed",
                )?;
            }
        }
        for caption in new.keys() {
            self.event(
                "compare",
                json!({"caption":caption}),
                json!("missing baseline capture"),
                "failed",
            )?;
        }
        Ok(())
    }

    fn compare_pair(
        &mut self,
        a: &Args,
        base: &Path,
        new: &Path,
        caption: Option<&str>,
    ) -> Result<()> {
        let mut files = vec![];
        let mut images = vec![];
        for (f, label) in [(base, "baseline"), (new, "candidate")] {
            let bytes = read(f).with_context(|| format!("missing {label} {}", f.display()))?;
            let n = format!(
                "{}-{label}.png",
                self.data["steps"].as_array().unwrap().len()
            );
            atomic(&self.dir.join(&n), &bytes)?;
            files.push(n);
            images.push(
                image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)?.to_rgba8(),
            );
        }
        let (w, h) = images[0].dimensions();
        ensure!(images[1].dimensions() == (w, h), "size mismatch");
        let r = opt(a, "--region")
            .map(|s| rectangle(s, w, h))
            .transpose()?
            .unwrap_or([0, 0, w, h]);
        let ignored = opt(a, "--ignore")
            .map(|s| {
                s.split(';')
                    .map(|rect| rectangle(rect, w, h))
                    .collect::<Result<Vec<_>>>()
            })
            .transpose()?
            .unwrap_or_default();
        let mut compared = 0u64;
        let tol: u8 = opt(a, "--tolerance").unwrap_or("0").parse()?;
        let max: f64 = opt(a, "--ratio").unwrap_or("0").parse()?;
        ensure!((0.0..=1.0).contains(&max), "invalid ratio");
        let mut count = 0u64;
        let mut map = image::RgbImage::new(w, h);
        for y in r[1]..r[1] + r[3] {
            for x in r[0]..r[0] + r[2] {
                if ignored.iter().any(|&[left, top, width, height]| {
                    x >= left && x < left + width && y >= top && y < top + height
                }) {
                    continue;
                }
                compared += 1;
                let diff = images[0][(x, y)]
                    .0
                    .into_iter()
                    .zip(images[1][(x, y)].0)
                    .map(|(a, b)| a.abs_diff(b))
                    .max()
                    .unwrap();
                if diff > tol {
                    count += 1;
                    map.put_pixel(x, y, image::Rgb([255, 255 - diff, 0]))
                }
            }
        }
        ensure!(compared > 0, "all pixels ignored");
        let ratio = count as f64 / compared as f64;
        let n = format!("{}-diff.png", self.data["steps"].as_array().unwrap().len());
        map.save(self.dir.join(&n))?;
        files.push(n);
        self.event(
            "compare",
            json!({"caption":caption,"ignored":ignored,"max_ratio":max,"region":r,"tolerance":tol}),
            json!({"compared":compared,"changed":count,"ratio":ratio}),
            if ratio <= max { "passed" } else { "failed" },
        )?;
        self.data["steps"]
            .as_array_mut()
            .unwrap()
            .last_mut()
            .unwrap()["comparison"] = json!(files);
        self.save()
    }
}

#[test]
fn nested_credentials() {
    let v = clean(
        json!({"items":[{"access_token":"hidden","refreshToken":"hidden","client-secret":"hidden","apiKey":"hidden","Authorization":"hidden","passwd":"hidden","token_count":4}]}),
    );
    assert!(!v.to_string().contains("hidden"));
    assert_eq!(v["items"][0]["token_count"], 4);
}
