# AI coding tools

Six agent skills and [devcheck](tools/devcheck/README.md), a CLI for testing programs and GUIs and generating offline evidence. Install either independently.

## Install for all projects

```sh
git clone https://github.com/encetroc/ai-coding-tools.git
cd ai-coding-tools
./install all -g
```

Use `./install skills --global` for skills alone or `./install devcheck` for the CLI alone. Global installation creates one symlink per skill in `~/.agents/skills/`, shared by Codex and Antigravity CLI (agy) under the same home directory. Keep this trusted checkout in place. Edits and pulls change the linked skills immediately. Start a fresh agent session to pick up updates. Rebuild devcheck after changes to its source.

Existing skill directories require `--replace` to switch to links, even for identical copies. The installer backs them up first. It refuses to overwrite unrelated symlinks.

## Install skills for one project

Run `./install skills -f ../your-project` for independent copies, or install both with `./install all -f ../your-project`. Replace the example folder with an existing project. Relative paths start at your current directory. From inside a project, use `~/ai-coding-tools/install skills -f .` if you cloned into your home directory.

**Skills** use Bash and standard Linux file utilities. In project mode the installer copies the six directories to `PROJECT/.agents/skills/`. No Rust, Bun or network connection is needed. Restart your agent session to discover the skills. These are ordinary project files that can be committed. Rerunning skips identical copies and stops on conflicts. Use `--replace` to back up differing directories under `~/.local/state/ai-coding-tools/` before replacing them. Unrelated skills stay in place.

**Devcheck** builds from this checkout using Cargo and the lockfile. Use Linux x86-64 (CachyOS / Wayland with `niri` or `labwc` and `wayland-utils`) with a Rust toolchain and native build tools. The first build may download dependencies. Run as your normal user. The CLI installs once per user in `~/.local/bin` and works across projects. An existing unmanaged binary is left alone.

```sh
export PATH="$HOME/.local/bin:$PATH"
devcheck doctor
devcheck doctor --preview
```

`devcheck doctor` checks all capabilities (CLI, visible nested `niri`, headless `labwc`, and GPU/Vulkan) and prints a checklist with `pacman` commands for anything missing. Pass `--json` for machine-readable output. See [devcheck](tools/devcheck/README.md) for private display setup, visual regression tests and reports. To update, pull changes and repeat the desired install command.
## Verification

| Available tools | Behavior | Local evidence |
| --- | --- | --- |
| Project tools only | Run tests and exercise the real target where possible. Record expected and observed results per criterion. | [Markdown report](skills/implement/references/report.md) |
| Compatible devcheck | Also run supported CLI assertions, isolated GUI interactions and captioned captures. | Offline report.html, results.json and assets |

Setup and implementation detect devcheck on PATH or in ~/.local/bin. Install it separately if desired. Compatible versions use CLI 1.x, protocol 1 and evidence 1. If capabilities are missing, the agent continues with available checks and records gaps. Missing required evidence keeps the ticket ready. Both modes leave manual acceptance to you.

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

CLI checks need no display. Use only a verified private display for GUI tests. The default GUI workflow uses a private nested niri Wayland session (with `wayland-utils`, `zwlr_virtual_pointer_v1`, and niri IPC screenshot capture). Keep secrets out of fixtures and reports. Never publish consumer work automatically. Research defaults to a note in chat. For private storage, save it somewhere the agent cannot read.


## Local tests

Run `bash tests/integration/global.sh` to test global links in a temporary home. Run `bash tests/integration/verification.sh` for the standalone rehearsal. After building devcheck, run `bash tests/integration/verification.sh tools/devcheck` to exercise the CLI integration. Both use a disposable project and require Git and Python 3. They exercise installation and a sample ticket without invoking an agent.

Run `cargo test --locked --manifest-path tools/devcheck/Cargo.toml` for the Rust tests.
