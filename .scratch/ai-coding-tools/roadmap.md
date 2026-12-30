# Roadmap — rig (`ai-coding-tools`)

> Repo name stays `ai-coding-tools` for now; the toolkit and binaries are named `rig`.

## Purpose

A lightweight, local-first AI coding and verification toolkit for Rust monorepos (starting with the `rig:desktop-egui` stack: Wayland + `egui`/`eframe`), combining a toolchain utility CLI (`rig`), a two-part verification system (`rig-verify` client + `rig-bridge` app-side server), app-type scaffolding and review checklists, and a local native visibility app (`rig-studio`).

**Who benefits:** Solo/local developers working across multi-app Rust monorepos with AI coding agents who want fast, repeatable verification, low-ceremony planning, and continuous tooling improvement from real-world usage.

---

## Now

### Local visibility app (`rig-studio`)
Build `rig-studio`, a standalone single-instance, multi-tab `rig:desktop-egui` (`egui`) app launched via `rig studio` (opening a new tab per monorepo via a peer-credential-checked Unix socket):
- Read-write over existing Markdown, `GLOSSARY-MAP.md`, `results.json`, screenshots, and `_feedback/` files (files remain the single source of truth; no separate database).
- Supports viewing roadmaps, inboxes, active/archived tickets, `rig-verify` verification reports/visual diffs, checking manual steps, accepting (`verify → done` + archive) or reopening tickets, and triaging agent feedback.
- Dogfoods `rig-bridge` (`features = ["desktop-egui"]`) and `rig-verify` visual verification itself.

---

## Next

*(Promote items from Later or new feedback as `rig-studio` progresses.)*

---

## Later

### Additional semantic stacks (as needed)
- Add new semantic stacks (`game`, `web`, …) with blessed core libs, `rig-verify` backends, `rig-bridge` adapters, review checklists, and `rig add app` templates only when actively building in those stacks.

---

## Out of scope

- External distribution (crates.io publishing, Git-tag `rig-bridge` deps, or keeping previous binary versions for rollback) — toolkit is personal/local-only for now.
- Replacing local Markdown/JSON files with a database or hosted cloud tracker.
- Auto-committing, auto-publishing, or allowing agents to accept tickets on the user's behalf.
- Building a full WYSIWYG Markdown editor inside `rig-studio` (structured controls + opening `$EDITOR` is preferred).
- Pre-building stacks (`game`, `web`) before there is an actual project using them.
- Renaming the Git repository/remote away from `ai-coding-tools` (deferred until ready).

---

## Open questions

- Exact installation location for separate global stack profile files if/when a second app-type (`game`, `web`, …) is added.

---

## Done

### Tooling updates, migration, cleanup & capture sync (`rig update` / `rig migrate` / `rig cleanup`)
- Completed in [05-update-migrate-cleanup-and-capture-sync.md](issues/archive/05-update-migrate-cleanup-and-capture-sync.md): switched `./install tools` to direct atomic plain-executable installs for `rig` and `rig-verify`, implemented `rig update`, `rig cleanup`, and state-based idempotent `rig migrate`, fixed `EguiBridge` post-present reply deferral in `rig-bridge` to eliminate 1-frame `capture` lag after `invoke` ([01-capture-lag-after-invoke.md](../_feedback/01-capture-lag-after-invoke.md)), and verified across `bash tests/check-all.sh` and live `rig-verify start --desktop` captures.

### Monorepo-aware scaffolding (`rig new` & `rig add app`)
- Completed in [04-monorepo-scaffolding-and-desktop-egui.md](issues/archive/04-monorepo-scaffolding-and-desktop-egui.md): renamed `rig-bridge`'s `desktop` feature/module to `desktop-egui` (`rig_bridge::desktop_egui`), aligned skills/docs/tests to `rig:desktop-egui` and `rig:workspace`, and implemented `rig new <repo_name>` and `rig add app --desktop-egui <app_name>` with shared `[workspace.dependencies]`, `GLOSSARY-MAP.md`, and `.scratch/` starter templates, verified end-to-end with `rig-verify start --desktop` and `bash tests/check-all.sh`.

### Lightweight monorepo workflow & `desktop` app-type
- Completed in [03-monorepo-workflow-and-desktop-app-type.md](issues/archive/03-monorepo-workflow-and-desktop-app-type.md): updated `setup`, `ticket`, `implement`, and `review` skills plus root `GLOSSARY-MAP.md` and integration tests for minimal YAML frontmatter, `issues/archive/`, `1 ticket = 1 commit`, `inbox.md`, shared-crate hygiene in `AGENTS.md`, committable `.scratch/_feedback/`, `App-type` classification with inline `desktop` guidance/checklist, and `rig-verify` / `rig doctor` alignment.

### Reorganize & rename to `rig` + bootstrap `rig` utility CLI
- Completed in [02-rig-reorg-and-cli.md](issues/02-rig-reorg-and-cli.md): unified Cargo workspace under `tools/` (`rig`, `rig-verify`, `rig-bridge`, `egui-demo`), `rig-bridge` split into zero-GUI `core` + `--features desktop`, `rig-verify` split into `core` + `desktop` backend + shared `doctor`, new `rig` CLI (`doctor`, `skills`, planned subcommand stubs), updated `./install`, docs, and full workspace/Wayland/headless regression suites.

### Reusable `devprotocol` library (`p-core` + `p-egui`)
- Completed in [01-devprotocol.md](issues/01-devprotocol.md) (`f276806`): created `tools/devprotocol` (`p-core` default with no GUI deps + feature-gated `p-egui`) and migrated [tools/devcheck/fixtures/egui-demo](../../../tools/devcheck/fixtures/egui-demo) with all `devprotocol` and `devcheck` Wayland/headless suites green. (Being renamed/evolved into `rig-bridge` in the current milestone.)
