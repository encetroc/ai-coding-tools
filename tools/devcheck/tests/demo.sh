#!/bin/bash
set -eu
devcheck start --app demo --ticket .scratch/demo/issues/01-counter.md --plan examples/plan.json -- fixtures/egui-demo/target/debug/egui-demo
trap 'devcheck stop || true' EXIT
devcheck wait counter.increment visible true
devcheck inspect --json
devcheck capture "Initial state"
devcheck click counter.increment
devcheck expect counter.value equals 1 --criterion first
devcheck set counter.step 5
devcheck invoke counter.increment
devcheck expect counter.value equals 6 --criterion step
devcheck capture "After changing the step"
devcheck note "The updated count is readable at this window size."
devcheck invoke counter.move
devcheck click counter.increment
devcheck wait counter.value equals 11
devcheck text counter.step 3
devcheck select counter.pin true
devcheck expect counter.pin selected true
devcheck seek counter.timeline 80
devcheck expect counter.timeline equals 80
devcheck capture "Moved window and custom position"
devcheck finish
trap - EXIT
