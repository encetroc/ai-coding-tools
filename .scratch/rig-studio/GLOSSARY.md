# Glossary — rig-studio

- **Repo tab:** A top-level tab in `rig-studio` representing one `rig`-compatible monorepo resolved upward from the launch directory via `GLOSSARY-MAP.md` (or `.git` root).
- **App view:** A per-app workspace inside a repo tab (corresponding to a row in `GLOSSARY-MAP.md`) that organizes that app's `roadmap.md`, `inbox.md`, `GLOSSARY.md`, `issues/` (active and archived), and `verification/` runs.
- **Single-instance handoff:** Forwarding a newly launched `rig-studio` invocation's resolved repo path to an already-running `rig-studio` process over a per-user Unix socket so it adds or focuses a repo tab instead of opening a second window.
