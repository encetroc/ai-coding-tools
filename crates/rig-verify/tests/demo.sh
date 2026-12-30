#!/bin/bash
set -eu
fixture=${1:-../../target/debug/demo}
rig-verify start --app demo --ticket .scratch/demo/issues/01-counter.md --plan examples/plan.json -- "$fixture"
trap 'rig-verify stop || true' EXIT
rig-verify wait counter.increment visible true
rig-verify inspect --json
rig-verify capture "Initial state"
rig-verify click counter.increment
rig-verify expect counter.value equals 1 --criterion first
rig-verify set counter.step 5
rig-verify invoke counter.increment
rig-verify expect counter.value equals 6 --criterion step
rig-verify capture "After changing the step"
rig-verify note "The updated count is readable at this window size."
rig-verify invoke counter.move
rig-verify click counter.increment
rig-verify wait counter.value equals 11
rig-verify text counter.step 3
rig-verify select counter.pin true
rig-verify expect counter.pin selected true
rig-verify seek counter.timeline 80
rig-verify expect counter.timeline equals 80
rig-verify capture "Moved window and custom position"
rig-verify finish
trap - EXIT
