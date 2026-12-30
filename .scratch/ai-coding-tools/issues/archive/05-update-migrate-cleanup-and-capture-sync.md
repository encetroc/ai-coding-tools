---
id: 05
app: ai-coding-tools
status: done
outcome: update-migrate-cleanup-and-capture-sync
blocked_by: []
---

# 05 — `rig update` / `rig migrate` / `rig cleanup` & `rig-verify capture` post-present sync

- **App:** `ai-coding-tools` (`rig`)
- **Status:** `done`
- **Blockers:** none
- **Roadmap link:** [Tooling updates, migration, cleanup & capture sync](../../roadmap.md#tooling-updates-migration-cleanup--capture-sync-rig-update--rig-migrate--rig-cleanup) — delivers the **Now** milestone for local-only direct updates, state-based repo migration, legacy artifact cleanup, and fixing the post-`invoke` screenshot lag from [01-capture-lag-after-invoke.md](../../../_feedback/01-capture-lag-after-invoke.md).

## Current behavior

- `rig update` and `rig migrate` print "not yet implemented" stubs and exit with code `2`; `rig cleanup` does not exist.
- `./install tools` builds `rig` directly into `~/.local/bin/rig`, but installs `rig-verify` through `tools/rig-verify/scripts/release` + `scripts/install`, which leaves hashed `rig-verify-1.0.0-<sha256>` binaries and a `rig-verify.previous` symlink in `~/.local/bin` on every install. Legacy `devcheck*` binaries/symlinks and `~/.local/state/ai-coding-tools/backup.*` skill backup directories also accumulate with no cleanup command.
- In `tools/rig-bridge/src/desktop_egui.rs`, `EguiBridge::finish_frame` sends `pending_replies` and publishes `snapshot_shared` while still inside `eframe::App::update` — before `eframe` paints, swaps buffers, and commits the new Wayland frame. As logged in [01-capture-lag-after-invoke.md](../../../_feedback/01-capture-lag-after-invoke.md), a `rig-verify capture` immediately after `invoke` (or `set`/`text`/`select`) can capture the previous frame instead of the updated UI.

## Desired outcome

1. **Direct atomic local installs (no retained previous binary versions):**
   - Update `./install` (`tools` / `all`) so both `rig` and `rig-verify` are built from `tools/` and atomically installed directly as plain executables (`~/.local/bin/rig` and `~/.local/bin/rig-verify`, replacing any existing symlink) without creating `rig-verify-<ver>-<sha256>` copies or `rig-verify.previous` symlinks.
2. **`rig update [--source DIR]`:**
   - Resolves the `ai-coding-tools` checkout from `--source DIR` or `~/.local/state/ai-coding-tools/source` (failing clearly if missing or invalid).
   - Rebuilds and atomically installs `rig` and `rig-verify` into `~/.local/bin` (and updates `~/.local/state/ai-coding-tools/source`).
   - Refreshes global skills in `~/.agents/skills` (adding new skills, keeping valid symlinks, removing dangling symlinks that pointed into the checkout) and prints a concise version/status summary.
3. **`rig cleanup [--dry-run] [--bin-dir DIR] [--state-dir DIR] [--source DIR]`:**
   - Removes all previous/legacy installed artifacts without keeping rollback versions:
     - Legacy `devcheck`, `devcheck.previous`, `devcheck-*` in `~/.local/bin` (and `~/.local/state/devcheck` if present).
     - Old versioned `rig-verify-*` binaries and `rig-verify.previous` in `~/.local/bin` (if `~/.local/bin/rig-verify` is a symlink pointing to a versioned `rig-verify-*` file, materialize it as a plain executable before removing the versioned target so `rig-verify` stays working).
     - Old skill backup directories `~/.local/state/ai-coding-tools/backup.*`.
     - Stale `tools/rig-verify/dist/` release artifacts inside the checkout when `--source` or saved source is available.
   - Supports `--dry-run` to list what would be removed without deleting anything, and is idempotent when nothing remains to clean.
4. **`rig migrate [PROJECT_DIR] [--apply]`:**
   - State-based, idempotent repo migration checker (defaults to current working directory and read-only check mode unless `--apply` is passed).
   - Detects and reports outdated conventions in a target repo:
     - Legacy `devcheck` / `devprotocol` references in `Cargo.toml` or `AGENTS.md`.
     - Outdated `rig-bridge` feature name `features = ["desktop"]` (should be `features = ["desktop-egui"]`) and `rig_bridge::desktop::` imports (should be `rig_bridge::desktop_egui::`).
     - Outdated `App-type: rig:desktop` rows in `GLOSSARY-MAP.md` (should be `rig:desktop-egui`).
     - Missing standard scaffolding pieces in an existing `rig` monorepo (e.g., `.scratch/_feedback/` or `.scratch/<app>/issues/archive/`).
   - With `--apply`, performs safe mechanical updates (e.g., creating missing `.scratch/_feedback/` or `issues/archive/` directories, updating `rig:desktop` → `rig:desktop-egui` in `GLOSSARY-MAP.md`, and updating `features = ["desktop"]` → `features = ["desktop-egui"]` / `rig_bridge::desktop::` → `rig_bridge::desktop_egui::` in Rust/TOML files), while clearly reporting any items requiring manual review (such as free-form prose in `AGENTS.md`). Re-running after `--apply` reports clean / no mechanical drift.
5. **Fix `rig-verify capture` post-mutation frame lag in `rig-bridge`:**
   - Update `EguiBridge` in `tools/rig-bridge/src/desktop_egui.rs` so mutating protocol replies (`invoke`, `set`, `text`, `select`, custom) are flushed only after the mutated frame has been painted and presented (e.g., staged in `finish_frame` with `ctx.request_repaint()` and flushed at the start of the next `begin_frame`).
   - Ensure unit tests in `tools/rig-bridge` cover the post-present reply timing and live `rig-verify start --desktop` verification confirms that `capture` immediately after `invoke` renders the updated UI state (not the prior frame).
   - Close out or note resolution on `.scratch/_feedback/01-capture-lag-after-invoke.md` once verified.
6. **CLI help & docs:**
   - Update `rig --help` (and subcommand `--help` for `update`, `migrate`, `cleanup`) and `README.md` to reflect the implemented commands and direct local install model.

## Decisions & scope exclusions

- **Personal/local-only distribution:** No crates.io publishing, Git-tag dependencies, or signed remote release rollback is needed. Previous binary versions are not retained; Git history in `ai-coding-tools` serves as rollback if ever needed.
- **No version tracking file for `rig migrate`:** Migrations are strictly state-based and idempotent so they work from any past commit or partial setup without a stored schema version.
- **Existing `rig-verify` release/bootstrap tests:** Keep `tests/check-all.sh` passing; if `tools/rig-verify/scripts/install` and `tests/bootstrap.sh` remain as self-contained tests of `rig-verify` packaging, `./install` and `rig update` should simply bypass them and install `rig-verify` directly like `rig`.
- **Out of scope:** `rig-studio` (separate ticket), auto-committing migrated repos, remote/GitHub updates, and non-`egui` app types.

## Acceptance criteria

- [x] `./install tools` and `rig update` build and atomically install `~/.local/bin/rig` and `~/.local/bin/rig-verify` as plain executables (no `rig-verify-*` hashed files or `.previous` symlinks created), and `rig update` refreshes `~/.agents/skills` symlinks from the checkout.
- [x] `rig cleanup --dry-run` reports all legacy `devcheck*`, `rig-verify-*`, `rig-verify.previous`, `backup.*`, and `dist/` artifacts without deleting them; `rig cleanup` deletes them cleanly, preserves a working plain-file `rig-verify` binary even if it was previously a symlink to a versioned file, and is a no-op on a second run.
- [x] `rig migrate` in check mode reports legacy `devcheck`/`devprotocol` references, `features = ["desktop"]`, `rig_bridge::desktop::`, `rig:desktop` in `GLOSSARY-MAP.md`, and missing `.scratch/_feedback/` or `issues/archive/` directories without modifying files; `rig migrate --apply` applies safe mechanical fixes idempotently and reports any remaining manual items.
- [x] `EguiBridge` defers mutating protocol replies until after the mutated frame has been presented (next `begin_frame`), eliminating the 1-frame capture lag after `invoke` without arbitrary sleeps or protocol changes.
- [x] Live `rig-verify start --desktop` verification on `egui-demo` (or a scaffolded `desktop-egui` app) running `invoke` immediately followed by `capture` produces a screenshot showing the post-`invoke` UI state (confirmed by inspecting the captured PNG).
- [x] `bash tests/check-all.sh` passes cleanly across all workspace crates, skill integration tests, and Wayland/headless suites.

**First behavior to test:** Unit/integration tests in `tools/rig/tests/cli.rs` verifying `rig cleanup --dry-run` and `rig cleanup` against a temporary fake `bin`/`state` directory containing `devcheck`, `devcheck-1.0.0-abc`, `rig-verify` (symlink → `rig-verify-1.0.0-deadbeef`), `rig-verify.previous`, and `backup.1234`, plus a unit test in `tools/rig-bridge` asserting that an `invoke` reply is not delivered until the post-mutation `begin_frame` runs.

## Agent verification plan

- **First expected failure:** New tests in `tools/rig/tests/cli.rs` fail because `rig cleanup` returns `unknown command` and `rig migrate` / `rig update` exit `2` ("not yet implemented"); new `rig-bridge` unit test fails because `EguiBridge::finish_frame` currently replies synchronously before the next `begin_frame`.
- **Unit, workspace, and CLI integration checks (no display required):**
  - `cargo fmt --check --manifest-path tools/Cargo.toml`
  - `cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets --all-features -- -D warnings`
  - `cargo test --locked --manifest-path tools/Cargo.toml --all-features` (covering `rig update`, `rig cleanup` including `--dry-run` and symlink materialization, `rig migrate` check + `--apply` idempotency, and `rig-bridge` post-present reply deferral).
  - Verify `./install tools` (against a temporary `HOME` or test harness) installs plain `rig` and `rig-verify` executables without creating `rig-verify-*` or `.previous` files.
- **Real-target verification (private Wayland display with `rig-verify`):**
  - Run `rig-verify start --desktop` against `egui-demo` (and/or a freshly scaffolded `desktop-egui` app), execute `invoke` to mutate visible state, immediately run `rig-verify capture` (no sleep), and inspect the captured PNG to confirm the rendered pixels match the post-`invoke` state.
  - Run `bash tests/check-all.sh` end-to-end.
- **Evidence:** Save the `rig-verify` offline report (`report.html`, `results.json`, PNG captures) and command summary under `.scratch/ai-coding-tools/verification/05-update-migrate-cleanup-and-capture-sync/<run-id>/`. Record any unavailable live-display checks explicitly.

## Manual verification

1. [x] Starting from a host with existing `~/.local/bin/rig-verify*` (and/or legacy `devcheck*` files or `~/.local/state/ai-coding-tools/backup.*`), run `rig cleanup --dry-run` and confirm it lists all legacy/versioned artifacts without deleting any files.
2. [x] Run `rig cleanup` and confirm all `devcheck*`, `rig-verify-*`, `rig-verify.previous`, and `backup.*` leftovers are removed while `rig --version` and `rig-verify --version` still work cleanly.
3. [x] Run `rig update` from any directory and confirm it rebuilds and installs plain `~/.local/bin/rig` and `~/.local/bin/rig-verify` executables (no new `rig-verify-*` files created), keeps `~/.agents/skills` symlinks current, and prints a clean status summary.
4. [x] Edge case — `rig migrate`: create a temporary project with `GLOSSARY-MAP.md` containing `rig:desktop`, a `Cargo.toml` containing `rig-bridge = { path = "...", features = ["desktop"] }`, and an `AGENTS.md` mentioning `devcheck`. Run `rig migrate <tmp>` (confirm no files modified and all issues reported), then run `rig migrate <tmp> --apply` (confirm mechanical fixes applied, manual `AGENTS.md` note reported), then re-run `rig migrate <tmp>` (confirm no mechanical drift remains).
5. [x] Run `bash tests/check-all.sh` from the `ai-coding-tools` root and inspect the live verification capture from `.scratch/ai-coding-tools/verification/05-update-migrate-cleanup-and-capture-sync/` to confirm the screenshot immediately after `invoke` shows the updated UI state.

## Evidence

- **Date / Base revision:** 2026-12-30 / `2032e6b`
- **Red/Green TDD:**
  - Red: Added `defers_mutating_reply_until_next_begin_frame` in `tools/rig-bridge/tests/desktop_egui.rs` (failed: reply arrived before next `begin_frame`) and `cleanup_dry_run_and_actual_materializes_symlink_and_is_idempotent` in `tools/rig/tests/cli.rs` (failed: `unknown command 'cleanup'`).
  - Green: Implemented `EguiBridge` post-present reply staging/flushing, `rig cleanup`, `rig update`, `rig migrate`, direct atomic `./install tools`, updated `--help` / `README.md`, and resolved `.scratch/_feedback/01-capture-lag-after-invoke.md`.
- **Workspace, CLI, and install checks:**
  - `cargo fmt --check --manifest-path tools/Cargo.toml` — passed.
  - `cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets --all-features -- -D warnings` — passed (0 warnings).
  - `cargo test --locked --manifest-path tools/Cargo.toml --all-features` — passed (`rig`: 2 unit + 11 CLI integration tests; `rig-bridge`: 4 core + 2 `desktop-egui` tests; `rig-verify`: 7 unit + 6 integration tests).
  - Isolated `./install tools` run against a temporary `HOME` with a pre-existing `rig-verify` symlink — passed; installed plain executables `rig` and `rig-verify`, wrote `~/.local/state/ai-coding-tools/source`, and created no `rig-verify-*` or `.previous` files.
  - `bash tests/check-all.sh` — passed end-to-end (workspace fmt/clippy/tests, `rig-bridge` feature dependency checks, reproducible `rig-verify` release check, bootstrap install/rollback, skill/CLI integration tests, live nested `niri` Wayland suites, and headless `labwc` suite).
- **Live `rig-verify start --desktop` capture-after-`invoke` evidence:**
  - Report: [report.html](../../verification/05-update-migrate-cleanup-and-capture-sync/1798593383960-024eb3aaaf/report.html) | [results.json](../../verification/05-update-migrate-cleanup-and-capture-sync/1798593383960-024eb3aaaf/results.json) (status: `passed`, 1379 ms).
  - Visual observations from inspected PNGs (zero sleep between `invoke` and `capture`):
    - [4.png](../../verification/05-update-migrate-cleanup-and-capture-sync/1798593383960-024eb3aaaf/4.png) ("Initial counter state (0)"): renders `0`.
    - [13.png](../../verification/05-update-migrate-cleanup-and-capture-sync/1798593383960-024eb3aaaf/13.png) ("Immediately after invoke (expect 2)"): renders `2` (post-`click` + post-`invoke` state, no 1-frame lag).
    - [19.png](../../verification/05-update-migrate-cleanup-and-capture-sync/1798593383960-024eb3aaaf/19.png) ("Immediately after second invoke (expect 3)"): renders `3`.
- **Independent review:**
  - Mode: fresh read-only subagent (`$review`), 1 round.
  - Verdict: **PASS** (0 blocking findings).
  - Non-blocking suggestions noted: resolve relative `CARGO_TARGET_DIR` against `tools_dir` in `update.rs`, reset `in_rig_bridge_table` on `[[...]]` headers in `migrate.rs`, and update two doc comments in `desktop_egui.rs`.
- **Acceptance:** Accepted by user on 2026-12-30; archived to `.scratch/ai-coding-tools/issues/archive/05-update-migrate-cleanup-and-capture-sync.md`.
