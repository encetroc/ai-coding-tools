# Roadmap — ai-coding-tools

## Purpose

A lightweight, local-first AI coding and verification toolkit for Rust monorepos (starting with Wayland + `egui`), combining stack-agnostic verification (`devcheck` + `devprotocol`), stack-specific scaffolding and review profiles, and a local native visibility app (`devexplorer`).

**Who benefits:** Solo/local developers working across multi-app Rust monorepos with AI coding agents who want fast, repeatable verification, low-ceremony planning, and continuous tooling improvement from real-world usage.

---

## Now

### Reusable `devprotocol` library (`p-core` + `p-egui`)
Extract the `devcheck` semantic protocol 1 transport, authentication, and `egui` integration boilerplate out of ad-hoc app code into a clean, reusable Rust crate (`devprotocol`) with a stack-agnostic `p-core` module and an optional `p-egui` adapter module.

**How we will recognize success:**
- `devprotocol` builds cleanly with `p-core` alone (no GUI dependencies) and with `p-egui` enabled.
- [tools/devcheck/fixtures/egui-demo](../../../tools/devcheck/fixtures/egui-demo) and [tools/devcheck/examples/counter.rs](../../../tools/devcheck/examples/counter.rs) can use `devprotocol` without duplicating Unix socket, token auth, JSON framing, or `egui` bounds/revision tracking boilerplate, and existing `devcheck` tests remain green.

---

## Next

### Lightweight monorepo workflow & global `wayland-egui` stack profile
Update the planning and verification skills (`setup`, `ticket`, `implement`, `review`) to support:
- Minimal YAML ticket frontmatter (`id`, `app`, `status`, `outcome`, `blocked_by`).
- Active `issues/` vs. `issues/archive/` (accepted `done` tickets ignored by agents by default) and `1 ticket = 1 commit` closeout rhythm.
- Lightweight `inbox.md` per app for quick bug/idea capture before promoting to tickets.
- One shared crate per monorepo organized into domain modules by agents, guided by minimal library hygiene rules in `AGENTS.md` (no separate planning tracker or manual consumer lists).
- `.scratch/_feedback/` inbox so agents log real gaps in `devcheck`, `devprotocol`, scaffolding, or skills.
- Global `wayland-egui` stack profile (verification rules + stack-specific review checklist) referenced via a `stack` column in `GLOSSARY-MAP.md`.

### Monorepo-aware app scaffolding (`devcheck new`)
Add `devcheck new egui <app_name>` (and global stack templates) to scaffold a new `wayland-egui` app inside an existing Rust monorepo:
- Adds the crate to workspace `Cargo.toml` `members` and shares `devprotocol` via `[workspace.dependencies]` (no duplication across multiple `egui` apps).
- Wires `devprotocol` (`p-egui`) and a minimal stub for app-specific custom capabilities.
- Registers the app in `GLOSSARY-MAP.md` with its stack and initializes `.scratch/<app>/`.

### Local visibility app (`devexplorer`)
Build `devexplorer`, a standalone single-instance, multi-tab `egui` desktop app launched via `devcheck explore` (opening a new tab per monorepo via a peer-credential-checked Unix socket):
- Read-write over existing Markdown, `GLOSSARY-MAP.md`, `results.json`, screenshots, and `_feedback/` files (files remain the single source of truth; no separate database).
- Supports viewing roadmaps, inboxes, active/archived tickets, `devcheck` verification reports/visual diffs, checking manual steps, accepting (`verify → done` + archive) or reopening tickets, and triaging agent feedback.
- Dogfoods `devprotocol` (`p-egui`) and `devcheck` visual verification itself.

---

## Later

### Tooling updates and migrations
- Smooth update path for `devcheck`, `devexplorer`, global skills, and stack profiles.
- Backwards-compatible evidence/protocol handling and lightweight migration guidance when `AGENTS.md`, frontmatter, or protocol versions evolve.

### Additional stacks (as needed)
- Add new `devprotocol` adapters, verification backends, review checklists, and scaffold templates (e.g. games, web apps) only when actively building in those stacks.

---

## Out of scope

- Replacing local Markdown/JSON files with a database or hosted cloud tracker.
- Auto-committing, auto-publishing, or allowing agents to accept tickets on the user's behalf.
- Building a full WYSIWYG Markdown editor inside `devexplorer` (structured controls + opening `$EDITOR` is preferred).
- Pre-building stacks (games, web apps) before there is an actual project using them.

---

## Open questions

- How `devprotocol` should be consumed from external monorepos (local path, Git dependency with tags, or crates.io) when `devcheck new egui <app>` adds it to `[workspace.dependencies]`.
- Exact installation location for global stack profiles so both `./install skills -g` and `./install skills -f PROJECT` behave cleanly.
