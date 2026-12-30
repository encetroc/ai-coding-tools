---
id: 04
app: ai-coding-tools
status: done
outcome: monorepo-scaffolding-and-desktop-egui
blocked_by: []
---

# 04 — Monorepo scaffolding (`rig new` / `rig add app`) & `desktop-egui` alignment

- **App:** `ai-coding-tools` (`rig`)
- **Status:** `done`
- **Blockers:** none
- **Roadmap link:** [Monorepo-aware scaffolding (`rig new` & `rig add app`)](../../roadmap.md#monorepo-aware-scaffolding-rig-new--rig-add-app) — delivers the **Now** milestone for bootstrapping Rust monorepos, scaffolding `desktop-egui` apps under `apps/`, and aligning toolkit naming across `rig-bridge`, `rig`, and skills.

## Current behavior

- `rig new` prints a "not yet implemented" stub and exits with code `2`; `rig add` does not exist.
- `rig-bridge` uses `features = ["desktop"]` and module `rig_bridge::desktop` even though its adapter (`EguiBridge`) is specific to `egui`, while `skills/` and `GLOSSARY-MAP.md` conventions use `App-type: rig:desktop`.
- Bootstrapping a new Rust monorepo with `AGENTS.md`, `GLOSSARY-MAP.md`, `.scratch/workspace/` (for repo-wide refactors/shared-code work), `.scratch/_feedback/`, and wiring new `egui` apps under `apps/<app>` with shared `[workspace.dependencies]` has to be done manually.

## Desired outcome

1. **Align toolkit naming to `desktop-egui` / `rig:desktop-egui`:**
   - Rename `rig-bridge`'s `desktop` Cargo feature and module to `desktop-egui` (`rig_bridge::desktop_egui::EguiBridge`), keeping `rig_bridge::core` free of GUI dependencies.
   - Update `tools/rig-verify/fixtures/egui-demo`, `tools/rig-bridge/tests/`, workspace tests, docs (`README.md`, `tools/rig-verify/README.md`), and `skills/{setup,ticket,implement,review}/SKILL.md` plus `tests/integration/{global,verification}.sh` to use `desktop-egui` / `rig:desktop-egui` (and document `rig:workspace` for repo-wide `.scratch/workspace/` planning).
   - Keep `rig-verify`'s `--desktop` flag and `desktop` module name unchanged (Wayland `niri`/`labwc` verification is toolkit-agnostic).
2. **`rig new <repo_name>` (bootstrap empty monorepo):**
   - Creates `<repo_name>/` (refusing to overwrite an existing non-empty directory) containing:
     - Root `Cargo.toml` with `[workspace]`, `members = []`, `resolver = "2"`, and `[workspace.dependencies]`.
     - `.gitignore` ignoring `/target` and `/.scratch/*/verification/` (keeping planning files and `.scratch/_feedback/` committable).
     - `AGENTS.md` pre-populated with the standard monorepo + shared-crate hygiene workflow rules.
     - `GLOSSARY-MAP.md` with the table header and an initial `workspace` row (`App-type: rig:workspace`, `Source: .`, `Planning: .scratch/workspace/`, `Glossary: .scratch/workspace/GLOSSARY.md`, `Tests: cargo test --workspace`).
     - `apps/` directory and `.scratch/_feedback/` directory.
     - `.scratch/workspace/` initialized with starter templates for `roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, and `issues/archive/`.
3. **`rig add app --desktop-egui <app_name>` (monorepo-aware app scaffolding):**
   - Must run inside an existing Rust workspace (clear error if no workspace `Cargo.toml` is found, if `<app_name>` is invalid or reserved such as `workspace`, or if `apps/<app_name>` already exists).
   - Creates `apps/<app_name>/`:
     - `Cargo.toml` using `rig-bridge = { workspace = true, features = ["desktop-egui"] }`, `eframe.workspace = true`, and `serde_json.workspace = true`.
     - `src/main.rs` with a minimal Wayland `eframe` app wired to `rig_bridge::desktop_egui::EguiBridge` (`begin_frame`, `take_mutations`, sample window/widget registration, `finish_frame`) and a clear stub for app-specific custom capabilities.
   - Updates root `Cargo.toml` in place without clobbering unrelated fields:
     - Adds `"apps/<app_name>"` to `[workspace].members`.
     - Ensures `[workspace.dependencies]` contains `rig-bridge` (using a local path resolved from the `rig` checkout or `--rig-bridge-path <PATH>` override), `eframe` (Wayland + glow + default_fonts), and `serde_json` once — adding a second app does not duplicate entries.
   - Appends a row to root `GLOSSARY-MAP.md` (`Slug: <app_name>`, `App-type: rig:desktop-egui`, `Source: apps/<app_name>/`, `Planning: .scratch/<app_name>/`, `Glossary: .scratch/<app_name>/GLOSSARY.md`, `Tests: cargo test -p <app_name>`).
   - Initializes `.scratch/<app_name>/` with starter templates for `roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, and `issues/archive/`.
4. **CLI help & diagnostics:**
   - Update `rig --help` to document `rig new <repo_name>` and `rig add app --desktop-egui <app_name>` (with `--help` support on each subcommand).

## Decisions & scope exclusions

- **App location:** Scaffolded apps always live under `apps/<app_name>/`.
- **`rig-bridge` source:** Local path in `[workspace.dependencies]` for now (defaulting to the local `rig-bridge` crate path with an explicit `--rig-bridge-path <PATH>` flag for portability/testing). Git tag / crates.io distribution is deferred.
- **Workspace-wide scope:** `.scratch/workspace/` (`Slug: workspace`, `App-type: rig:workspace`) handles repo-wide refactors, retiring shared code, and global features; `shared/` still has no separate tracker.
- **Starter templates:** Both `.scratch/workspace/` and `.scratch/<app_name>/` get minimal starter templates for `roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, and `issues/archive/`.
- **Out of scope:** `rig-studio`, `rig update`, `rig migrate`, non-`egui` app types (`game`, `web`, other desktop toolkits), separate global stack profile files on disk, `git init` or auto-committing inside `rig new`, and publishing `rig-bridge` to crates.io.

## Acceptance criteria

- [x] `rig-bridge` exposes `features = ["desktop-egui"]` and `rig_bridge::desktop_egui` (default features remain GUI-free, confirmed via `cargo tree -p rig-bridge`); `egui-demo`, tests, skills (`skills/{setup,ticket,implement,review}/SKILL.md`), and docs use `desktop-egui` / `rig:desktop-egui` cleanly, while `rig-verify --desktop` continues to work unchanged.
- [x] `rig new <repo_name>` creates a valid empty monorepo with workspace `Cargo.toml`, `.gitignore`, `AGENTS.md`, `GLOSSARY-MAP.md` (`workspace` row with `App-type: rig:workspace`), `apps/`, `.scratch/_feedback/`, and `.scratch/workspace/` starter templates, and refuses to overwrite an existing non-empty target directory.
- [x] `rig add app --desktop-egui <app_name>` inside a workspace creates `apps/<app_name>/`, adds `"apps/<app_name>"` to `[workspace].members`, inserts `rig-bridge` (local path) + `eframe` + `serde_json` into `[workspace.dependencies]` without duplicating them when a second app is added, appends the `rig:desktop-egui` row to `GLOSSARY-MAP.md`, and creates `.scratch/<app_name>/` starter templates.
- [x] `rig add app` rejects reserved names (`workspace`), invalid crate/slug names, duplicate apps, or invocations outside a workspace with clear non-zero errors and no partial writes.
- [x] A freshly scaffolded monorepo with two apps (`rig new demo && cd demo && rig add app --desktop-egui app-one && rig add app --desktop-egui app-two`) builds cleanly with `cargo build --workspace` and `app-one` passes a live `rig-verify start --desktop` check (inspect + interaction + screenshot capture).
- [x] `bash tests/check-all.sh` passes cleanly across the workspace, skill integration tests, and Wayland/headless suites.

**First behavior to test:** Running `rig new <tmp>/demo` followed by `rig add app --desktop-egui sample-app` succeeds, creates the expected workspace/app/`.scratch` layout (including `.scratch/workspace/` and `.scratch/sample-app/`), and fails cleanly if `rig add app` is re-run with the same name or with reserved name `workspace`.

## Agent verification plan

- **First expected failure:** New integration tests in `tools/rig/tests/` invoking `rig new` and `rig add app --desktop-egui` fail because `rig new` currently exits `2` ("not yet implemented") and `rig add` returns "unknown command".
- **Unit, workspace, and integration checks (no display required):**
  - `cargo fmt --check --manifest-path tools/Cargo.toml`
  - `cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets --all-features -- -D warnings`
  - `cargo test --locked --manifest-path tools/Cargo.toml --all-features` (including new `rig` CLI tests covering `rig new`, `rig add app --desktop-egui` for 1st and 2nd apps, workspace `Cargo.toml` preservation, `GLOSSARY-MAP.md` rows, starter templates, reserved/duplicate/non-workspace error cases, and `--rig-bridge-path`).
  - `cargo tree --manifest-path tools/Cargo.toml -p rig-bridge` confirms no `egui`/`eframe` in default features, and `--features desktop-egui` pulls in `egui`.
  - `bash tests/integration/global.sh` and `bash tests/integration/verification.sh tools/rig-verify` confirm updated `rig:desktop-egui` and `rig:workspace` skill contracts.
- **Real-target verification (private Wayland display with `rig-verify`):**
  - In a temporary directory, run `rig new <tmp>/smoke-repo`, `rig add app --desktop-egui hello-app`, and `rig add app --desktop-egui second-app`.
  - Build `smoke-repo` with `cargo build --workspace` (using local `rig-bridge` path).
  - Run `rig-verify start --desktop` against the compiled `hello-app` binary, verify `inspect` sees the registered window/widget IDs, exercise a real interaction (`click`/`invoke`), capture a screenshot, and inspect the resulting PNG and offline `report.html` / `results.json`.
  - Run `bash tests/check-all.sh` end-to-end.
- **Evidence:** Save the `rig-verify` offline report (`report.html`, `results.json`, PNG captures) and command summary under `.scratch/ai-coding-tools/verification/04-monorepo-scaffolding-and-desktop-egui/<run-id>/`. Record any unavailable live-display checks explicitly.

## Manual verification

1. [x] From a temporary directory, run `rig new demo-mono` and inspect the created tree to confirm `Cargo.toml`, `.gitignore`, `AGENTS.md`, `GLOSSARY-MAP.md` (with `workspace` / `rig:workspace` row), `apps/`, `.scratch/_feedback/`, and `.scratch/workspace/` starter files (`roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, `issues/archive/`) all exist.
2. [x] Inside `demo-mono`, run `rig add app --desktop-egui audio-lab` and `rig add app --desktop-egui notes-app`; inspect root `Cargo.toml` and confirm both `"apps/audio-lab"` and `"apps/notes-app"` appear in `members` while `rig-bridge`, `eframe`, and `serde_json` appear only once in `[workspace.dependencies]`, and both apps appear in `GLOSSARY-MAP.md` with `App-type: rig:desktop-egui`.
3. [x] Inside `demo-mono`, run `cargo build --workspace` and confirm both scaffolded apps compile cleanly.
4. [x] Edge case: Inside `demo-mono`, run `rig add app --desktop-egui workspace` and `rig add app --desktop-egui audio-lab` (duplicate); confirm both fail with clear error messages and leave `Cargo.toml`, `GLOSSARY-MAP.md`, and `apps/` unmodified.
5. [x] From the `ai-coding-tools` root, run `bash tests/check-all.sh` and confirm all workspace, skill integration, and Wayland/headless checks pass.

