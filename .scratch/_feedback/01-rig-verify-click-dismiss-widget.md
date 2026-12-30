# `rig-verify click` races with self-dismissing confirmation buttons

- **Component:** `crates/rig-verify/src/core/protocol.rs` (`click` observable-effect loop)
- **Observed:** When clicking a button that dismisses itself on the next frame (e.g., an inline confirmation button like `ticket.reopen_confirm`), `EguiBridge` increments `revision` on frame N and removes the widget on frame N+1. If `rig-verify`'s 30 ms poll queries after frame N+1 has painted, `get` returns `{"id": "...", "state": "absent"}` without `revision`, causing `click` to time out with `click had no observable effect` even though the click succeeded and mutated state.
- **Suggested fix:** In `crates/rig-verify/src/core/protocol.rs`, treat a transition from present to `state == "absent"` (or preserve last activation revision in `rig-bridge` for absent widgets) as an observable click effect, or allow `rig-bridge` to include `revision` on `Node::absent(id)` when a revision has been recorded.
