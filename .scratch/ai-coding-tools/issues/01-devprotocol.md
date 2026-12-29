---
id: 01
app: ai-coding-tools
status: done
outcome: reusable-devprotocol-library
blocked_by: []
---

# 01 — Create `devprotocol` library (`p-core` + `p-egui`)

- **App:** `ai-coding-tools`
- **Status:** `done`
- **Blockers:** none
- **Roadmap link:** [Reusable `devprotocol` library (`p-core` + `p-egui`)](../roadmap.md#reusable-devprotocol-library-p-core--p-egui) — extracts protocol 1 transport and `egui` integration into a reusable crate so apps no longer duplicate boilerplate.

## Current behavior

Every Rust program that wants semantic `devcheck` verification (such as [tools/devcheck/examples/counter.rs](../../../tools/devcheck/examples/counter.rs) and [tools/devcheck/fixtures/egui-demo/src/main.rs](../../../tools/devcheck/fixtures/egui-demo/src/main.rs)) manually implements [PROTOCOL.md](../../../tools/devcheck/PROTOCOL.md): reading `DEV_CHECK_SOCKET` and `DEV_CHECK_TOKEN`, binding a `077` Unix socket, validating `version`/`seq`/token and 64 KiB line framing, serializing nodes, tracking `egui` widget bounds/focus/revision, and routing mutations to the UI thread.

## Desired outcome

Create a reusable Rust library crate named `devprotocol` under `tools/devprotocol/` organized into two modules:
- **`p-core`** (Rust module `p_core`, always enabled, zero GUI dependencies): stack-agnostic implementation of `devcheck` semantic protocol 1 — env opt-in (`DEV_CHECK_SOCKET` / `DEV_CHECK_TOKEN`, no-op when absent), Unix socket listener (`umask`/permissions `077`, 2 s socket timeouts, 64 KiB LF-terminated UTF-8 JSON framing), auth/version/`seq` validation, standard node/response/renderer types, and handler dispatch supporting standard ops (`hello`, `inspect`, `get`, `invoke`, `set`, `text`, `select`) plus app-defined custom capabilities (e.g. `seek`).
- **`p-egui`** (Rust module `p_egui`, gated behind a Cargo feature such as `p-egui` / `egui` so headless apps never pull in `egui`/`eframe`): thin `egui` adapter built on `p_core` that tracks widget bounds, visibility, enabled/focused state, occlusion, and activation `revision` from `egui::Response`, queues incoming protocol requests to drain safely on the UI thread, and requests repaints on mutation.

Refactor [tools/devcheck/fixtures/egui-demo](../../../tools/devcheck/fixtures/egui-demo) to use `devprotocol` (`p-core` + `p-egui`) as proof that the API covers real nested Wayland clicks, inspection, custom ops (`seek`), and existing `devcheck` tests without regressions.

## Decisions & scope exclusions

- **Naming:** Crate name is `devprotocol` at `tools/devprotocol/`. On disk/features use `p-core` and `p-egui` (exposed in Rust as `devprotocol::p_core` and `devprotocol::p_egui`, since Rust module identifiers require underscores).
- **No protocol wire changes:** Strictly implements `devcheck` semantic protocol 1 as documented in [PROTOCOL.md](../../../tools/devcheck/PROTOCOL.md).
- **Feature isolation:** Default features include only `p-core` (minimal deps: `std` + `serde_json` or `serde`). `p-egui` is opt-in via Cargo feature so CLI/headless apps stay free of GUI dependencies.
- **No-op in normal runs:** When `DEV_CHECK_SOCKET` or `DEV_CHECK_TOKEN` is unset, `devprotocol` does not bind a socket or spawn listener threads.
- **Out of scope:** App scaffolding (`devcheck new`), `devexplorer`, protocol v2 changes, non-`egui` stack adapters, and publishing to crates.io.

## Acceptance criteria

- [x] `tools/devprotocol/` exists as a Rust library crate named `devprotocol` with `p_core` (default, no `egui`/`eframe` dependency) and feature-gated `p_egui`.
- [x] `p_core` handles `DEV_CHECK_SOCKET`/`DEV_CHECK_TOKEN` opt-in (no-op when absent), `077` socket permissions, 2 s timeouts, 64 KiB LF-terminated JSON frame limits, token/version/`seq` validation, standard ops (`hello`, `inspect`, `get`, `invoke`, `set`, `text`, `select`), unknown/absent nodes, and custom capabilities without side effects on rejected requests.
- [x] `p_egui` bridges `p_core` to `egui` with helpers to register widgets/bounds/state from `egui::Response`, track `revision` on activation, handle occlusion/scale/window metadata, and drain queued ops on the UI thread.
- [x] [tools/devcheck/fixtures/egui-demo](../../../tools/devcheck/fixtures/egui-demo) uses `devprotocol` (`p-egui`), substantially removing hand-rolled socket/protocol boilerplate while preserving all existing behavior.
- [x] Unit/integration tests for `devprotocol` (`p-core` and `p-egui`) pass, and existing `devcheck` tests (including `egui-demo` verification) pass.

**First behavior to test:** Connecting to a `p_core` listener with an invalid token or unsupported protocol version returns an error response with matching `seq`, `version: 1`, no leaked token, and no handler side effects.

## Agent verification plan

- **First expected failure:** A new test in `tools/devprotocol/` importing `devprotocol::p_core` fails to compile before the crate and module exist.
- **Unit & integration checks (no display required):**
  - `cargo test --locked --manifest-path tools/devprotocol/Cargo.toml` (tests `p-core` only: no-op when env unset, auth rejection, bad version, oversized/incomplete frame rejection, `hello`, `inspect`/`get`, standard ops, custom capability dispatch, absent IDs).
  - `cargo test --locked --manifest-path tools/devprotocol/Cargo.toml --features p-egui` (tests `p-egui` state/bounds/revision tracking and UI-thread request draining).
  - `cargo clippy --locked --manifest-path tools/devprotocol/Cargo.toml --all-targets --all-features -- -D warnings` and `cargo fmt --check --manifest-path tools/devprotocol/Cargo.toml`.
  - Verify `p-core` default build pulls in no `egui`/`eframe` dependency (`cargo tree --manifest-path tools/devprotocol/Cargo.toml`).
- **Real-target verification (private Wayland display with `devcheck`):**
  - Rebuild `tools/devcheck/fixtures/egui-demo` using `devprotocol`.
  - Run `devcheck` against `egui-demo` (via `devcheck start`, `inspect`, `click counter.increment`, `set counter.step 5`, `invoke counter.increment`, `seek counter.timeline 80`, `expect`, `capture`, `finish`, and existing `tools/devcheck/tests/` suites such as `demo.sh` / `live.sh` when display capabilities are available).
- **Evidence:** Save `devcheck` offline report (`report.html`, `results.json`) and/or Markdown verification report under `.scratch/ai-coding-tools/verification/01-devprotocol/<run-id>/`. Record any unavailable live-display checks explicitly.

## Manual verification

1. [x] From the repository root, run `cargo tree --manifest-path tools/devprotocol/Cargo.toml` and confirm neither `egui` nor `eframe` appears in default dependencies.
2. [x] Run `cargo test --manifest-path tools/devprotocol/Cargo.toml --all-features` and confirm all `p-core` and `p-egui` tests pass.
3. [x] Inspect [tools/devcheck/fixtures/egui-demo/src/main.rs](../../../tools/devcheck/fixtures/egui-demo/src/main.rs) and confirm the manual Unix socket listener and raw JSON protocol framing are replaced by `devprotocol`.
4. [x] Edge case: Run the built `egui-demo` binary directly with `DEV_CHECK_SOCKET`, `DEV_CHECK_TOKEN`, and the fixture's guarded host-display vars unset (e.g. `env -u DEV_CHECK_SOCKET -u DEV_CHECK_TOKEN -u DISPLAY -u NIRI_SOCKET -u WAYLAND_SOCKET tools/devcheck/fixtures/egui-demo/target/debug/egui-demo`) and confirm the app starts normally without creating a socket or failing.
5. [x] Run `bash tools/devcheck/tests/demo.sh` (requires `niri` + `wayland-utils`) and confirm the `egui-demo` verification run passes with captures and semantic interactions intact.

## Evidence

- **Date / Base:** 2026-12-29, base commit `0e1a3b8` (pre-existing dirty/untracked files outside ticket scope preserved untouched).
- **Red → Green (test-first):**
  1. `p_core`: Wrote `tools/devprotocol/tests/p_core.rs` (`rejects_invalid_token_and_unsupported_version_without_side_effects`) before `src/p_core.rs` existed. Confirmed red compile failure (`error[E0432]: unresolved import devprotocol::p_core`), implemented `src/p_core.rs`, and confirmed green (`4 passed`).
  2. `p_egui`: Wrote `tools/devprotocol/tests/p_egui.rs` (`tracks_bounds_occlusion_revision_and_drains_ops_on_ui_thread`) before `src/p_egui.rs` existed. Confirmed red compile failure (`error[E0583]: file not found for module p_egui`), implemented `src/p_egui.rs`, and confirmed green (`1 passed`).
- **Automated checks & commands:**
  - `cargo tree --offline --manifest-path tools/devprotocol/Cargo.toml` — passed; default build depends only on `serde` and `serde_json` (no `egui`/`eframe`).
  - `cargo test --offline --locked --manifest-path tools/devprotocol/Cargo.toml` — passed (`4 passed`).
  - `cargo test --offline --locked --manifest-path tools/devprotocol/Cargo.toml --features p-egui` — passed (`4 passed` in `p_core`, `1 passed` in `p_egui`).
  - `cargo clippy --offline --locked --manifest-path tools/devprotocol/Cargo.toml --all-targets --all-features -- -D warnings` — passed (0 warnings).
  - `cargo fmt --check --manifest-path tools/devprotocol/Cargo.toml` — passed.
  - `cargo build --offline --manifest-path tools/devcheck/fixtures/egui-demo/Cargo.toml` & `cargo clippy --offline --locked --manifest-path tools/devcheck/fixtures/egui-demo/Cargo.toml --all-targets -- -D warnings` — passed (0 warnings).
  - `cargo test --offline --locked --manifest-path tools/devcheck/Cargo.toml` — passed (`7` unit + `1` cli + `1` evidence + `4` wayland tests).
- **Real-target `devcheck` verification (nested Wayland `niri` + headless `labwc`):**
  - `devcheck doctor --wayland --json` (`verified`, `nested-niri`) and `devcheck doctor --headless --json` (`verified`, `headless-labwc`).
  - Ticket verification run (`devcheck start --wayland --app ai-coding-tools --ticket .scratch/ai-coding-tools/issues/01-devprotocol.md --plan ... -- .../egui-demo`): **passed** (`startup_ms: 82`, `elapsed_ms: 1526`).
    - Report: [report.html](../verification/01-devprotocol/1798581041775-0cae0ce33f/report.html)
    - Results: [results.json](../verification/01-devprotocol/1798581041775-0cae0ce33f/results.json)
    - Visual observations on captures:
      - [6.png](../verification/01-devprotocol/1798581041775-0cae0ce33f/6.png) ("Initial state"): dark panel with `0`, teal `Increment`, step `1`, unchecked `Pinned`, slider `20`, `Move`/`Cover` buttons; crisp and unclipped.
      - [44.png](../verification/01-devprotocol/1798581041775-0cae0ce33f/44.png) ("After ops and custom seek"): layout shifted down-right after `Move`, count `10`, step `3`, `Pinned` checked, slider `80`.
      - [48.png](../verification/01-devprotocol/1798581041775-0cae0ce33f/48.png) ("Covered button"): orange `Covered` overlay cleanly covers the `Increment` button.
  - Existing `devcheck` Wayland regression suites against refactored `egui-demo`:
    - `python3 tools/devcheck/tests/wayland_live.py devcheck` — passed.
    - `python3 tools/devcheck/tests/wayland_sessions.py devcheck` — passed (simultaneous sessions, isolation, compositor loss, supervisor recovery).
    - `python3 tools/devcheck/tests/wayland_demo.py devcheck` — passed (hardware `demo.sh` port, occlusion/negative cases, `--plain` launch without `DEV_CHECK_*`, software `llvmpipe` renderer separation).
    - `python3 tools/devcheck/tests/wayland_headless.py devcheck` — passed (`headless-labwc`).
- **Independent review:**
  - Mode: Fresh read-only subagent (`$review`).
  - Verdict: **PASS** (no blocking defects).
  - Non-blocking note addressed: Updated manual verification item #4 to also unset `egui-demo`'s guarded host-display env vars (`DISPLAY`, `NIRI_SOCKET`, `WAYLAND_SOCKET`) when launching the fixture directly.
- **Remaining non-blocking gaps:**
  - Unit tests do not yet explicitly exercise `Node::stale` rejection, a 2 s stalled-client socket timeout, or partial/empty `DEV_CHECK_*` env combinations.
  - Manual verification items 1–5 await user acceptance.
