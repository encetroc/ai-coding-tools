# rig

Six agent skills and the `rig` Rust verification & toolchain workspace ([rig](crates/rig/), [rig-verify](crates/rig-verify/README.md), and [rig-bridge](crates/rig-bridge/)), starting with the `rig:desktop-egui` stack (Rust + Wayland + `egui`/`eframe`). Install skills and binaries together or independently.

## Architecture (root Cargo workspace)

- **`rig`** (`crates/rig/`): Toolchain utility CLI owning system diagnostics (`rig doctor`), skill installation (`rig skills`), monorepo & app scaffolding (`rig new <repo>`, `rig add app --desktop-egui <app>`), local updates/migrations/cleanup (`rig update`, `rig migrate`, `rig cleanup`), and the planned `rig studio` entry point.
- **`rig-verify`** (`crates/rig-verify/`): Standalone Linux verification **client** CLI organized into `core` (session lifecycle, protocol 1 client, assertions, offline reports, visual diffs) and stack backends (starting with `desktop`: nested `niri` / headless `labwc`).
- **`rig-bridge`** (`crates/rig-bridge/`): Reusable app-side verification **server** library crate organized into `core` (zero GUI dependencies, no-op unless test env vars are set) and feature-gated toolkit adapters (starting with `--features desktop-egui` for `egui`/`eframe`).
- **`demo`** (`apps/demo/`): Reference `rig:desktop-egui` app used by the nested Wayland (`niri`) and headless (`labwc`) verification suites.

## Install for all projects

```sh
git clone https://github.com/encetroc/rig.git
cd rig
./install all -g
```

Use `./install skills --global` for skills alone or `./install tools` for `rig` and `rig-verify` alone. Global installation creates one symlink per skill in `~/.agents/skills/`, shared by Codex and Antigravity CLI (`agy`) under the same home directory. Keep this trusted checkout in place. Edits and pulls change the linked skills immediately. Start a fresh agent session to pick up updates.

Existing skill directories require `--replace` to switch to links, even for identical copies. The installer backs them up first. It refuses to overwrite unrelated symlinks.

## Install skills for one project

Run `./install skills -f ../your-project` (or `rig skills -f ../your-project` once `rig` is installed) for independent copies, or install everything with `./install all -f ../your-project`. Replace the example folder with an existing project. Relative paths start at your current directory. From inside a project, use `~/rig/install skills -f .` if you cloned into your home directory.

**Skills** use Bash and standard Linux file utilities (or `rig skills`). In project mode the installer copies the six directories to `PROJECT/.agents/skills/`. No Rust, Bun or network connection is needed for `./install skills`. Restart your agent session to discover the skills. These are ordinary project files that can be committed. Rerunning skips identical copies and stops on conflicts. Use `--replace` to back up differing directories under `~/.local/state/rig/` before replacing them. Unrelated skills stay in place.

**`rig` & `rig-verify`** build directly from the root Cargo workspace using Cargo and `Cargo.lock`, and install atomically as plain executables in `~/.local/bin` (without retaining previous versioned binaries or `.previous` symlinks). Use Linux x86-64 (CachyOS / Wayland with `niri` or `labwc` and `wayland-utils`) with a Rust toolchain and native build tools. The first build may download dependencies. Run as your normal user. Both binaries install once per user in `~/.local/bin` and work across projects.

```sh
export PATH="$HOME/.local/bin:$PATH"
rig --version
rig-verify --version
rig doctor
rig doctor --preview
```

`rig doctor` checks all capabilities (CLI, visible nested `niri`, headless `labwc`, GPU/Vulkan, and skill status) and prints a checklist with `pacman` commands for anything missing. Pass `--json` for machine-readable output or `--desktop` / `--wayland` / `--headless` to check a specific backend. See [rig-verify](crates/rig-verify/README.md) for private display setup, visual regression tests and reports.

To update after pulling or committing changes, run `rig update` from any directory (rebuilds and atomically installs `rig` and `rig-verify` from the saved checkout path in `~/.local/state/rig/source` and refreshes `~/.agents/skills` symlinks). Use `rig cleanup [--dry-run]` to remove legacy `devcheck*` binaries, old versioned `rig-verify-*` files / `.previous` symlinks, skill backups, and legacy state directories. Use `rig migrate [PROJECT_DIR] [--apply]` to check and mechanically update older repos (`rig:desktop` → `rig:desktop-egui`, `features = ["desktop"]` → `["desktop-egui"]`, `rig_bridge::desktop::` → `rig_bridge::desktop_egui::`, missing `.scratch/` directories, and legacy `devcheck`/`devprotocol` references).

