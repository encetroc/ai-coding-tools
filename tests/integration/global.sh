#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd -P)
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
export HOME="$tmp/home dir"
target=$HOME/.agents/skills
mkdir -p "$target"/{unrelated,review}
echo custom > "$target/review/SKILL.md"
reject() {
    if "$root/install" "$@"; then echo "Unexpected success: $*" >&2; exit 1; fi
}
reject skills -g -f .
reject tools --global
reject skills -g
test ! -e "$target/implement"
"$root/install" skills --global --replace
grep -qx custom "$HOME"/.local/state/ai-coding-tools/backup.*/review/SKILL.md
"$root/install" skills -g | grep '0 updated'
for dir in "$root"/skills/*; do
    link=$target/${dir##*/}
    [[ -L $link && $link -ef $dir && -f $link/SKILL.md ]]
done
test -d "$target/unrelated"
"$root/install" skills -f .
test ! -L .agents/skills/review
diff -r "$root/skills" .agents/skills
grep -Fq '| App-type |' "$root/GLOSSARY-MAP.md"
if grep -rn 'devcheck' "$root/skills"; then
    echo 'Unexpected legacy devcheck reference in skills/' >&2
    exit 1
fi
if grep -rnE 'rig:desktop([^-[:alnum:]]|$)|features = \["desktop"\]' "$root/skills"; then
    echo 'Unexpected legacy rig:desktop or desktop feature reference in skills/' >&2
    exit 1
fi
