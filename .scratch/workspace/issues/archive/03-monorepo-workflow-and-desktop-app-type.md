---
id: 03
app: ai-coding-tools
status: done
outcome: monorepo-workflow-and-desktop-app-type
blocked_by: []
---

# 03 — Lightweight monorepo workflow & `desktop` app-type

- **App:** `ai-coding-tools` (`rig`)
- **Status:** `done`
- **Blockers:** none
- **Roadmap link:** [Lightweight monorepo workflow & global `desktop` stack profile](../../roadmap.md#done) — delivers the **Now** milestone with the user-approved refinement to name the column/concept `app-type` (instead of `stack`) and keep `desktop` guidance lightweight inside the skills without separate per-app-type files yet.

## Current behavior

- The planning and verification skills (`setup`, `ticket`, `implement`, `review`) do not define YAML ticket frontmatter, `issues/archive/` separation, `1 ticket = 1 commit` closeout rhythm, per-app `inbox.md`, minimal monorepo shared-crate hygiene rules in `AGENTS.md`, or the `.scratch/_feedback/` agent feedback inbox.
- [GLOSSARY-MAP.md](../../../../GLOSSARY-MAP.md) uses a `Stack` column rather than `App-type`, and the skills have no `desktop` app-type conventions, verification rules, or `desktop`-specific review checklist.
- The skills (`setup`, `ticket`, `implement`) and [tests/integration/verification.sh](../../../../tests/integration/verification.sh) still contain legacy `devcheck` references instead of `rig-verify` / `rig doctor`.

## Desired outcome

Update `skills/setup/SKILL.md`, `skills/ticket/SKILL.md`, `skills/implement/SKILL.md`, `skills/review/SKILL.md`, repo `GLOSSARY-MAP.md`, and integration tests to establish the lightweight monorepo workflow and `desktop` app-type guidance:

1. **Minimal YAML ticket frontmatter:**
   - Standardize ticket frontmatter in `ticket` and `implement` on `id`, `app`, `status`, `outcome`, and `blocked_by`.
2. **Active `issues/` vs. `issues/archive/` & closeout rhythm:**
   - Active tickets live in `.scratch/<app>/issues/`; accepted `done` tickets move to `.scratch/<app>/issues/archive/`, which agents ignore by default unless explicitly asked.
   - Document the `1 ticket = 1 commit` closeout rhythm (user-driven; agents still never auto-commit or accept tickets).
3. **Per-app `inbox.md`:**
   - Support a lightweight `.scratch/<app>/inbox.md` for quick bug/idea capture before promoting selected items into full tickets via `ticket`.
4. **Shared crate hygiene in `AGENTS.md`:**
   - Update `setup`'s `AGENTS.md` template to guide a single shared crate per monorepo organized into domain modules by agents, with minimal library hygiene rules (no separate planning tracker or manual consumer lists).
5. **Agent feedback inbox (`.scratch/_feedback/`):**
   - Document `.scratch/_feedback/` in `setup` / `implement` / `review` so agents log real gaps, bugs, or workarounds hit in `rig`, `rig-verify`, `rig-bridge`, scaffolding, or skills without derailing the active ticket.
   - Keep `.scratch/_feedback/` committable (not ignored like `/.scratch/*/verification/`).
6. **`App-type` in `GLOSSARY-MAP.md` & lightweight `desktop` guidance:**
   - Use an `App-type` column (instead of `Stack`) in `GLOSSARY-MAP.md` (including updating this repo's `GLOSSARY-MAP.md`).
   - Include lightweight `desktop` app-type guidance directly in the skills (no separate file per app-type yet):
     - Blessed libraries: Rust + Wayland + `egui`/`eframe` + `rig-bridge` (`features = ["desktop"]`).
     - Verification rules: private Wayland display via `rig-verify start`, stable widget IDs/accessible names, screenshot capture & inspection, never touch the user's desktop.
     - `desktop`-specific review checklist in `review` (layout/state/focus/repaint traps, accessibility IDs, Wayland isolation, real pointer `click` vs `invoke` discipline).
7. **`rig-verify` / `rig` skill alignment:**
   - Replace stale `devcheck` references in `setup`, `ticket`, `implement`, and `tests/integration/verification.sh` with `rig-verify` (and `rig doctor` where appropriate), keeping skill frontmatter and `openai.yaml` invariants intact.

## Decisions & scope exclusions

- **Terminology:** Use `app-type` (column header `App-type`) instead of `stack` for the app classification in `GLOSSARY-MAP.md` and skills.
- **No separate file per app-type yet:** Keep `desktop` guidance concise and inline (or in existing skill files) rather than introducing a new global profile directory or installer mechanism; defer multi-file app-type profiles until a second app-type (`game`, `web`, …) exists.
- **Files remain the source of truth:** No database, no auto-committing, no agent self-acceptance of tickets.
- **Out of scope:** Implementing `rig new`, `rig-studio`, `rig update`, `rig migrate`, changing `rig-verify` protocol 1 / evidence 1, or archiving existing tickets in this repo unless explicitly requested.

## Acceptance criteria

- [x] `skills/setup/SKILL.md` specifies the `App-type` column in `GLOSSARY-MAP.md`, minimal `AGENTS.md` shared-crate hygiene rules (one shared crate organized by domain modules, no manual consumer lists), `issues/` vs. `issues/archive/`, `1 ticket = 1 commit` rhythm, `inbox.md`, `.scratch/_feedback/`, and `rig-verify` / `rig doctor` discovery.
- [x] `skills/ticket/SKILL.md` requires minimal YAML frontmatter (`id`, `app`, `status`, `outcome`, `blocked_by`), documents promoting items from `inbox.md`, ignores `issues/archive/` by default, resolves `App-type` from `GLOSSARY-MAP.md`, and uses `rig-verify` terminology.
- [x] `skills/implement/SKILL.md` reads YAML frontmatter, ignores `issues/archive/` by default, applies `desktop` app-type conventions and verification rules when `App-type` is `desktop`, logs tooling/skill gaps to `.scratch/_feedback/`, and uses `rig-verify` (no stale `devcheck` references).
- [x] `skills/review/SKILL.md` resolves `App-type` from `GLOSSARY-MAP.md`, applies the concise `desktop`-specific review checklist when `App-type` is `desktop`, ignores `issues/archive/` by default, and supports logging tooling/skill gaps to `.scratch/_feedback/` (or reporting them read-only in findings).
- [x] Root [GLOSSARY-MAP.md](../../../../GLOSSARY-MAP.md) uses `App-type` instead of `Stack`.
- [x] No stale `devcheck` references remain in `skills/{setup,ticket,implement,review}/SKILL.md`.
- [x] [tests/integration/verification.sh](../../../../tests/integration/verification.sh), [tests/integration/global.sh](../../../../tests/integration/global.sh), and `bash tests/check-all.sh` are updated to verify the new skill contracts (frontmatter, `issues/archive/`, `inbox.md`, `_feedback/`, `App-type`, `desktop` guidance, `rig-verify` naming) and pass cleanly.

**First behavior to test:** Updating [tests/integration/verification.sh](../../../../tests/integration/verification.sh) to assert the updated skill contracts (`App-type`, `issues/archive/`, `inbox.md`, `_feedback/`, YAML frontmatter fields, `desktop` guidance, and `rig-verify` instead of `devcheck`) fails against the current `skills/*/SKILL.md` files before editing them.

## Agent verification plan

- **First expected failure:** Running `bash tests/integration/verification.sh tools/rig-verify` after adding assertions for the new workflow contracts (`App-type`, `issues/archive/`, `inbox.md`, `_feedback/`, frontmatter, `desktop` checklist, `rig-verify`) fails because the current skills lack these rules and still reference `devcheck`.
- **CLI & skill integration checks (no display required):**
  - Run `bash tests/integration/global.sh` and `bash tests/integration/verification.sh tools/rig-verify` against a fresh consumer repo layout including `GLOSSARY-MAP.md` with `App-type`, YAML frontmatter ticket, `issues/archive/`, `inbox.md`, and `.scratch/_feedback/` (confirming `.scratch/_feedback/` is not git-ignored while `/.scratch/*/verification/` is).
  - Verify `skills/*/agents/openai.yaml` and `SKILL.md` frontmatter invariants still hold and `grep -rn 'devcheck' skills/` returns zero matches.
  - Run `bash tests/check-all.sh` (all Rust workspace checks, reproducible release, bootstrap, skill integration tests, and Wayland/headless suites where available).
- **Evidence:** Save `rig-verify` run output or Markdown verification report under `.scratch/ai-coding-tools/verification/03-monorepo-workflow-and-desktop-app-type/<run-id>/` with red/green observations and command outputs.

## Manual verification

1. [ ] Inspect [skills/setup/SKILL.md](../../../../skills/setup/SKILL.md), [skills/ticket/SKILL.md](../../../../skills/ticket/SKILL.md), [skills/implement/SKILL.md](../../../../skills/implement/SKILL.md), and [skills/review/SKILL.md](../../../../skills/review/SKILL.md) and confirm the wording is concise, clear, and covers frontmatter, `issues/archive/`, `1 ticket = 1 commit`, `inbox.md`, shared-crate hygiene, `.scratch/_feedback/`, and `desktop` app-type guidance without separate per-app-type files.
2. [ ] Inspect [GLOSSARY-MAP.md](../../../../GLOSSARY-MAP.md) and confirm the column is named `App-type` and the row accurately describes `ai-coding-tools`.
3. [ ] Run `./install skills -g --replace` (or `rig skills -g --replace`) and confirm the updated skills are installed cleanly into `~/.agents/skills/`.
4. [ ] Edge case: In a temporary Git repo configured with `/.scratch/*/verification/` in `.gitignore`, verify `git check-ignore` ignores `.scratch/app/verification/run/report.html` while allowing `.scratch/_feedback/01-gap.md`, `.scratch/app/inbox.md`, and `.scratch/app/issues/archive/01-done.md` to be tracked.
5. [ ] Run `bash tests/check-all.sh` and confirm all checks pass.

## Evidence

- **Red / green TDD observations:**
  - Red phase: After adding contract assertions (`App-type`, `issues/archive/`, `inbox.md`, `_feedback/`, YAML frontmatter fields, `desktop` guidance, `rig-verify` instead of `devcheck`, and `.gitignore` tracking checks) to `tests/integration/verification.sh` and `tests/integration/global.sh`, both failed with exit code `1` against the unmodified skills and `GLOSSARY-MAP.md` (`Unexpected legacy devcheck reference in skills/` and missing `| App-type |`).
  - Green phase: After updating `GLOSSARY-MAP.md` and `skills/{setup,ticket,implement,review}/SKILL.md`, all contract checks passed cleanly.
- **CLI, skill integration, and full workspace checks (all passed):**
  - `bash tests/integration/global.sh` — passed (exit `0`).
  - `bash tests/integration/verification.sh tools/rig-verify` — passed (exit `0`), confirming fresh consumer repo layout (`App-type` in `GLOSSARY-MAP.md`, YAML frontmatter ticket, `inbox.md`, `issues/archive/`, `.scratch/_feedback/` committable while `/.scratch/*/verification/` is git-ignored).
  - `bash tests/integration/verification.sh` (basic mode without `rig-verify` on `PATH`) — passed (exit `0`).
  - `grep -rn 'devcheck' skills/` — returned zero matches.
  - `bash tests/check-all.sh` — passed (exit `0`), covering Rust workspace `cargo fmt --check`, `cargo clippy --locked --all-targets --all-features -- -D warnings`, `cargo test --locked --all-features`, `rig-bridge` feature dependency checks, reproducible `rig-verify` release build, bootstrap install/signature/rollback, `global.sh`, `verification.sh`, live Wayland (`niri`) suites, and headless (`labwc`) suite.
- **Offline `rig-verify` evidence run (`2985380`):**
  - Command: `./tools/target/debug/rig-verify run --app ai-coding-tools --ticket .scratch/ai-coding-tools/issues/03-monorepo-workflow-and-desktop-app-type.md --plan <plan.json> --criterion contracts -- bash tests/integration/verification.sh tools/rig-verify`
  - Report: [report.html](../../verification/03-monorepo-workflow-and-desktop-app-type/1798588218552-2dea2ef190/report.html)
  - Results: [results.json](../../verification/03-monorepo-workflow-and-desktop-app-type/1798588218552-2dea2ef190/results.json)
- **Independent review:**
  - Mode: fresh read-only subagent (`research`) invoking `$review` (1 round).
  - Verdict: **PASS** (0 blocking defects).
  - Non-blocking tooling feedback noted by reviewer: `rig-verify`'s generated `report.html` still stamps `<header>DEVCHECK / ...` (out of scope for ticket 03; candidate entry for `.scratch/_feedback/`).
- **Gaps / limitations:**
  - Live Wayland (`niri`) and headless (`labwc`) suites in `tests/check-all.sh` require host Wayland runtime access outside the sandbox (verified in full outside sandbox).
  - Accepted as `done` and archived by user on 2026-12-30 (manual checks waived by user).
