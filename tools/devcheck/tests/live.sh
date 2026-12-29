#!/bin/bash
set -euo pipefail
export HOME=$(mktemp -d)
trap 'rm -rf -- "$HOME"' EXIT
scripts/install local 1.0.0 dist
export PATH="$HOME/.local/bin:$PATH"
devcheck doctor --preview
devcheck doctor --gui --json
devcheck doctor --gui --json
devcheck run -- python3 examples/generate.py
bash tests/demo.sh > "$HOME/log"
tail -1 "$HOME/log"
python3 tests/offline.py "$(tail -1 "$HOME/log" | python3 -c 'import json,sys; print(json.load(sys.stdin)["report"])')"
python3 tests/sessions.py
