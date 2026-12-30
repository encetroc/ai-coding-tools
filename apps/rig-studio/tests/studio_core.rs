use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_dir(prefix: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "rig-studio-test-{prefix}-{}-{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn create_fixture_repo(root: &std::path::Path) {
    fs::create_dir_all(root.join(".git")).unwrap();
    fs::write(
        root.join("GLOSSARY-MAP.md"),
        "# Glossary Map\n\n\
| Slug | App-type | Source | Planning | Glossary | Tests |\n\
| --- | --- | --- | --- | --- | --- |\n\
| workspace | rig:workspace | `crates/` | `.scratch/workspace/` | `.scratch/workspace/GLOSSARY.md` | `cargo test` |\n\
| demo | rig:desktop-egui | `apps/demo/` | `.scratch/demo/` | `.scratch/demo/GLOSSARY.md` | `cargo test -p demo` |\n",
    )
    .unwrap();

    fs::create_dir_all(root.join("apps/demo/src")).unwrap();
    fs::create_dir_all(root.join(".scratch/_feedback")).unwrap();
    fs::write(
        root.join(".scratch/_feedback/01-gap.md"),
        "# Feedback gap\n\nDetails here.\n",
    )
    .unwrap();

    let demo_plan = root.join(".scratch/demo");
    fs::create_dir_all(demo_plan.join("issues/archive")).unwrap();
    fs::create_dir_all(demo_plan.join("verification/01-alpha/run-1")).unwrap();
    fs::write(demo_plan.join("roadmap.md"), "# Roadmap — demo\n\nHello.\n").unwrap();
    fs::write(
        demo_plan.join("inbox.md"),
        "# Inbox — demo\n\n- Existing idea\n",
    )
    .unwrap();
    fs::write(
        demo_plan.join("GLOSSARY.md"),
        "# Glossary — demo\n\n- **Term:** Def.\n",
    )
    .unwrap();

    fs::write(
        demo_plan.join("issues/01-ready-task.md"),
        "---\nid: 01\napp: demo\nstatus: ready\noutcome: first\nblocked_by: []\n---\n\n# 01 — Ready task\n\n- **Status:** `ready`\n\n## Manual verification\n\n- [ ] Step one\n- [x] Step two\n",
    )
    .unwrap();

    fs::write(
        demo_plan.join("issues/02-verify-task.md"),
        "---\nid: 02\napp: demo\nstatus: verify\noutcome: second\nblocked_by: []\n---\n\n# 02 — Verify task\n\n- **Status:** `verify`\n\n## Manual verification\n\n- [ ] Check window\n- [ ] Check capture\n",
    )
    .unwrap();

    fs::write(
        demo_plan.join("issues/archive/00-old-task.md"),
        "---\nid: 00\napp: demo\nstatus: done\noutcome: zero\nblocked_by: []\n---\n\n# 00 — Old task\n\n- **Status:** `done`\n",
    )
    .unwrap();

    fs::write(
        demo_plan.join("verification/01-alpha/run-1/report.html"),
        "<!doctype html><header><h1>demo — passed</h1>Test goal</header><h2>Criteria</h2><p>c1 — passed<article class=\"passed\"><strong>ready · passed</strong><br>Expected ready<br>Actual ok</article>",
    )
    .unwrap();
    fs::write(
        demo_plan.join("verification/01-alpha/run-1/results.json"),
        r#"{"app":"demo","run_id":"run-1","status":"passed","plan":{"goal":"Test goal","criteria":{"c1":"works"}}}"#,
    )
    .unwrap();
}

