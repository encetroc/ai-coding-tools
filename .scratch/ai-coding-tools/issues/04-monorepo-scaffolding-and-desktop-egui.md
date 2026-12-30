---
id: 04
app: ai-coding-tools
status: ready
outcome: monorepo-scaffolding-and-desktop-egui
blocked_by: []
---

# 04 — Monorepo scaffolding (`rig new` / `rig add app`) & `desktop-egui` alignment

- **App:** `ai-coding-tools` (`rig`)
- **Status:** `ready`
- **Blockers:** none
- **Roadmap link:** [Monorepo-aware scaffolding (`rig new` & `rig add app`)](../roadmap.md#monorepo-aware-scaffolding-rig-new--rig-add-app) — delivers the **Now** milestone for bootstrapping Rust monorepos, scaffolding `desktop-egui` apps under `apps/`, and aligning toolkit naming across `rig-bridge`, `rig`, and skills.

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

- [ ] `rig-bridge` exposes `features = ["desktop-egui"]` and `rig_bridge::desktop_egui` (default features remain GUI-free, confirmed via `cargo tree -p rig-bridge`); `egui-demo`, tests, skills (`skills/{setup,ticket,implement,review}/SKILL.md`), and docs use `desktop-egui` / `rig:desktop-egui` cleanly, while `rig-verify --desktop` continues to work unchanged.
- [ ] `rig new <repo_name>` creates a valid empty monorepo with workspace `Cargo.toml`, `.gitignore`, `AGENTS.md`, `GLOSSARY-MAP.md` (`workspace` row with `App-type: rig:workspace`), `apps/`, `.scratch/_feedback/`, and `.scratch/workspace/` starter templates, and refuses to overwrite an existing non-empty target directory.
- [ ] `rig add app --desktop-egui <app_name>` inside a workspace creates `apps/<app_name>/`, adds `"apps/<app_name>"` to `[workspace].members`, inserts `rig-bridge` (local path) + `eframe` + `serde_json` into `[workspace.dependencies]` without duplicating them when a second app is added, appends the `rig:desktop-egui` row to `GLOSSARY-MAP.md`, and creates `.scratch/<app_name>/` starter templates.
- [ ] `rig add app` rejects reserved names (`workspace`), invalid crate/slug names, duplicate apps, or invocations outside a workspace with clear non-zero errors and no partial writes.
- [ ] A freshly scaffolded monorepo with two apps (`rig new demo && cd demo && rig add app --desktop-egui app-one && rig add app --desktop-egui app-two`) builds cleanly with `cargo build --workspace` and `app-one` passes a live `rig-verify start --desktop` check (inspect + interaction + screenshot capture).
- [ ] `bash tests/check-all.sh` passes cleanly across the workspace, skill integration tests, and Wayland/headless suites.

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

1. [ ] From a temporary directory, run `rig new demo-mono` and inspect the created tree to confirm `Cargo.toml`, `.gitignore`, `AGENTS.md`, `GLOSSARY-MAP.md` (with `workspace` / `rig:workspace` row), `apps/`, `.scratch/_feedback/`, and `.scratch/workspace/` starter files (`roadmap.md`, `GLOSSARY.md`, `inbox.md`, `issues/`, `issues/archive/`) all exist.
2. [ ] Inside `demo-mono`, run `rig add app --desktop-egui audio-lab` and `rig add app --desktop-egui notes-app`; inspect root `Cargo.toml` and confirm both `"apps/audio-lab"` and `"apps/notes-app"` appear in `members` while `rig-bridge`, `eframe`, and `serde_json` appear only once in `[workspace.dependencies]`, and both apps appear in `GLOSSARY-MAP.md` with `App-type: rig:desktop-egui`.
3. [ ] Inside `demo-mono`, run `cargo build --workspace` and confirm both scaffolded apps compile cleanly.
4. [ ] Edge case: Inside `demo-mono`, run `rig add app --desktop-egui workspace` and `rig add app --desktop-egui audio-lab` (duplicate); confirm both fail with clear error messages and leave `Cargo.toml`, `GLOSSARY-MAP.md`, and `apps/` unmodified.
5. [ ] From the `ai-coding-tools` root, run `bash tests/check-all.sh` and confirm all workspace, skill integration, and Wayland/headless checks pass.

## Evidence

_Pending implementation._
