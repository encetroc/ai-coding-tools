# Glossary — ai-coding-tools

- **devcheck**: Local Linux CLI for verifying CLI and GUI programs on private displays, running doctor checks, scaffolding apps (`devcheck new`), and launching `devexplorer` (`devcheck explore`).
- **devprotocol**: Reusable Rust library implementing `devcheck` semantic protocol 1, split into a stack-agnostic core (`p-core`) and optional stack adapters (starting with `p-egui`).
- **devexplorer**: Standalone, single-instance, multi-tab `egui` desktop app (launched via `devcheck explore`) for viewing and interacting with monorepo roadmaps, inboxes, tickets, verification reports, and agent feedback.
- **Stack profile**: Global, reusable set of conventions, review checklists, verification rules, and scaffold templates for a specific tech stack (starting with `wayland-egui`), referenced by app entries in `GLOSSARY-MAP.md`.
- **Feedback inbox**: Local structured log (`.scratch/_feedback/`) where AI agents record concrete gaps, bugs, or workarounds hit in `devcheck`, `devprotocol`, scaffolding, or skills for later triage.
