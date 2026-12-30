#!/bin/bash
set -euo pipefail
bin=${1:-../../target/debug/rig-verify}
fixture=${2:-../../target/debug/demo}
bin=$(realpath "$bin")
fixture=$(realpath "$fixture")
export HOME=$(mktemp -d)
trap 'rm -rf -- "$HOME"' EXIT
mkdir -p "$HOME/.local/bin"
install -m755 "$bin" "$HOME/.local/bin/rig-verify"
export PATH="$HOME/.local/bin:$PATH"
rig-verify doctor --preview
rig-verify doctor --gui --json
rig-verify doctor --gui --json
rig-verify run -- python3 examples/generate.py
bash tests/demo.sh "$fixture" > "$HOME/log"
tail -1 "$HOME/log"
python3 tests/offline.py "$(tail -1 "$HOME/log" | python3 -c 'import json,sys; print(json.load(sys.stdin)["report"])')" "$fixture"
python3 tests/sessions.py "$fixture"
