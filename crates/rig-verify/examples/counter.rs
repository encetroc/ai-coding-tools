use serde_json::{Value, json};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    os::unix::net::UnixListener,
};
fn main() -> std::io::Result<()> {
    let token = env::var("RIG_VERIFY_TOKEN").expect("start with rig-verify");
    let l = UnixListener::bind(env::var("RIG_VERIFY_SOCKET").unwrap())?;
    let mut count = 0;
    for conn in l.incoming() {
        let mut s = conn?;
        s.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
        let mut line = String::new();
        if BufReader::new((&s).take(65537))
            .read_line(&mut line)
            .is_err()
            || line.len() > 65536
            || !line.ends_with('\n')
        {
            continue;
        }
        let Ok(q) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let op = q["op"].as_str().unwrap_or("");
        let mut r = json!({"version":1,"seq":q["seq"]});
        if q["token"] != token {
            r["error"] = json!("unauthorized")
        } else if q["version"] != 1 {
            r["error"] = json!("unsupported version")
        } else if op == "hello" {
            r["result"] = json!({"version":1,"renderer":"not applicable","capabilities":["inspect","get","invoke"]})
        } else if q["id"] != "count" && !(op == "inspect" && q["id"] == "") {
            r["result"] = json!({"state":"absent"})
        } else {
            if op == "invoke" {
                count += 1;
            }
            let node = json!({"id":"count","name":"Count","role":"button","parent":null,"visible":true,"enabled":true,"selected":false,"focused":false,"value":count,"actions":["invoke"]});
            match op {
                "inspect" => r["result"] = json!([node]),
                "get" | "invoke" => r["result"] = node,
                _ => r["error"] = json!("unsupported"),
            }
        }
        let _ = writeln!(s, "{r}");
    }
    Ok(())
}
