#!/bin/bash
set -euo pipefail
root=$PWD
export HOME=$(mktemp -d)
trap 'rm -rf -- "$HOME"' EXIT
file=devcheck-1.0.0-linux-x86_64
cp dist/"$file"{,.sha256} "$HOME"
cd "$HOME"
i=$root/scripts/install
"$i" local 1.0.0 .
export PATH="$HOME/.local/bin:$PATH"
devcheck --version
ssh-keygen -q -t ed25519 -N '' -f ephemeral
echo "devcheck-release $(cat ephemeral.pub)" > trusted
ssh-keygen -Y sign -f ephemeral -n devcheck "$file.sha256"
"$i" signed 1.0.0 . trusted
reject() { if "$i" signed 1.0.0 . "$1"; then exit 1; fi; }
ssh-keygen -q -t ed25519 -N '' -f wrong
echo "devcheck-release $(cat wrong.pub)" > bad
reject bad
echo corrupted >> "$file"
reject trusted
echo forged >> "$file.sha256"
reject trusted
sha256sum "$file" > "$file.sha256"
"$i" local 1.0.0 .
"$i" rollback
cmp "$root/dist/$file" .local/bin/devcheck
devcheck doctor --preview
devcheck doctor --preview --json
