use super::*;
pub trait Display {
    fn bind(&self, c: &mut Command);
    fn check(&mut self) -> Result<()>;
    fn verify(&mut self) -> Result<()>;
    fn visible(&self) -> Result<bool>;
    fn click(&mut self, node: &V) -> Result<()>;
    fn key(&mut self, spec: &str) -> Result<()>;
    fn capture(&mut self, path: &Path) -> Result<()>;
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
            self.display
                .as_mut()
                .context("no private display")?
                .click(&n)?;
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
                self.display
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
            "key" => {
                status = "action";
                let spec = arg(a, 1)?;
                self.display
                    .as_mut()
                    .context("no private display")?
                    .key(spec)?;
                json!({"key": spec})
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
