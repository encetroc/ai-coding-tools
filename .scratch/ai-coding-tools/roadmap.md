# Roadmap — rig (`ai-coding-tools`)

> Repo name stays `ai-coding-tools` for now; the toolkit and binaries are named `rig`.

## Purpose

A lightweight, local-first AI coding and verification toolkit for Rust monorepos (starting with the `desktop` stack: Wayland + `egui`/`eframe`), combining a toolchain utility CLI (`rig`), a two-part verification system (`rig-verify` client + `rig-bridge` app-side server), stack-specific scaffolding and review profiles, and a local native visibility app (`rig-studio`).

**Who benefits:** Solo/local developers working across multi-app Rust monorepos with AI coding agents who want fast, repeatable verification, low-ceremony planning, and continuous tooling improvement from real-world usage.

---

## Now

### Lightweight monorepo workflow & global `desktop` stack profile
Update the planning and verification skills (`setup`, `ticket`, `implement`, `review`) to support:
- Minimal YAML ticket frontmatter (`id`, `app`, `status`, `outcome`, `blocked_by`).
- Active `issues/` vs. `issues/archive/` (accepted `done` tickets ignored by agents by default) and `1 ticket = 1 commit` closeout rhythm.
- Lightweight `inbox.md` per app for quick bug/idea capture before promoting to tickets.
- One shared crate per monorepo organized into domain modules by agents, guided by minimal library hygiene rules in `AGENTS.md` (no separate planning tracker or manual consumer lists).
- `.scratch/_feedback/` inbox so agents log real gaps in `rig`, `rig-verify`, `rig-bridge`, scaffolding, or skills.
- Global `desktop` stack profile (blessed libs: Rust + Wayland + `egui`/`eframe`, verification rules, and stack-specific review checklist) referenced via a `stack` column in `GLOSSARY-MAP.md`.

---

## Next

### Monorepo-aware app scaffolding (`rig new`)
Add `rig new desktop <app_name>` (and global semantic stack templates) to scaffold a new `desktop` app inside an existing Rust monorepo:
- Adds the crate to workspace `Cargo.toml` `members` and shares `rig-bridge` via `[workspace.dependencies]` (no duplication across multiple `desktop` apps).
- Wires `rig-bridge` (`features = ["desktop"]`) and a minimal stub for app-specific custom capabilities.
- Registers the app in `GLOSSARY-MAP.md` with `stack: desktop` and initializes `.scratch/<app>/`.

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

- How `rig-bridge` should be consumed from external monorepos (local path, Git dependency with tags, or crates.io) when `rig new desktop <app>` adds it to `[workspace.dependencies]`.
- Exact installation location for global stack profiles so both global and per-project skill installs behave cleanly.

---

## Done

### Reorganize & rename to `rig` + bootstrap `rig` utility CLI
- Completed in [02-rig-reorg-and-cli.md](issues/02-rig-reorg-and-cli.md): unified Cargo workspace under `tools/` (`rig`, `rig-verify`, `rig-bridge`, `egui-demo`), `rig-bridge` split into zero-GUI `core` + `--features desktop`, `rig-verify` split into `core` + `desktop` backend + shared `doctor`, new `rig` CLI (`doctor`, `skills`, planned subcommand stubs), updated `./install`, docs, and full workspace/Wayland/headless regression suites.

### Reusable `devprotocol` library (`p-core` + `p-egui`)
- Completed in [01-devprotocol.md](issues/01-devprotocol.md) (`f276806`): created `tools/devprotocol` (`p-core` default with no GUI deps + feature-gated `p-egui`) and migrated [tools/devcheck/fixtures/egui-demo](../../../tools/devcheck/fixtures/egui-demo) with all `devprotocol` and `devcheck` Wayland/headless suites green. (Being renamed/evolved into `rig-bridge` in the current milestone.)
