#![cfg(feature = "desktop-egui")]

use rig_bridge::core::RendererInfo;
use rig_bridge::desktop_egui::{EguiBridge, MutationRequest};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rig-bridge-desktop-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn socket(&self) -> PathBuf {
        self.0.join("api")
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn rpc(sock: &Path, token: &str, seq: u64, op: &str, id: &str, value: Value) -> Value {
    let mut stream = UnixStream::connect(sock).expect("connect");
    let req = json!({
        "version": 1,
        "seq": seq,
        "token": token,
        "op": op,
        "id": id,
        "value": value,
    });
    writeln!(stream, "{req}").expect("write");
    stream.flush().expect("flush");
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).expect("read");
    serde_json::from_str(&line).expect("json")
}

#[test]
fn tracks_bounds_occlusion_revision_and_drains_ops_on_ui_thread() {
    let dir = TestDir::new("bridge");
    let sock = dir.socket();
    let token = "egui-secret";
    let ui_thread_id = thread::current().id();

    let ctx = egui::Context::default();
    let mut bridge = EguiBridge::new(
        "rig.bridge.desktop.test",
        ["inspect", "get", "invoke", "set", "seek"],
        RendererInfo::new("TestGL", "opengl", "software"),
    );

    let mut count: i64 = 0;
    let mut timeline: i64 = 20;
    let mut covered = false;
    let mut ran_on_ui_thread = false;

    let run_frame = |ctx: &egui::Context,
                     bridge: &mut EguiBridge,
                     count: &mut i64,
                     timeline: &mut i64,
                     covered: &mut bool,
                     ran_on_ui_thread: &mut bool| {
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(raw_input, |ctx| {
            bridge.begin_frame(ctx);
            bridge.drain_mutations(|req: &MutationRequest| {
                assert_eq!(
                    thread::current().id(),
                    ui_thread_id,
                    "mutations must execute on the UI thread"
                );
                *ran_on_ui_thread = true;
                match (req.op.as_str(), req.id.as_str()) {
                    ("invoke", "app.inc") => {
                        *count += 1;
                        Ok(())
                    }
                    ("invoke", "app.cover") => {
                        *covered = true;
                        Ok(())
                    }
                    ("seek", "app.timeline") => {
                        let v = req.value.as_i64().ok_or("invalid value")?;
                        if !(0..=100).contains(&v) {
                            return Err("invalid value".into());
                        }
                        *timeline = v;
                        Ok(())
                    }
                    _ => Err("unsupported".into()),
                }
            });

            egui::CentralPanel::default().show(ctx, |ui| {
                bridge.register_window("app", "Test App");
                let inc_resp = ui.button("Increment");
                bridge
                    .register_widget("app.inc", "button", "Increment", &inc_resp)
                    .parent("app")
                    .actions(["click", "invoke"])
                    .occluded(*covered)
                    .track_revision();

                let val_resp = ui.label(count.to_string());
                bridge
                    .register_widget("app.val", "label", "Count", &val_resp)
                    .parent("app")
                    .value(*count);

                let cover_resp = ui.button("Cover");
                bridge
                    .register_widget("app.cover", "button", "Cover", &cover_resp)
                    .parent("app")
                    .actions(["invoke"]);

                let slider_resp = ui.add(egui::Slider::new(timeline, 0..=100));
                bridge
                    .register_widget("app.timeline", "slider", "Timeline", &slider_resp)
                    .parent("app")
                    .actions(["seek"])
                    .value(*timeline)
                    .range(0, 100);
            });

            bridge.finish_frame(ctx);
        });
    };

    // Frame 1: populate initial geometry, then bind explicitly for the test.
    run_frame(
        &ctx,
        &mut bridge,
        &mut count,
        &mut timeline,
        &mut covered,
        &mut ran_on_ui_thread,
    );
    bridge.bind(&sock, token, ctx.clone()).expect("bind bridge");

    // Simulate activation on UI thread and verify revision increments.
    assert_eq!(bridge.revision("app.inc"), 0);
    assert_eq!(bridge.record_activation("app.inc"), 1);

    let sock_clone = sock.clone();
    let client = thread::spawn(move || {
        let hello = rpc(&sock_clone, token, 1, "hello", "", Value::Null);
        assert_eq!(hello["result"]["version"], 1);
        assert_eq!(hello["result"]["renderer"]["toolkit"], "egui/Wayland");
        assert_eq!(
            hello["result"]["renderer"]["window_size"],
            json!([400, 300])
        );

        let inc = rpc(&sock_clone, token, 2, "get", "app.inc", Value::Null);
        assert_eq!(inc["result"]["revision"], 1);
        assert_eq!(inc["result"]["occluded"], false);
        assert!(inc["result"]["bounds"][2].as_f64().unwrap() > 0.0);

        let inv = rpc(&sock_clone, token, 3, "invoke", "app.inc", Value::Null);
        assert_eq!(inv["result"]["id"], "app.inc");

        let val = rpc(&sock_clone, token, 4, "get", "app.val", Value::Null);
        assert_eq!(val["result"]["value"], 1);

        let seek = rpc(&sock_clone, token, 5, "seek", "app.timeline", json!(75));
        assert_eq!(seek["result"]["value"], 75);

        let cov = rpc(&sock_clone, token, 6, "invoke", "app.cover", Value::Null);
        assert!(cov.get("result").is_some());

        let inc_cov = rpc(&sock_clone, token, 7, "get", "app.inc", Value::Null);
        assert_eq!(inc_cov["result"]["occluded"], true);
    });

    // Pump UI frames until the client thread completes.
    for _ in 0..200 {
        if client.is_finished() {
            break;
        }
        run_frame(
            &ctx,
            &mut bridge,
            &mut count,
            &mut timeline,
            &mut covered,
            &mut ran_on_ui_thread,
        );
        thread::sleep(Duration::from_millis(5));
    }

    client.join().expect("client assertions passed");
    assert!(ran_on_ui_thread);
    assert_eq!(count, 1);
    assert_eq!(timeline, 75);
    assert!(covered);
}

