#!/bin/bash
set -euo pipefail
root=$PWD
export HOME=$(mktemp -d)
trap 'rm -rf -- "$HOME"' EXIT
file=rig-verify-1.0.0-linux-x86_64
cp dist/"$file"{,.sha256} "$HOME"
cd "$HOME"
i=$root/scripts/install
"$i" local 1.0.0 .
export PATH="$HOME/.local/bin:$PATH"
rig-verify --version
ssh-keygen -q -t ed25519 -N '' -f ephemeral
echo "rig-verify-release $(cat ephemeral.pub)" > trusted
ssh-keygen -Y sign -f ephemeral -n rig-verify "$file.sha256"
"$i" signed 1.0.0 . trusted
reject() { if "$i" signed 1.0.0 . "$1"; then exit 1; fi; }
ssh-keygen -q -t ed25519 -N '' -f wrong
echo "rig-verify-release $(cat wrong.pub)" > bad
reject bad
echo corrupted >> "$file"
reject trusted
echo forged >> "$file.sha256"
reject trusted
sha256sum "$file" > "$file.sha256"
"$i" local 1.0.0 .
"$i" rollback
cmp "$root/dist/$file" .local/bin/rig-verify
rig-verify doctor --preview
rig-verify doctor --preview --json
