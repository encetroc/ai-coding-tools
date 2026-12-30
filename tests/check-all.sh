#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)

echo "==> Rust workspace format, clippy, tests, examples, and demo app"
(
    cd "$root"
    cargo fmt --check
    cargo clippy --locked --all-targets --all-features -- -D warnings
    cargo test --locked --all-features
    cargo build --locked --examples -p rig-verify
    cargo build --locked -p rig -p rig-verify -p demo -p rig-studio

    if cargo tree --locked -p rig-bridge | grep -Eq '\b(egui|eframe)\b'; then
        echo "Error: rig-bridge default features must not depend on egui/eframe" >&2
        exit 1
    fi
    if ! cargo tree --locked -p rig-bridge --features desktop-egui | grep -q '\begui\b'; then
        echo "Error: rig-bridge --features desktop-egui must depend on egui" >&2
        exit 1
    fi
)

echo "==> Skill and CLI integration tests"
bash "$root/tests/integration/global.sh"
bash "$root/tests/integration/verification.sh" "$root/target/debug/rig-verify"

if [[ -n "${WAYLAND_DISPLAY:-}" ]] && command -v niri >/dev/null && command -v wayland-info >/dev/null; then
    echo "==> Live Wayland GUI and regression suites"
    (
        cd "$root/crates/rig-verify"
        bash tests/live.sh "$root/target/debug/rig-verify" "$root/target/debug/demo"
        bin="$root/target/debug/rig-verify"
        fixture="$root/target/debug/demo"
        python3 tests/wayland_live.py "$bin" "$fixture"
        python3 tests/wayland_sessions.py "$bin" "$fixture"
        python3 tests/wayland_demo.py "$bin" "$fixture"
    )
else
    echo "==> Skipping live Wayland GUI tests (WAYLAND_DISPLAY, niri, or wayland-info missing)"
fi

if command -v labwc >/dev/null; then
    echo "==> Headless Wayland (labwc) live suite"
    (
        cd "$root/crates/rig-verify"
        python3 tests/wayland_headless.py "$root/target/debug/rig-verify" "$root/target/debug/demo"
    )
else
    echo "==> Skipping headless labwc suite (install labwc to enable --headless)"
fi

echo "==> All checks passed"