## Evidence

- **Red/green test-first cycle:**
  - Added CLI integration tests in `tools/rig/tests/cli.rs` (`new_creates_empty_monorepo_and_refuses_non_empty_target`, `add_app_desktop_egui_scaffolds_first_and_second_apps_and_rejects_invalid`, `add_app_respects_rig_bridge_path_override`, and subcommand `--help` checks).
  - Confirmed red with `cargo test --locked --manifest-path tools/Cargo.toml -p rig`: 4 new/updated tests failed (`rig new` exited `2` with `not yet implemented`; `rig --help` lacked `add app`).
  - Renamed `rig-bridge` feature/module `desktop` → `desktop-egui` (`rig_bridge::desktop_egui`), implemented `tools/rig/src/scaffold.rs` and wired `rig new` / `rig add app` in `tools/rig/src/main.rs`, and updated `egui-demo`, skills, docs, and integration tests.
  - Confirmed green: all 10 `rig` tests (2 unit + 8 CLI integration) and all workspace tests pass.
- **Workspace, dependency, and skill checks:**
  - `cargo fmt --check --manifest-path tools/Cargo.toml` — passed.
  - `cargo clippy --locked --manifest-path tools/Cargo.toml --all-targets --all-features -- -D warnings` — passed (0 warnings).
  - `cargo test --locked --manifest-path tools/Cargo.toml --all-features` — passed (`rig`: 10, `rig-bridge`: 5, `rig-verify`: 13).
  - `cargo tree --locked --manifest-path tools/Cargo.toml -p rig-bridge` — confirmed GUI-free (`serde` + `serde_json` only); `--features desktop-egui` pulls in `egui v0.31.1`.
  - `bash tests/integration/global.sh` and `bash tests/integration/verification.sh tools/rig-verify` — passed (including `rig:desktop-egui`, `rig:workspace`, and regression guards against legacy `rig:desktop` / `features = ["desktop"]`).
  - `bash tests/check-all.sh` — passed end-to-end (format, clippy, workspace tests, examples, `egui-demo`, `rig-bridge` tree check, reproducible `rig-verify` release build, bootstrap install/signature/rollback, skill integration tests, live nested `niri` Wayland suites, and headless `labwc` suite).
