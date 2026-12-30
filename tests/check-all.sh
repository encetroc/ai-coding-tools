#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)

echo "==> Rust workspace format, clippy, tests, examples, and egui-demo fixture"
(
    cd "$root/tools"
    cargo fmt --check
    cargo clippy --locked --all-targets --all-features -- -D warnings
    cargo test --locked --all-features
    cargo build --locked --examples -p rig-verify
    cargo build --locked -p rig -p rig-verify -p egui-demo

    if cargo tree --locked -p rig-bridge | grep -Eq '\b(egui|eframe)\b'; then
        echo "Error: rig-bridge default features must not depend on egui/eframe" >&2
        exit 1
    fi
    if ! cargo tree --locked -p rig-bridge --features desktop-egui | grep -q '\begui\b'; then
        echo "Error: rig-bridge --features desktop-egui must depend on egui" >&2
        exit 1
    fi
)

echo "==> Reproducible release build check (rig-verify)"
(
    cd "$root/tools/rig-verify"
    scripts/release
    sum1=$(cut -d' ' -f1 dist/rig-verify-1.0.0-linux-x86_64.sha256)
    CARGO_TARGET_DIR="$root/tools/target/reproduce" scripts/release
    sum2=$(cut -d' ' -f1 dist/rig-verify-1.0.0-linux-x86_64.sha256)
    rm -rf "$root/tools/target/reproduce"
    if [[ "$sum1" != "$sum2" ]]; then
        echo "Reproducibility mismatch: $sum1 != $sum2" >&2
        exit 1
    fi
    echo "Reproducible SHA-256 verified: $sum1"
)

echo "==> Bootstrap install, signature verification, and rollback"
(cd "$root/tools/rig-verify" && bash tests/bootstrap.sh)

echo "==> Skill and CLI integration tests"
bash "$root/tests/integration/global.sh"
bash "$root/tests/integration/verification.sh" "$root/tools/rig-verify"

if [[ -n "${WAYLAND_DISPLAY:-}" ]] && command -v niri >/dev/null && command -v wayland-info >/dev/null; then
    echo "==> Live Wayland GUI and regression suites"
    (
        cd "$root/tools/rig-verify"
        bash tests/live.sh
        bin="$root/tools/target/debug/rig-verify"
        fixture="$root/tools/target/debug/egui-demo"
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
        cd "$root/tools/rig-verify"
        python3 tests/wayland_headless.py "$root/tools/target/debug/rig-verify" "$root/tools/target/debug/egui-demo"
    )
else
    echo "==> Skipping headless labwc suite (install labwc to enable --headless)"
fi

echo "==> All checks passed"
