#!/usr/bin/env bash
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd -P)

echo "==> Rust format, clippy, tests, examples, and egui fixture"
(
    cd "$root/tools/devcheck"
    cargo fmt --check
    cargo clippy --locked --all-targets -- -D warnings
    cargo test --locked
    cargo build --locked --examples
    cargo build --locked --manifest-path fixtures/egui-demo/Cargo.toml
)

echo "==> Reproducible release build check"
(
    cd "$root/tools/devcheck"
    scripts/release
    sum1=$(cut -d' ' -f1 dist/devcheck-1.0.0-linux-x86_64.sha256)
    CARGO_TARGET_DIR=target/reproduce scripts/release
    sum2=$(cut -d' ' -f1 dist/devcheck-1.0.0-linux-x86_64.sha256)
    rm -rf target/reproduce
    if [[ "$sum1" != "$sum2" ]]; then
        echo "Reproducibility mismatch: $sum1 != $sum2" >&2
        exit 1
    fi
    echo "Reproducible SHA-256 verified: $sum1"
)

echo "==> Bootstrap install, signature verification, and rollback"
(cd "$root/tools/devcheck" && bash tests/bootstrap.sh)

echo "==> Skill and CLI integration tests"
bash "$root/tests/integration/global.sh"
bash "$root/tests/integration/verification.sh" "$root/tools/devcheck"

if [[ -n "${WAYLAND_DISPLAY:-}" ]] && command -v niri >/dev/null && command -v wayland-info >/dev/null; then
    echo "==> Live Wayland GUI and regression suites"
    (
        cd "$root/tools/devcheck"
        bash tests/live.sh
        bin="$root/tools/devcheck/target/debug/devcheck"
        cargo build --locked --bin devcheck
        python3 tests/wayland_live.py "$bin"
        python3 tests/wayland_sessions.py "$bin"
        python3 tests/wayland_demo.py "$bin"
    )
else
    echo "==> Skipping live Wayland GUI tests (WAYLAND_DISPLAY, niri, or wayland-info missing)"
fi

if command -v labwc >/dev/null; then
    echo "==> Headless Wayland (labwc) live suite"
    (
        cd "$root/tools/devcheck"
        python3 tests/wayland_headless.py "$root/tools/devcheck/target/debug/devcheck"
    )
else
    echo "==> Skipping headless labwc suite (install labwc to enable --headless)"
fi

echo "==> All checks passed"
