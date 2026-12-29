---
id: 02
app: ai-coding-tools
status: done
outcome: rig-reorg-and-cli
blocked_by: []
---

# 02 — Reorganize & rename to `rig` + bootstrap `rig` utility CLI

- **App:** `ai-coding-tools` (`rig`)
- **Status:** `done`
- **Blockers:** none
- **Roadmap link:** [Reorganize & rename to `rig` + bootstrap `rig` utility CLI](../roadmap.md#reorganize--rename-to-rig--bootstrap-rig-utility-cli) — establishes the clean `rig` / `rig-verify` / `rig-bridge` architecture and semantic `desktop` stack naming before building workflows, scaffolding, and `rig-studio`.

## Current behavior

- Tooling responsibilities are split across a Bash `./install` script, a standalone `tools/devcheck/` crate (which mixes verification with `doctor` diagnostics), and a separate `tools/devprotocol/` crate (`p_core` + `p_egui`).
- Naming (`devcheck`, `devprotocol`, `p-egui`) obscures the client/server relationship of the verification system and ties stack names directly to library names (`egui`) instead of semantic categories (`desktop`).
- There is no unified Cargo workspace or dedicated toolchain utility CLI (`rig`).

## Desired outcome

Reorganize the Rust tooling under a unified Cargo workspace with clear boundaries and `rig` naming (while keeping the Git repository name `ai-coding-tools` unchanged for now):

1. **`rig` (toolchain utility CLI binary):**
   - Owns system diagnostics (`rig doctor`, supporting `--preview`, `--json`, and stack/backend filters such as `--desktop` / `--wayland` / `--headless`).
   - Owns skill installation/management (`rig skills -g [--replace]` and `rig skills -f PROJECT [--replace]`, preserving the existing safety checks: symlink refusal, backup before `--replace`, idempotent reruns).
   - Provides clean `--help` / `--version` and explicit "not yet implemented" messages (non-zero exit) for planned subcommands (`new`, `update`, `migrate`, `studio`) so the CLI surface is coherent from day one.
2. **`rig-verify` (independent verification client CLI, evolved from `devcheck`):**
   - Structured clearly into `core` (session lifecycle, protocol 1 client, assertions, evidence/report generation, visual diff) and stack backend modules (starting with `desktop` for nested `niri` / headless `labwc`).
   - Remains an independent executable installed to `~/.local/bin/rig-verify`, preserving CLI 1.x behavior, protocol 1 wire format, and evidence schema 1.
   - `rig-verify doctor` may either delegate to the shared doctor logic or stay available so existing verification flows don't break unexpectedly.
3. **`rig-bridge` (app-side verification server library crate, evolved from `devprotocol`):**
   - Structured into `core` (`rig_bridge::core`, always enabled, zero GUI dependencies) and feature-gated semantic stack adapters starting with `desktop` (`--features desktop`, `rig_bridge::desktop`, backed by `egui`).
   - [egui-demo](../../../tools/devcheck/fixtures/egui-demo) (or its updated workspace path) is updated to depend on `rig-bridge` (`features = ["desktop"]`).
4. **Bootstrap `./install` script & tests:**
   - `./install` stays a thin bootstrap entry point that builds and installs `rig` and `rig-verify` into `~/.local/bin` and installs skills (delegating to `rig skills` or keeping identical behavior).
   - All Rust tests, clippy, fmt, reproducible release checks, skill integration tests, `tests/check-all.sh`, and Wayland/headless regression suites pass with the new `rig` / `rig-verify` / `rig-bridge` names.
   - Top-level docs (`README.md`, `GLOSSARY-MAP.md`) and verification references are updated to reflect the new names.

## Decisions & scope exclusions

- **Repo name stays `ai-coding-tools` for now:** Do not rename the repository folder, Git remotes, or `.scratch/ai-coding-tools/` in this ticket.
- **Verification client stays independent:** `rig-verify` is invoked directly as its own binary (no `rig verify` wrapper required in this ticket).
- **Protocol 1 & Evidence 1 unchanged:** No wire protocol changes or `results.json` schema breaking changes; keep `DEV_CHECK_SOCKET` / `DEV_CHECK_TOKEN` (or support both cleanly if aliases are added, without breaking protocol 1).
- **Semantic stack naming:** Use `desktop` for the first stack (backed by Rust + Wayland + `egui`/`eframe`).
- **Out of scope:** Implementing `rig new`, `rig update`, `rig migrate`, `rig-studio`, global stack profile files, skill workflow updates (`inbox.md`, `issues/archive/`, `_feedback/`), or migrating `examples/counter.rs`.

## Acceptance criteria

- [x] A unified Cargo workspace under `tools/` (or repo root) builds `rig`, `rig-verify`, and `rig-bridge` with a shared lockfile and clean `cargo fmt --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, and `cargo test --locked --all-features`.
- [x] `rig-bridge` compiles with default features (`core` only) without pulling in `egui`/`eframe` (`cargo tree` confirms), and compiles with `--features desktop` exposing `rig_bridge::desktop` (used by the `egui-demo` fixture).
- [x] `rig` CLI installs to `~/.local/bin/rig` via `./install`, supports `rig --version`, `rig --help`, `rig doctor` (human-readable + `--json` + `--preview`), and `rig skills (-g | -f PROJECT) [--replace]` with safe backup/conflict handling.
- [x] `rig-verify` installs to `~/.local/bin/rig-verify` via `./install`, keeps its `core` vs. `desktop` backend structure clear, and passes all unit, CLI, evidence, bootstrap, and Wayland (`niri` + headless `labwc`) regression tests against the `rig-bridge`-powered `egui-demo`.
- [x] `bash tests/check-all.sh` and `tests/integration/{global,verification}.sh` pass end-to-end with the reorganized crates and binaries.
- [x] `README.md` and relevant tool docs reflect `rig`, `rig-verify`, `rig-bridge`, and the `desktop` stack accurately.

**First behavior to test:** Running `rig --version` and `rig doctor --preview --json` succeeds with valid JSON output and zero exit code, and `cargo test --locked -p rig-bridge` passes with `rig_bridge::core` (no GUI deps) and `--features desktop`.

## Agent verification plan

- **First expected failure:** Running `cargo test -p rig-bridge` / `cargo test -p rig` fails before the workspace and renamed crates (`rig`, `rig-verify`, `rig-bridge`) exist.
- **Unit, workspace, and dependency checks (no display required):**
  - `cargo fmt --check` across the workspace.
  - `cargo clippy --locked --all-targets --all-features -- -D warnings`.
  - `cargo test --locked --all-features` across `rig`, `rig-verify`, and `rig-bridge`.
  - `cargo tree -p rig-bridge` confirms no `egui`/`eframe` in default dependencies; `cargo tree -p rig-bridge --features desktop` includes `egui`.
  - Exercise `rig doctor --preview --json` and `rig skills -f <tmp-dir>` (including conflict without `--replace` failing safely, and `--replace` backing up before replacing).
  - Run `bash tests/integration/global.sh` and `bash tests/integration/verification.sh` (updated for `rig-verify`).
- **Real-target verification (private Wayland display with `rig-verify`):**
  - Build `egui-demo` (linked against `rig-bridge` with `desktop` feature).
  - Run `rig-verify start` against `egui-demo` (`inspect`, `click`, `set`, `invoke`, `seek`, `expect`, `capture`, `finish`) and verify the offline `report.html` and `results.json` plus visual captures.
  - Run the Wayland (`niri`) and headless (`labwc`) regression suites via `bash tests/check-all.sh`.
- **Evidence:** Save `rig-verify` offline report (`report.html`, `results.json`, PNGs) and command summary under `.scratch/ai-coding-tools/verification/02-rig-reorg-and-cli/<run-id>/`. Record any unavailable display capabilities explicitly.

## Manual verification

1. [ ] Starting from a clean shell with `~/.local/bin` on `PATH`, run `./install all -g` from the repo root and confirm both `rig --version` and `rig-verify --version` succeed and report the expected versions.
2. [ ] Run `rig doctor` (and `rig doctor --json`) and confirm it reports the host's Wayland (`niri`/`labwc`), `wayland-utils`, Vulkan, and skill status cleanly.
3. [ ] Run `cargo tree -p rig-bridge` from the workspace and confirm `egui` / `eframe` do not appear in default dependencies, while `cargo tree -p rig-bridge --features desktop` includes `egui`.
4. [ ] Edge case: In a temporary directory containing a pre-existing `.agents/skills/ticket/SKILL.md` with custom text, run `rig skills -f <tmp-dir>` without `--replace` and confirm it refuses to overwrite; then rerun with `--replace` and confirm it backs up the old skill before installing.
5. [ ] Run `bash tests/check-all.sh` and confirm all workspace, integration, and Wayland/headless `egui-demo` checks pass.

## Evidence

- **Red / green TDD observations:**
  - Initial red check: `cargo test --manifest-path tools/Cargo.toml -p rig-bridge` and `cargo test --manifest-path tools/Cargo.toml -p rig` failed as expected (`manifest path tools/Cargo.toml does not exist`).
  - `rig` CLI red check: `cargo test --offline --manifest-path tools/Cargo.toml -p rig` failed all 5 integration tests against the stub `main.rs`, then caught a `0o755` vs `0o700` runtime dir umask bug in `rig_verify::core::private`, fixed via `DirBuilderExt::mode(0o700)`, and passed all 5 tests.
- **Workspace, dependency, and integration checks (all passed):**
  - `cargo fmt --check --manifest-path tools/Cargo.toml` — passed.
  - `cargo clippy --offline --locked --manifest-path tools/Cargo.toml --all-targets --all-features -- -D warnings` — passed (0 warnings across `rig`, `rig-verify`, `rig-bridge`, `egui-demo`).
  - `cargo test --offline --locked --manifest-path tools/Cargo.toml --all-features` — passed (`rig`: 5 integration; `rig-bridge`: 4 `core` + 1 `desktop`; `rig-verify`: 7 unit + 1 `cli` + 1 `evidence` + 4 `wayland`).
  - `cargo tree --offline --manifest-path tools/Cargo.toml -p rig-bridge` — confirmed `serde` + `serde_json` only (no `egui`/`eframe`); `--features desktop` adds `egui v0.31.1`.
  - Reproducible release build (`tools/rig-verify/scripts/release`), bootstrap signature/rollback (`tools/rig-verify/tests/bootstrap.sh`), and `tests/integration/{global,verification}.sh` — all passed.
  - Disposable `./install all -g` and `CARGO_TARGET_DIR=<tmp> ./install tools` — both installed `rig 0.1.0` and `rig-verify 1.0.0 protocol 1 evidence 1` cleanly.
- **Real-target private Wayland (`niri`) & headless (`labwc`) verification:**
  - `tools/rig-verify/tests/live.sh`, `wayland_live.py`, `wayland_sessions.py`, `wayland_demo.py`, and `wayland_headless.py` — all passed against `rig-bridge`-powered `egui-demo`.
  - Dedicated `rig-verify --desktop` evidence run against `egui-demo`:
    - Report: [report.html](../verification/02-rig-reorg-and-cli/1798586513206-677d5d768d/report.html)
    - Results: [results.json](../verification/02-rig-reorg-and-cli/1798586513206-677d5d768d/results.json)
    - Captures inspected: [6.png](../verification/02-rig-reorg-and-cli/1798586513206-677d5d768d/6.png) (initial state: Count `0`, Step `1`, Position `20`) and [25.png](../verification/02-rig-reorg-and-cli/1798586513206-677d5d768d/25.png) (after click, `set` Step `5` + `invoke`, and `seek` `80`: Count `6`, Step `5`, Position `80`).
- **Independent review:**
  - Mode: fresh read-only subagent invoking `$review` (2 rounds).
  - Round 1 verdict: **PASS** (0 blockers, 2 non-blocking suggestions: prefer `rig` version in `rig doctor` human header; respect `CARGO_TARGET_DIR` in `./install`). Both suggestions were applied and re-verified.
  - Round 2 verdict: **PASS** (0 blockers, 0 remaining suggestions).
- **Gaps / notes:**
  - Live Wayland (`niri`) and headless (`labwc`) suites require host Wayland/compositor access (blocked inside sandbox, verified outside sandbox).
  - Accepted as `done` by user on 2026-12-30 (manual checks waived by user).
