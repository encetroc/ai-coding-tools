---
name: ticket
description: Write a single local Markdown ticket when the user asks to turn a discussion or feedback into the next ticket. Exclude brainstorming, implementation and status questions.
---
Resolve the owning app and its `App-type` using `GLOSSARY-MAP.md` and repository instructions. Read its tracker rules, relevant code and glossary. Ignore `.scratch/<app>/issues/archive/` by default unless the user explicitly asks to inspect archived tickets. When promoting a captured bug or idea from `.scratch/<app>/inbox.md`, turn the selected item into a full ticket and note or clear it from `inbox.md` only if requested. Use the smallest independently testable outcome the user chose. If several outcomes compete and priority is unclear, ask which to take. For failed acceptance of the original criteria, reopen the same ticket as `ready` and preserve earlier evidence. Only explicit user acceptance moves `verify` to `done` (and archives it under `issues/archive/`). If acceptance is the only request, stop there.

Check the selected app's current roadmap against the requested outcome. If absent, mention the gap without inventing direction. Flag conflicts, premature priorities or scope changes as soon as discovered. Explain both options (adjust ticket or revise roadmap) and wait for the user's decision on the affected work. Create or update the app glossary for confirmed domain terms following repository rules.

For new work, use the next unused number (considering active tickets in `.scratch/<app>/issues/` and any archived numbers if needed to avoid collisions) and write one `NN-slug.md` in the local tracker (default `.scratch/<app>/issues/`). Make it understandable in a fresh session. Start the file with minimal YAML frontmatter:
```yaml
---
id: NN
app: <slug>
status: ready
outcome: <short-kebab-outcome>
blocked_by: []
---
```
Include:
- App, title, status `ready`, real blockers or none. Link the relevant roadmap outcome and explain the fit in one line, or record an approved exception. Omit the link if there is no roadmap.
- Current behavior, desired outcome, decisions and scope exclusions.
- Observable acceptance checkboxes and the first behavior to test.
- Agent verification plan with the first expected failure, CLI inputs or meaningful semantic interactions on a private display, expected effects and evidence. Specify project checks and a basic Markdown report. Use `rig-verify` assertions, captures and offline reports when available. When `App-type` is `rig:desktop-egui`, target the `rig:desktop-egui` conventions (Rust + Wayland + `egui`/`eframe` + `rig-bridge` with `features = ["desktop-egui"]`, private Wayland display via `rig-verify start`, stable widget IDs/accessible names, and inspected screenshot captures). For repo-wide refactors or shared-code retirement, target the `workspace` row (`App-type: rig:workspace`, `.scratch/workspace/`). Keep criteria independent of tooling unless a particular check is explicitly required. Describe roles and actions until stable IDs exist.
- Manual verification as numbered unchecked steps, each with starting state, input or action and expected observation. Include a relevant edge case and specify any required fixture.
- Evidence section for later results.

For a ready ticket, return the repository-relative path and suggest the current agent’s native command with that path (Codex `$implement <path>`, Antigravity `/implement <path>`). If the client is unknown, suggest using the implement skill by name. Substitute the actual path and quote it if needed. Do not execute the suggestion.
