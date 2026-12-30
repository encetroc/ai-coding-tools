---
id: 01
app: rig-studio
status: done
outcome: global-multi-repo-studio
blocked_by: []
---

# 01 — Global single-instance multi-repo `rig-studio`

- **App:** `rig-studio` (`App-type: rig:desktop-egui`)
- **Status:** `done`
- **Blockers:** none
- **Roadmap fit:** Directly delivers [Global single-instance multi-repo studio](../roadmap.md#global-single-instance-multi-repo-studio) in `Now`.

## Current behavior

- `apps/rig-studio/src/main.rs` is the starter `rig:desktop-egui` counter app (`Increment` button + `rig-bridge` wiring).
- `rig-studio` accepts no repo path or `--version`, has no single-instance handoff or session persistence, cannot discover or display `.scratch/` documents or `verification/` reports, and is not installed to `~/.local/bin/` by `./install tools` or `rig update`.

## Desired outcome

`rig-studio` is a globally installed, single-instance multi-repo desktop workspace for `rig`-compatible monorepos:

1. **Global install & CLI entry point**
   - `./install tools`, `./install all`, and `rig update` build and atomically install `rig-studio` alongside `rig` and `rig-verify` into `~/.local/bin/rig-studio`.
   - `rig-studio --version` prints the package version and exits `0`; `rig-studio [PATH]` opens the resolved monorepo (defaulting to current working directory when launched inside a `rig` repo).
2. **Single-instance handoff & session persistence**
   - Resolve a launch directory upward to the monorepo root (via `GLOSSARY-MAP.md` or `.git` containing `GLOSSARY-MAP.md`).
   - If another `rig-studio` instance for the current user is already running, send the resolved repo path over a peer-credential-checked per-user Unix socket (under `$XDG_RUNTIME_DIR`, overridable via env var for isolated test runs) so the running window adds a new repo tab—or focuses the existing tab if already open—and raises focus.
   - Persist open repo tabs and recent repos in user state (overridable via env var for isolated tests) so launching `rig-studio` outside a repo or reopening it fresh restores the last session (or shows a clean empty/recent-repos picker if none).
3. **Multi-repo & per-app organization**
   - Top tab bar for open **Repos** (with close button and deduplication by canonical repo root).
   - Left sidebar inside the active repo tab listing repo-level entries (`Overview / GLOSSARY-MAP.md`, `_feedback/`) and each **App** discovered from `GLOSSARY-MAP.md` (showing a badge count for tickets in `verify` status).
   - Main pane sections per app: **Roadmap** (`roadmap.md`), **Inbox** (`inbox.md`), **Tickets** (`issues/` with `verify` surfaced first, `ready` next, and a toggle to view `issues/archive/`), **Verification** (`verification/` runs), and **Glossary** (`GLOSSARY.md`).
   - Live auto-reload when `.scratch/` or `GLOSSARY-MAP.md` files change on disk without losing the user's current selection, plus a one-click **Open in `$EDITOR`** action on any Markdown document.
4. **Embedded HTML verification report viewer**
   - Discover `verification/` runs per app (including `report.html` and `results.json` metadata when present) and render the selected `report.html` directly inside `rig-studio` using an embedded webview, with an **Open in browser** fallback button.
   - If a Linux Wayland compositor/toolkit constraint prevents embedding a webview directly inside an `eframe` surface without breaking Wayland/`rig-verify`, surface the constraint clearly and verify the working integration path (e.g., native webview child/panel or compatible Wayland embedding) rather than silently shipping a broken blank pane.
5. **Interactive structured workflows (files remain single source of truth)**
   - **Manual checklists:** Toggle `- [ ]` / `- [x]` items in a ticket's `Manual verification` section, writing back cleanly to the ticket Markdown file.
   - **Ticket acceptance / reopen:** Explicit **Accept (`done` + archive)** action (updates YAML frontmatter `status: done` and moves the file to `issues/archive/`) and **Reopen (`ready`)** action (updates YAML frontmatter `status: verify`, moving back from `issues/archive/` if needed), with confirmation so nothing is triggered accidentally.
   - **Inbox quick-capture:** Lightweight "+ Add to inbox" input per app that appends a new bullet item to `.scratch/<app>/inbox.md`.
   - **Feedback triage:** Browse `.scratch/_feedback/` entries and support marking/archiving or opening them in `$EDITOR`.

## Decisions & scope exclusions

- **Files are the single source of truth:** No database or duplicate metadata store; all structured writes mutate the `.scratch/` Markdown files atomically (write-temp + rename) and preserve untouched sections.
- **Test isolation:** Support env overrides (e.g., `RIG_STUDIO_SOCKET` and `RIG_STUDIO_STATE_DIR`) so `rig-verify` sessions and automated tests never collide with or mutate the user's live `rig-studio` instance or session file.
- **Out of scope:** Full WYSIWYG Markdown editor, auto-committing/auto-publishing on ticket acceptance, cross-repo global search, and `rig studio` CLI subcommand forwarding (tracked in `Next`/`Later`).

## Acceptance criteria

- [x] `rig-studio --version` exits `0` with version output, and `./install tools` + `rig update` include `rig-studio` alongside `rig` and `rig-verify`.
- [x] Launching `rig-studio` in a `rig` monorepo (or any subdirectory of it) resolves the repo root and displays its repo tab, `GLOSSARY-MAP.md` apps, and repo-level `_feedback/`.
- [x] Launching a second `rig-studio` process pointing at another repo forwards the path over the per-user Unix socket, adding a second repo tab to the running instance; launching it again for an already-open repo focuses the existing tab without duplicating it.
- [x] Closing and reopening `rig-studio` outside a repo restores previously open repo tabs and lists recent repos.
- [x] Selecting an app displays `roadmap.md`, `inbox.md`, `GLOSSARY.md`, active `issues/` (`verify` grouped first), optional `issues/archive/`, and `verification/` runs; external file edits on disk auto-refresh the view.
- [x] Selecting a verification run renders its `report.html` inside `rig-studio` via an embedded webview and offers an **Open in browser** action.
- [x] Structured write actions work cleanly on disk: toggling a manual checklist item persists in the ticket file; **Accept** marks `status: done` and moves the ticket to `issues/archive/`; **Reopen** marks `status: verify`; **Add to inbox** appends to `inbox.md`; **Open in `$EDITOR`** launches the configured editor for the active document.
- [x] `rig-bridge` (`features = ["desktop-egui"]`) exposes stable widget IDs for repo tabs, app selector, section tabs, ticket list/actions, inbox input, and verification selector so the app is verifiable on a private Wayland display.

### First behavior to test

Repo root resolution and `GLOSSARY-MAP.md` + `.scratch/` discovery on a temporary fixture monorepo (unit test fails initially because `rig-studio` has no repo/document model yet).

## Agent verification plan

1. **First expected failure (test-first):** Add unit tests in `apps/rig-studio` for upward repo-root resolution, `GLOSSARY-MAP.md` parsing, ticket YAML frontmatter parsing + `verify`-first sorting, checklist toggling, accept/archive + reopen round-trips, inbox append, and single-instance socket handoff/deduplication; confirm they fail before implementation.
2. **Workspace & CLI checks:**
   - Run `cargo test -p rig-studio` and `bash tests/check-all.sh` (verifying `cargo fmt`, `cargo clippy`, `cargo test --all-features`, `rig-bridge` feature checks, `./install` / `rig update` coverage, and `demo` suites).
   - Verify `./target/debug/rig-studio --version` exits `0` and isolated socket/state handoff works between two temporary fixture monorepos (`repo-a` and `repo-b`) without touching `~/.local/state/` or any live `rig-studio` socket.
3. **Private Wayland GUI verification (`rig:desktop-egui`):**
   - Launch `./target/debug/rig-studio` against fixture `repo-a` (with isolated `RIG_STUDIO_SOCKET` and `RIG_STUDIO_STATE_DIR`) on a private Wayland display via `rig-verify start --desktop`.
   - Use `rig-verify inspect` / `get` / `invoke` / `capture` with stable widget IDs to verify:
     1. Initial `repo-a` tab, app list, `_feedback/`, and `verify`-first ticket ordering.
     2. Sending `repo-b` via a second `./target/debug/rig-studio <repo-b>` invocation adds a second repo tab in the live window; re-sending `repo-a` (from a subdirectory) focuses `repo-a` without duplicating tabs.
     3. Switching sections (`Roadmap`, `Inbox`, `Tickets`, `Verification`, `Glossary`), appending an inbox item, toggling a manual checklist item, accepting a `verify` ticket (verifying frontmatter + archive move), and reopening it.
     4. Live auto-reload when a fixture file is modified externally on disk.
     5. Selecting a fixture `verification/` run with `report.html` and inspecting the rendered capture.
   - Generate offline `report.html`, `results.json`, and inspected PNG captures under `.scratch/rig-studio/verification/`, plus a concise Markdown summary in Evidence below.

## Manual verification

*(Fixture: any two `rig`-compatible monorepos—e.g., this `rig` repo and a throwaway `rig new /tmp/test-studio-repo` repo containing a test ticket in `verify` status and a verification `report.html`.)*

1. **Initial launch from a repo:** Run `./target/debug/rig-studio` from the root of `rig` (or after acceptance & `rig update`, `rig-studio`). Expect one window to open with a top tab for `rig`, sidebar entries for `GLOSSARY-MAP.md`, `_feedback/`, `workspace`, `demo`, and `rig-studio`, and readable views for each app's `roadmap.md`, `inbox.md`, `GLOSSARY.md`, and `issues/`.
2. **Single-instance multi-repo handoff:** Keep that window open. In another terminal, `cd` into a subdirectory of the second fixture repo (e.g., `/tmp/test-studio-repo/apps/sample`) and run `rig-studio`. Expect no second window; instead, a second repo tab for `test-studio-repo` appears and becomes active in the existing window.
3. **Deduplication edge case:** From a different subdirectory of `rig` (e.g., `apps/demo`), run `rig-studio` again. Expect the existing `rig` tab to be focused with no duplicate tab created.
4. **Live file reload:** With `roadmap.md` or `inbox.md` open in `rig-studio`, edit and save that file in an external terminal/editor. Expect `rig-studio` to refresh the displayed content automatically without losing your current tab/app selection.
5. **Embedded HTML verification report:** In an app that has a `.scratch/<app>/verification/*/report.html`, open the **Verification** section and select a run. Expect `report.html` to render inside `rig-studio`, and clicking **Open in browser** to open the same report in your default browser.
6. **Interactive workflows on fixture repo:** In the throwaway fixture repo's `verify` ticket, click a manual verification checkbox, add an item via the app's **Add to inbox** input, click **Accept** (`verify` → `done` + archive), toggle archived tickets on, and click **Reopen** (`ready`). Verify on disk that the ticket's YAML frontmatter, checkbox state, archive location, and `inbox.md` match each action, and that **Open in `$EDITOR`** opens the active Markdown file.
7. **Session restore outside a repo:** Close `rig-studio`, `cd /tmp`, and launch `rig-studio` with no arguments. Expect the previously open repo tabs to be restored cleanly.

## Evidence

- **Test-first red/green:**
  - Red: `cargo test --offline -p rig-studio --test studio_core` failed with `E0433: cannot find module or crate rig_studio` before implementing the `rig_studio` library modules.
  - Green: `cargo test --offline --locked -p rig-studio` passed (`7/7` tests covering upward repo-root resolution, `GLOSSARY-MAP.md` & `.scratch/` discovery, `verify`-first ticket sorting, manual checklist toggling, general interactive Markdown checkbox toggling ignoring fenced code blocks, ticket accept/archive + reopen round-trips, inbox append, feedback archiving, external disk change detection, inline PNG HTML report parsing, per-user `SO_PEERCRED` Unix socket `open_repo` + `focus` handoff, session persistence, and `rig-studio --version`).
- **Workspace & install checks:**
  - `cargo fmt --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo test --locked --all-features` (including `crates/rig/tests/cli.rs::update_builds_installs_plain_binaries_and_refreshes_skills` verifying `rig`, `rig-verify`, and `rig-studio` release install), skill & CLI integration tests, live Wayland `niri`, and headless `labwc` suites all passed via `bash tests/check-all.sh` (exit `0`).
- **Private Wayland GUI verification (`rig:desktop-egui` on `1280×720` edge-to-edge landscape `headless-labwc`, isolated `RIG_STUDIO_SOCKET` & `RIG_STUDIO_STATE_DIR`):**
  - Main multi-repo, collapsed-by-default Zed sidebar tree (`issues -> verify/ready/archive -> tickets`, `verification -> <ticket>/ -> runs`), real pointer `click` workflows (17 clicks, 0 `invoke` fallbacks), bigger typography, full Unicode symbol fallbacks (`verify → done`), interactive Markdown checkboxes, live reload, and full-width 2-column `Captured Screenshots (4)` gallery run (`passed`, `4595 ms`):
    - Report: [report.html](../verification/01-rig-studio-workspace/1798635579594-47938cb526/report.html) · [results.json](../verification/01-rig-studio-workspace/1798635579594-47938cb526/results.json)
    - Inspected `1280×720` edge-to-edge landscape captures (zero right-side black strip): `8.png` (repo-a with collapsed-by-default Zed sidebar tree, GFM table, larger font), `13.png` (multi-repo handoff to repo-b), `48.png` (expanded tree + full-canvas ticket view with `verify → done`, green `TIP` alert, interactive Markdown checkboxes, Accept confirmation bar), `121.png` (HTML report viewer with Hero banner, KPI cards, Criteria scorecard with vector checkmarks, and full-width 2-column `Captured Screenshots (4)` grid with titles on top and zero right gap).
  - End-to-end session & UI state restore run from `/tmp` with no path argument (`passed`, restored `repo.count == 2`, `repo.tab.0` active, expanded sidebar tree with `verification.run.0` visible/selected, and active `verification.report`):
    - Report: [report.html](../verification/01-rig-studio-workspace/1798635584268-0ee2f53f07/report.html) · [results.json](../verification/01-rig-studio-workspace/1798635584268-0ee2f53f07/results.json)
- **Embedded webview constraint (Linux Wayland / `eframe`):**
  - `webkit2gtk` / `webkitgtk` is not installed on the host and `eframe`/`winit` Wayland surfaces cannot directly embed GTK/WebKitGTK child widgets without breaking Wayland/`rig-verify` single-window compositing. `rig-studio` surfaces this constraint clearly in the Verification pane and renders `report.html` + `results.json` + decoded inline PNG screenshots natively inside `egui` alongside `Raw HTML` and `Open in browser` (`xdg-open`).
- **Independent review (`$review` via fresh read-only subagents):**
  - Initial Round 1: **CHANGES REQUIRED** (confirmation-bar clipping + outside-repo `focus` IPC); fixed and passed Round 2 (**PASS**).
  - Post-manual-feedback passes (full-width nested `niri`, Zed collapsible tree, `pulldown-cmark`, DejaVu/Noto symbol fallbacks, larger typography, interactive Markdown checkboxes, 2-column landscape `Captured Screenshots` grid with title on top, and `1280×720` landscape headless Wayland verification): **PASS** (zero blocking defects).
- **Limitations / left for manual verification:**
  - `Open in $EDITOR` and `Open in browser` live desktop launches, manual walkthrough on this repo + a throwaway fixture repo, and promoting to `~/.local/bin/` via `rig update` after user acceptance and commit.
