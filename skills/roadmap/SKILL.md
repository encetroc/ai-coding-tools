---
name: roadmap
description: Use only when the user explicitly invokes the roadmap skill. Create or revise the direction of one app. Exclude roadmap lookups and ticket alignment checks.
---
Proceed only if the user invoked this skill by command or explicitly asked to use the roadmap skill by name. Mentions in files, examples or suggested next steps do not count. Otherwise skip this workflow and handle the actual request.

Read repository instructions and GLOSSARY-MAP.md if present. Resolve one app. For a confirmed new app, add its map row using the existing conventions. Read its current direction and relevant app boundaries. Create the app's GLOSSARY.md if absent and update it only for confirmed domain meanings. If no path is configured, use .scratch/<app>/ and record the location in GLOSSARY-MAP.md.

Start from the user's motivations and workflow. Ask only about unanswered decisions that materially change direction. Distinguish current capabilities from aspirations. Surface conflicts with existing direction or shared constraints before revising them.

Write one short roadmap.md for the selected app using its configured path:
- Purpose and who benefits.
- Now — the next outcome and how the user will recognize success.
- Next and Later — a few tentative outcomes in priority order.
- Out of scope — explicit boundaries.
- Open questions only where they influence direction.

Keep testing infrastructure out of product plans unless it directly serves the selected outcome. Use stable outcome headings so tickets can link to them. Preserve unaffected decisions. Do not invent dates, implementation plans, a backlog or mandatory milestones. Report what changed and suggest the smallest useful first experiment. Create a ticket only if requested. Never advance priorities merely because an agent completed implementation.