#[test]
fn defers_mutating_reply_until_next_begin_frame() {
    let dir = TestDir::new("post-present");
    let sock = dir.socket();
    let token = "defer-secret";

    let ctx = egui::Context::default();
    let mut bridge = EguiBridge::new(
        "rig.bridge.desktop.defer",
        ["inspect", "get", "invoke"],
        RendererInfo::new("TestGL", "opengl", "software"),
    );

    let mut count: i64 = 0;

    let run_frame = |ctx: &egui::Context, bridge: &mut EguiBridge, count: &mut i64| {
        let raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(300.0, 200.0),
            )),
            ..Default::default()
        };
        let _ = ctx.run(raw_input, |ctx| {
            bridge.begin_frame(ctx);
            bridge.drain_mutations(|req: &MutationRequest| {
                match (req.op.as_str(), req.id.as_str()) {
                    ("invoke", "app.inc") => {
                        *count += 1;
                        Ok(())
                    }
                    _ => Err("unsupported".into()),
                }
            });

            egui::CentralPanel::default().show(ctx, |ui| {
                bridge.register_window("app", "Defer Test");
                let btn = ui.button("Inc");
                bridge
                    .register_widget("app.inc", "button", "Inc", &btn)
                    .parent("app")
                    .actions(["invoke"])
                    .value(*count);
            });

            bridge.finish_frame(ctx);
        });
    };

    // Frame 1: initial layout + bind.
    run_frame(&ctx, &mut bridge, &mut count);
    bridge.bind(&sock, token, ctx.clone()).expect("bind bridge");

    // Spawn client sending `invoke` on `app.inc`.
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    let sock_clone = sock.clone();
    let client = thread::spawn(move || {
        let resp = rpc(&sock_clone, token, 1, "invoke", "app.inc", Value::Null);
        let _ = done_tx.send(resp);
    });

    // Pump frames until the mutation is drained and applied (count == 1).
    for _ in 0..100 {
        if count == 1 {
            break;
        }
        run_frame(&ctx, &mut bridge, &mut count);
        if count == 0 {
            thread::sleep(Duration::from_millis(5));
        }
    }
    assert_eq!(count, 1, "mutation should have executed on the UI thread");

    // Immediately after the mutating frame's finish_frame, the reply must NOT
    // have been delivered yet (frame has not been presented).
    assert!(
        done_rx.recv_timeout(Duration::from_millis(40)).is_err(),
        "invoke reply must be deferred until the next begin_frame after presentation"
    );

    // Next frame's begin_frame (post-present) must flush the staged reply.
    run_frame(&ctx, &mut bridge, &mut count);
    let resp = done_rx
        .recv_timeout(Duration::from_secs(2))
        .expect("invoke reply should arrive on next begin_frame");
    assert_eq!(resp["result"]["id"], "app.inc");
    assert_eq!(resp["result"]["value"], 1);

    client.join().expect("client thread finished");
}