#[test]
fn resolves_repo_root_and_discovers_glossary_map_and_scratch() {
    let dir = temp_dir("discover");
    create_fixture_repo(&dir);

    let nested = dir.join("apps/demo/src");
    let resolved = rig_studio::model::resolve_repo_root(&nested).expect("resolve repo root");
    assert_eq!(resolved, fs::canonicalize(&dir).unwrap());

    let repo = rig_studio::model::load_repo(&resolved).expect("load repo");
    assert_eq!(repo.apps.len(), 2);
    assert_eq!(repo.apps[0].slug, "workspace");
    assert_eq!(repo.apps[1].slug, "demo");
    assert_eq!(repo.apps[1].verify_count(), 1);
    assert_eq!(repo.feedback.len(), 1);

    // verify tickets must be surfaced before ready tickets
    let tickets = &repo.apps[1].active_tickets;
    assert_eq!(tickets.len(), 2);
    assert_eq!(tickets[0].id, "02");
    assert_eq!(tickets[0].status, "verify");
    assert_eq!(tickets[1].id, "01");
    assert_eq!(tickets[1].status, "ready");
    assert_eq!(repo.apps[1].archived_tickets.len(), 1);
    assert_eq!(repo.apps[1].verification_runs.len(), 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn toggles_checklist_and_accepts_and_reopens_ticket() {
    let dir = temp_dir("workflows");
    create_fixture_repo(&dir);
    let ticket_path = dir.join(".scratch/demo/issues/02-verify-task.md");

    // Toggle first manual checklist item
    rig_studio::model::toggle_manual_checklist_item(&ticket_path, 0).expect("toggle item");
    let content = fs::read_to_string(&ticket_path).unwrap();
    assert!(content.contains("- [x] Check window"));
    assert!(content.contains("- [ ] Check capture"));

    // Accept ticket -> status: done + moved to issues/archive/
    let archived_path = rig_studio::model::accept_ticket(&ticket_path).expect("accept ticket");
    assert!(!ticket_path.exists());
    assert!(archived_path.exists());
    let archived_content = fs::read_to_string(&archived_path).unwrap();
    assert!(archived_content.contains("status: done"));
    assert!(archived_content.contains("- **Status:** `done`"));

    // Reopen ticket -> status: ready + moved back to issues/
    let reopened_path = rig_studio::model::reopen_ticket(&archived_path).expect("reopen ticket");
    assert!(!archived_path.exists());
    assert!(reopened_path.exists());
    let reopened_content = fs::read_to_string(&reopened_path).unwrap();
    assert!(reopened_content.contains("status: ready"));
    assert!(reopened_content.contains("- **Status:** `ready`"));

    // Inbox append
    let inbox_path = dir.join(".scratch/demo/inbox.md");
    rig_studio::model::append_inbox_item(&inbox_path, "New captured item").expect("append inbox");
    let inbox_content = fs::read_to_string(&inbox_path).unwrap();
    assert!(inbox_content.contains("- Existing idea"));
    assert!(inbox_content.contains("- New captured item"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn single_instance_socket_handoff_and_session_persistence() {
    let dir = temp_dir("ipc");
    let repo_a = dir.join("repo-a");
    let repo_b = dir.join("repo-b");
    create_fixture_repo(&repo_a);
    create_fixture_repo(&repo_b);

    let sock_path = dir.join("studio.sock");
    let (tx, rx) = std::sync::mpsc::channel();
    let _server = rig_studio::ipc::IpcServer::bind(&sock_path, move |cmd| {
        let _ = tx.send(cmd);
    })
    .expect("bind ipc server");

    // Attempting to bind a second server on a live socket must fail without unlinking it
    assert!(rig_studio::ipc::IpcServer::bind(&sock_path, |_| {}).is_err());

    let forwarded = rig_studio::ipc::try_send_open_repo(&sock_path, &repo_b).expect("send repo");
    assert!(forwarded);
    let received = rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("receive repo path");
    assert_eq!(
        received,
        rig_studio::ipc::IpcCommand::OpenRepo(fs::canonicalize(&repo_b).unwrap())
    );

    // Focus handoff (no repo path) succeeds against the live server
    let focused = rig_studio::ipc::try_send_focus(&sock_path).expect("send focus");
    assert!(focused);
    let focus_cmd = rx
        .recv_timeout(std::time::Duration::from_secs(2))
        .expect("receive focus");
    assert_eq!(focus_cmd, rig_studio::ipc::IpcCommand::Focus);

    // Session persistence round-trip
    let state_dir = dir.join("state");
    let mut session = rig_studio::state::SessionState::default();
    session.open_repo(&fs::canonicalize(&repo_a).unwrap());
    session.open_repo(&fs::canonicalize(&repo_b).unwrap());
    // Deduplicate
    session.open_repo(&fs::canonicalize(&repo_a).unwrap());
    assert_eq!(session.open_repos.len(), 2);
    assert_eq!(
        session.active_repo.as_deref(),
        Some(fs::canonicalize(&repo_a).unwrap().as_path())
    );
    session.repo_views.insert(
        fs::canonicalize(&repo_a).unwrap(),
        rig_studio::state::PersistedRepoView {
            selected: rig_studio::state::PersistedSelection::AppRoadmap("demo".into()),
            expanded_nodes: vec!["app.demo".into(), "app.demo.issues".into()],
            show_raw_html: false,
            step_filter: "captures".into(),
        },
    );
    session.save(&state_dir).expect("save session");

    let loaded = rig_studio::state::SessionState::load(&state_dir);
    assert_eq!(loaded.open_repos.len(), 2);
    assert_eq!(loaded.active_repo, session.active_repo);
    assert!(loaded.recent_repos.len() >= 2);
    let restored_view = loaded
        .repo_views
        .get(&fs::canonicalize(&repo_a).unwrap())
        .expect("restored view");
    assert_eq!(
        restored_view.selected,
        rig_studio::state::PersistedSelection::AppRoadmap("demo".into())
    );
    assert_eq!(
        restored_view.expanded_nodes,
        vec!["app.demo".to_string(), "app.demo.issues".to_string()]
    );
    assert_eq!(restored_view.step_filter, "captures");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parses_html_report_archives_feedback_and_detects_disk_changes() {
    let dir = temp_dir("extra");
    create_fixture_repo(&dir);

    let run_dir = dir.join(".scratch/demo/verification/01-alpha/run-1");
    let parsed = rig_studio::report_view::parse_report(
        Some(&run_dir.join("report.html")),
        Some(&run_dir.join("results.json")),
    );
    assert_eq!(parsed.status, "passed");
    assert!(parsed.title.contains("demo"));
    assert_eq!(parsed.steps.len(), 1);

    let fp1 = rig_studio::model::compute_repo_fingerprint(&dir);
    fs::write(
        dir.join(".scratch/demo/roadmap.md"),
        "# Roadmap — demo\n\nUpdated externally!\n",
    )
    .unwrap();
    let fp2 = rig_studio::model::compute_repo_fingerprint(&dir);
    assert_ne!(fp1, fp2);

    let fb_path = dir.join(".scratch/_feedback/01-gap.md");
    let archived_fb = rig_studio::model::archive_feedback_item(&fb_path).expect("archive feedback");
    assert!(!fb_path.exists());
    assert!(archived_fb.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cli_version_exits_zero() {
    let bin = env!("CARGO_BIN_EXE_rig-studio");
    let out = std::process::Command::new(bin)
        .arg("--version")
        .output()
        .expect("run rig-studio --version");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("rig-studio "));
}

#[test]
fn parses_inline_png_in_report_html() {
    use base64::Engine;
    let dir = temp_dir("png-report");
    let mut png_bytes = Vec::new();
    let img = image::RgbaImage::from_pixel(4, 4, image::Rgba([0x4e, 0xd8, 0xb2, 0xff]));
    let mut cursor = std::io::Cursor::new(&mut png_bytes);
    img.write_to(&mut cursor, image::ImageFormat::Png)
        .expect("encode png");
    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);

    let html_path = dir.join("report.html");
    fs::write(
        &html_path,
        format!(
            "<!doctype html><header><h1>demo — passed</h1>Goal</header>\
             <article class=\"evidence\"><strong>capture · evidence</strong><br>\
             <img alt=\"shot.png\" src=\"data:image/png;base64,{b64}\"></article>"
        ),
    )
    .unwrap();

    let parsed = rig_studio::report_view::parse_report(Some(&html_path), None);
    assert_eq!(parsed.steps.len(), 1);
    let (name, decoded) = parsed.steps[0]
        .image_png_bytes
        .as_ref()
        .expect("inline png decoded");
    assert_eq!(name, "shot.png");
    let loaded = image::load_from_memory(decoded).expect("valid png bytes");
    assert_eq!(loaded.width(), 4);
    assert_eq!(loaded.height(), 4);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn toggles_any_markdown_checkbox_ignoring_fenced_code() {
    let dir = temp_dir("md-cb");
    let doc = dir.join("doc.md");
    fs::write(
        &doc,
        "# Doc\n\n- [ ] First\n\n```md\n- [ ] Inside code block\n```\n\n- [x] Second\n",
    )
    .unwrap();

    let c1 = rig_studio::model::toggle_markdown_checkbox(&doc, 0).expect("toggle 0");
    assert!(c1);
    let c2 = rig_studio::model::toggle_markdown_checkbox(&doc, 1).expect("toggle 1");
    assert!(!c2);

    let text = fs::read_to_string(&doc).unwrap();
    assert!(text.contains("- [x] First"));
    assert!(text.contains("- [ ] Inside code block"));
    assert!(text.contains("- [ ] Second"));

    let _ = fs::remove_dir_all(&dir);
}
