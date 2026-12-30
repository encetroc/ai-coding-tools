# Roadmap — rig (`ai-coding-tools`)

> Repo name stays `ai-coding-tools` for now; the toolkit and binaries are named `rig`.

## Purpose

A lightweight, local-first AI coding and verification toolkit for Rust monorepos (starting with the `rig:desktop-egui` stack: Wayland + `egui`/`eframe`), combining a toolchain utility CLI (`rig`), a two-part verification system (`rig-verify` client + `rig-bridge` app-side server), app-type scaffolding and review checklists, and a local native visibility app (`rig-studio`).

**Who benefits:** Solo/local developers working across multi-app Rust monorepos with AI coding agents who want fast, repeatable verification, low-ceremony planning, and continuous tooling improvement from real-world usage.

---

## Now

### Monorepo-aware scaffolding (`rig new` & `rig add app`)
Align the `egui` stack naming to `desktop-egui` / `rig:desktop-egui` and add two-step monorepo scaffolding to `rig`:
- **Naming alignment:** Rename `rig-bridge`'s `desktop` feature/module to `desktop-egui` (`rig_bridge::desktop_egui`) and update skill/test references from `rig:desktop` to `rig:desktop-egui` (keeping `rig-verify`'s `--desktop` flag as the toolkit-agnostic Wayland backend).
- **`rig new <repo_name>`:** Bootstraps an empty Rust monorepo with root workspace `Cargo.toml` (`members = []`, `[workspace.dependencies]`), `.gitignore` (ignoring `/.scratch/*/verification/` and `/target`), `AGENTS.md`, `GLOSSARY-MAP.md` (pre-seeded with the `workspace` row, `App-type: rig:workspace`), `apps/`, `.scratch/_feedback/`, and `.scratch/workspace/` with starter templates (`roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, `issues/archive/`) for repo-wide work (cross-app refactors, retiring shared code, global features).
- **`rig add app --desktop-egui <app_name>`:** Scaffolds a new `desktop-egui` app under `apps/<app_name>/` inside an existing monorepo:
  - Adds `"apps/<app_name>"` to workspace `Cargo.toml` `members` and shares local-path `rig-bridge` (plus `eframe` / `serde_json`) via `[workspace.dependencies]` (no duplication across multiple apps).
  - Wires `rig-bridge` (`features = ["desktop-egui"]`) and a minimal stub for app-specific custom capabilities.
  - Registers the app in `GLOSSARY-MAP.md` with `App-type: rig:desktop-egui` and initializes `.scratch/<app_name>/` with starter templates (`roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, `issues/archive/`).

---

## Next

### Local visibility app (`rig-studio`)
Build `rig-studio`, a standalone single-instance, multi-tab `desktop` (`egui`) app launched via `rig studio` (opening a new tab per monorepo via a peer-credential-checked Unix socket):
- Read-write over existing Markdown, `GLOSSARY-MAP.md`, `results.json`, screenshots, and `_feedback/` files (files remain the single source of truth; no separate database).
- Supports viewing roadmaps, inboxes, active/archived tickets, `rig-verify` verification reports/visual diffs, checking manual steps, accepting (`verify → done` + archive) or reopening tickets, and triaging agent feedback.
- Dogfoods `rig-bridge` (`desktop`) and `rig-verify` visual verification itself.

---

## Later

### Tooling updates and migrations (`rig update` / `rig migrate`)
- Smooth update path for `rig`, `rig-verify`, `rig-studio`, global skills, and stack profiles.
- Backwards-compatible evidence/protocol handling and lightweight migration guidance when `AGENTS.md`, frontmatter, or protocol versions evolve.

### Additional semantic stacks (as needed)
- Add new semantic stacks (`game`, `web`, …) with blessed core libs, `rig-verify` backends, `rig-bridge` adapters, review checklists, and `rig new <stack>` templates only when actively building in those stacks.

---

## Out of scope

- Replacing local Markdown/JSON files with a database or hosted cloud tracker.
- Auto-committing, auto-publishing, or allowing agents to accept tickets on the user's behalf.
- Building a full WYSIWYG Markdown editor inside `rig-studio` (structured controls + opening `$EDITOR` is preferred).
- Pre-building stacks (`game`, `web`) before there is an actual project using them.
- Renaming the Git repository/remote away from `ai-coding-tools` (deferred until ready).

---

## Open questions

- Future distribution of `rig-bridge` for external monorepos beyond local path (Git dependency with tags vs. crates.io) when moving off local checkout paths.
- Exact installation location for separate global stack profile files if/when a second app-type (`game`, `web`, …) is added.

---

## Done

### Lightweight monorepo workflow & `desktop` app-type
- Completed in [03-monorepo-workflow-and-desktop-app-type.md](issues/archive/03-monorepo-workflow-and-desktop-app-type.md): updated `setup`, `ticket`, `implement`, and `review` skills plus root `GLOSSARY-MAP.md` and integration tests for minimal YAML frontmatter, `issues/archive/`, `1 ticket = 1 commit`, `inbox.md`, shared-crate hygiene in `AGENTS.md`, committable `.scratch/_feedback/`, `App-type` classification with inline `desktop` guidance/checklist, and `rig-verify` / `rig doctor` alignment.

### Reorganize & rename to `rig` + bootstrap `rig` utility CLI
- Completed in [02-rig-reorg-and-cli.md](issues/02-rig-reorg-and-cli.md): unified Cargo workspace under `tools/` (`rig`, `rig-verify`, `rig-bridge`, `egui-demo`), `rig-bridge` split into zero-GUI `core` + `--features desktop`, `rig-verify` split into `core` + `desktop` backend + shared `doctor`, new `rig` CLI (`doctor`, `skills`, planned subcommand stubs), updated `./install`, docs, and full workspace/Wayland/headless regression suites.

### Reusable `devprotocol` library (`p-core` + `p-egui`)
- Completed in [01-devprotocol.md](issues/01-devprotocol.md) (`f276806`): created `tools/devprotocol` (`p-core` default with no GUI deps + feature-gated `p-egui`) and migrated [tools/devcheck/fixtures/egui-demo](../../../tools/devcheck/fixtures/egui-demo) with all `devprotocol` and `devcheck` Wayland/headless suites green. (Being renamed/evolved into `rig-bridge` in the current milestone.)