- **Live real-target verification (`rig-verify start --desktop`):**
  - Scaffolded a disposable two-app monorepo (`rig new smoke-repo`, `rig add app --desktop-egui hello-app`, `rig add app --desktop-egui second-app`); built (`cargo build --workspace --offline`) and tested (`cargo test --workspace --offline`, 2 passed) cleanly with zero warnings.
  - Ran `rig-verify start --desktop` against the compiled `hello-app` binary on a private nested `niri` Wayland display:
    - Report: [report.html](../../verification/04-monorepo-scaffolding-and-desktop-egui/1798590854875-be69d48e26/report.html)
    - Results: [results.json](../../verification/04-monorepo-scaffolding-and-desktop-egui/1798590854875-be69d48e26/results.json) (`status: passed`, `startup_ms: 83`, hardware `Mesa Intel(R) Graphics (RPL-S)`).
    - Verified `inspect` (`main`, `main.count`, `main.increment`), physical pointer `click main.increment` (`count: 1`, `revision: 1`), and protocol `invoke main.increment` (`count: 2`, `revision: 2`).
    - Inspected captures: [6.png](../../verification/04-monorepo-scaffolding-and-desktop-egui/1798590854875-be69d48e26/6.png) ("Initial state": clean layout showing `Hello App`, `0`, and `Increment` button with no clipping or overlap) and [17.png](../../verification/04-monorepo-scaffolding-and-desktop-egui/1798590854875-be69d48e26/17.png) ("After click and invoke": cleanly rendered updated state `1`; logged pre-existing 1-frame capture lag after `invoke` in [01-capture-lag-after-invoke.md](../../../_feedback/01-capture-lag-after-invoke.md)).
- **Independent review:**
  - Mode: fresh read-only subagent (`$review`), round 1.
  - Verdict: **PASS** (zero blocking defects; one optional non-blocking note on hand-edited `Cargo.toml` inline-comment / `[[...]]` edge cases; confirmed pre-existing capture lag note).
- **Acceptance:**
  - Accepted by user; all acceptance criteria and manual verification steps marked done and ticket archived under `issues/archive/`.
