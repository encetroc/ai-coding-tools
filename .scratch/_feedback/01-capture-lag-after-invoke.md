# Feedback — `rig-verify capture` after `invoke` can show previous frame

- **Observed during:** Ticket 04 live verification of scaffolded `hello-app` (`rig-verify start --desktop`, run `1798590854875-be69d48e26`).
- **Behavior:** After `click main.increment` (`count` = 1) and `invoke main.increment` (`expect main.count equals 2` passed), the immediately following `rig-verify capture "After click and invoke"` (`17.png`) rendered `1` instead of `2`.
- **Likely cause:** `EguiBridge::finish_frame` replies to `invoke` before `eframe` swaps/commits the new Wayland buffer, so a `capture` immediately after `invoke` can grab the previously committed swapchain frame if the compositor hasn't presented the fresh buffer yet.
- **Suggested follow-up:** Consider synchronizing `capture` or delaying `invoke` completion / requesting a post-present frame boundary in `rig-bridge` / `rig-verify` when visual accuracy immediately after protocol mutations is required.