## Verification

| Available tools | Behavior | Local evidence |
| --- | --- | --- |
| Project tools only | Run tests and exercise the real target where possible. Record expected and observed results per criterion. | [Markdown report](skills/implement/references/report.md) |
| Compatible `rig-verify` | Also run supported CLI assertions, isolated GUI interactions and captioned captures. | Offline `report.html`, `results.json` and assets |

Setup and implementation detect the verification client on PATH or in `~/.local/bin`. Compatible versions use CLI 1.x, protocol 1 and evidence 1. If capabilities are missing, the agent continues with available checks and records gaps. Missing required evidence keeps the ticket ready. Both modes leave manual acceptance to you.

## Workflow

| Skill | When to use it |
| --- | --- |
| [setup](skills/setup/SKILL.md) | Configure shared AGENTS.md instructions, the app map and test guidance. |
| [roadmap](skills/roadmap/SKILL.md) | Set or revise one app's Now, Next and Later outcomes. |
| [ticket](skills/ticket/SKILL.md) | Turn a discussion into one testable change with a manual checklist. |
| [implement](skills/implement/SKILL.md) | Work test-first, check the actual app on a private display and record evidence. |
| [review](skills/review/SKILL.md) | Independently assess a ticket or change and return read-only findings. |
| [research](skills/research/SKILL.md) | Summarize an investigation independently of project planning. |

Use `$setup` in Codex or `/setup` in Antigravity. The same prefixes apply to the other skills. Only ticket is designed for automatic selection. Explicit invocation in Antigravity relies on agent instructions.

Install review alongside implement for automatic review. Implement explicitly delegates to a fresh read-only reviewer after verification, with at most one follow-up. Hosts without delegation use disclosed self-review. You can also invoke `$review` directly with a ticket or diff. Unresolved blockers keep the ticket ready.

Setup ignores only `/.scratch/*/verification/` by default. Roadmaps, glossaries and tickets remain eligible for Git. Review their contents before committing.

For example, start with `$roadmap Audio Lab`. Discuss a change and ask for one ticket. In a fresh session use `$implement .scratch/audio-lab/issues/01-import.md` with the actual ticket path.

Tickets move from **ready** to **verify** after agent checks pass. Run the manual checklist and tell the agent whether to mark the ticket **done** or reopen it. If work diverges from the roadmap, decide which to revise.

## Requirements and privacy

CLI checks need no display. Use only a verified private display for GUI tests. The default `rig:desktop-egui` GUI workflow uses a private nested `niri` Wayland session (with `wayland-utils`, `zwlr_virtual_pointer_v1`, and `niri` IPC screenshot capture) or headless `labwc`. Keep secrets out of fixtures and reports. Never publish consumer work automatically. Research defaults to a note in chat. For private storage, save it somewhere the agent cannot read.

## Developing `rig` itself

This repository uses the same monorepo layout it scaffolds (`Cargo.toml`, `AGENTS.md`, `GLOSSARY-MAP.md`, `crates/`, `apps/`, `.scratch/`):

1. Your installed `~/.local/bin/rig`, `~/.local/bin/rig-verify`, and `~/.agents/skills/*` act as the stable toolchain while working on a ticket inside `~/rig`.
2. During development, verify newly built binaries from `./target/debug/` with `bash tests/check-all.sh` so in-progress edits never break your installed toolchain.
3. After a ticket is accepted and committed, run `rig update` to rebuild `--release`, atomically replace `~/.local/bin/rig` and `~/.local/bin/rig-verify`, and refresh `~/.agents/skills/` symlinks for the next ticket.

## Local tests

Run `bash tests/check-all.sh` from the repository root to execute the full workspace checks (`cargo fmt`, `cargo clippy`, `cargo test --all-features`, `rig-bridge` feature dependency checks, integration tests, and Wayland/headless `demo` suites).

You can also run subsets directly:
- `cargo test --locked --all-features`
- `bash tests/integration/global.sh`
- `bash tests/integration/verification.sh target/debug/rig-verify`
