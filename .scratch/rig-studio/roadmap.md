# Roadmap — rig-studio

## Purpose

A globally installed, single-instance native desktop workspace for exploring and interacting with `.scratch/` planning documents and verification results across one or more `rig`-compatible monorepos, keeping local files on disk as the single source of truth.

**Who benefits:** Developers working across multi-app `rig` monorepos with AI coding agents who want one organized window to browse roadmaps, inboxes, glossaries, tickets, `_feedback/`, and HTML verification reports—and run day-to-day triage and acceptance workflows—without juggling editors and file trees.

## Now

### Global single-instance multi-repo studio

- Install `rig-studio` globally to `~/.local/bin/rig-studio` through `./install tools` and `rig update` (matching `rig` and `rig-verify`).
- Launching `rig-studio` inside any `rig`-compatible monorepo (including subdirectories) resolves the repo root and opens a top-level repo tab; launching it again from another repo adds a new tab—or focuses the existing tab—in the running instance via a per-user socket.
- Inside each repo tab, organize apps discovered from `GLOSSARY-MAP.md` alongside repo-level files (`.scratch/_feedback/`, `GLOSSARY-MAP.md`), with structured views for each app's `roadmap.md`, `inbox.md`, `GLOSSARY.md`, `issues/` (surfacing `verify` tickets first, with a toggle for `issues/archive/`), and `verification/` runs.
- Render `verification/` `report.html` files directly inside `rig-studio` via an embedded webview (with a fallback button to open in the system browser).
- Support structured write actions directly on the underlying `.scratch/` files: toggle manual verification checklist items, accept (`verify` → `done` + archive) or reopen (`verify` → `ready`) tickets, quick-capture items into `inbox.md`, and triage `.scratch/_feedback/`, plus live auto-reload when files change on disk and a one-click **Open in `$EDITOR`** action.
- Remember open and recent repos so launching `rig-studio` outside a repo (or reopening it fresh) restores the last session.

**Success looks like:** Running `rig-studio` in Repo A opens one window with Repo A's apps, docs, verification reports, and interactive triage controls; running `rig-studio` in Repo B adds Repo B as a second tab in the same window; an agent editing a roadmap or ticket on disk updates the view automatically; checking off manual steps and accepting or reopening a ticket updates the ticket file and archive cleanly; closing and reopening `rig-studio` restores the session.

## Next

### Cross-repo triage and search

- Surface all tickets awaiting manual verification (`verify`) and search documents across all open repo tabs.

## Later

### `rig studio` CLI alias

- Wire `rig studio` to launch or focus `rig-studio` alongside the standalone `rig-studio` binary.

## Out of scope

- Replacing local Markdown/JSON files with a database or hosted tracker (files on disk remain the single source of truth).
- Auto-committing, auto-publishing, or allowing agents to accept tickets on the user's behalf.
- Building a full WYSIWYG Markdown editor inside `rig-studio` (structured controls + opening `$EDITOR` is preferred).

## Open questions

- **Embedded webview on Linux Wayland (`eframe`/`egui`):** Embedding a native webview (e.g., `wry`/WebKitGTK) inside an `eframe` Wayland window has known toolkit/compositor constraints on Linux (and for private Wayland verification). Implementation must validate how the embedded webview integrates cleanly on Wayland (including nested `niri` / headless `labwc`) or document any concrete compositor constraint encountered.
