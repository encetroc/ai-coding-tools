#!/bin/bash
# Exercise the source skills in a fresh consumer checkout. No global installation.
set -euo pipefail
skills=$(cd "$(dirname "$0")/../.." && pwd)
rig_verify_bin=
if [[ $# == 1 ]]; then rig_verify_bin=$(realpath "$1"); fi
test -f "$skills/skills/setup/SKILL.md"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
cd "$tmp"
git init -q
echo 'Keep existing formatting.' > AGENTS.md
echo untouched > unrelated
mkdir home
export HOME=$tmp/home
"$skills/install" skills -f .
"$skills/install" skills --folder "$tmp"
echo custom >> .agents/skills/review/SKILL.md
if "$skills/install" skills -f .; then exit 1; fi
"$skills/install" skills -f . --replace
grep -qx custom "$HOME"/.local/state/rig/backup.*/review/SKILL.md
diff -r "$skills/skills" .agents/skills
for name in implement setup ticket roadmap research review; do
    f=.agents/skills/$name
    grep -qx "name: $name" "$f/SKILL.md"
    grep -q '^description: .' "$f/SKILL.md"
    if [[ $name == ticket ]]; then
        [[ ! -e $f/agents/openai.yaml ]]
    else
        grep -q 'allow_implicit_invocation: false' "$f/agents/openai.yaml"
        grep -q 'only when the user explicitly' "$f/SKILL.md"
    fi
done
grep -q 'report.md' .agents/skills/implement/SKILL.md
grep -Fq '$review' .agents/skills/implement/SKILL.md
grep -Fq '/.scratch/*/verification/' .agents/skills/setup/SKILL.md
# New monorepo workflow, desktop app-type, and rig-verify skill contracts
if grep -rn 'devcheck' .agents/skills/; then
    echo 'Unexpected legacy devcheck reference in skills/' >&2
    exit 1
fi
for term in 'App-type' 'issues/archive/' 'inbox.md' '_feedback/' '1 ticket = 1 commit' 'rig:desktop-egui' 'rig:workspace' 'rig-verify' 'rig doctor'; do
    grep -Fq "$term" .agents/skills/setup/SKILL.md
done
for term in 'App-type' 'issues/archive/' 'inbox.md' 'blocked_by' 'outcome' 'rig:desktop-egui' 'rig:workspace' 'rig-verify'; do
    grep -Fq "$term" .agents/skills/ticket/SKILL.md
done
for term in 'App-type' 'issues/archive/' '_feedback/' 'blocked_by' 'rig:desktop-egui' 'rig:workspace' 'egui' 'rig-bridge' 'rig-verify'; do
    grep -Fq "$term" .agents/skills/implement/SKILL.md
done
for term in 'App-type' 'issues/archive/' '_feedback/' 'rig:desktop-egui' 'rig:workspace' 'click' 'invoke'; do
    grep -Fq "$term" .agents/skills/review/SKILL.md
done
echo '/.scratch/*/verification/' > .gitignore
git check-ignore -q .scratch/generator/verification/example/report.html
if git check-ignore -q .scratch/_feedback/01-gap.md; then
    echo 'Expected .scratch/_feedback/ to remain committable' >&2
    exit 1
fi
if git check-ignore -q .scratch/generator/inbox.md; then
    echo 'Expected inbox.md to remain committable' >&2
    exit 1
fi
if git check-ignore -q .scratch/generator/issues/archive/01-done.md; then
    echo 'Expected issues/archive/ to remain committable' >&2
    exit 1
fi
template=.agents/skills/implement/references/report.md
test -f "$template"
if [[ -n $rig_verify_bin ]]; then
mkdir -p "$HOME/.local/bin"
install -m755 "$rig_verify_bin" "$HOME/.local/bin/rig-verify"
export PATH=$HOME/.local/bin:$PATH
rig-verify --version | grep 'rig-verify 1\..* protocol 1 evidence 1'
rig-verify doctor --preview --json
rig-verify doctor --preview
else
    export PATH=/usr/bin:/bin
    if command -v rig-verify; then echo 'Expected a clean PATH' >&2; exit 1; fi
fi
mkdir -p .scratch/generator/issues/archive .scratch/_feedback
cat >>AGENTS.md <<'TXT'

Use GLOSSARY-MAP.md for the selected app. Check roadmap fit and offer ticket or roadmap revisions on conflicts. Maintain confirmed glossary meanings. Use local Markdown reports or rig-verify when available and private displays only for GUI. Keep research private. Failed checks stay ready. Only user acceptance moves verify to done. Reopen failed acceptance as ready.
TXT
cat > GLOSSARY-MAP.md <<'TXT'
| Slug | App-type | Source | Planning | Glossary | Tests |
| --- | --- | --- | --- | --- | --- |
| generator | cli | `generate.py` | `.scratch/generator/` | `.scratch/generator/GLOSSARY.md` | `python3 -m unittest` |
TXT
echo 'Now — produce verified output' > .scratch/generator/roadmap.md
echo 'Verified output means the literal line verified.' > .scratch/generator/GLOSSARY.md
echo '- [ ] Idea: add custom output path' > .scratch/generator/inbox.md
echo '# Archived ticket' > .scratch/generator/issues/archive/00-init.md
echo '# Feedback: sample gap' > .scratch/_feedback/01-sample.md
ticket=.scratch/generator/issues/01-output.md
cat > "$ticket" <<'TXT'
---
id: 01
app: generator
status: ready
outcome: write-verified-output
blocked_by: []
---

# generator — write verified output
Status ready
No blockers. Supports Now.
- [ ] Running generate.py creates generated.txt containing verified.
First test the missing file. Attach the exit and file check report.
1. [ ] Run python3 generate.py and expect generated.txt containing verified.
TXT
cat >test_output.py <<'PY'
import subprocess, unittest
from pathlib import Path
class Test(unittest.TestCase):
    def test_output(self):
        subprocess.run(["python3","generate.py"],check=True)
        self.assertEqual(Path("generated.txt").read_text(),"verified\n")
PY
echo 'pass' > generate.py
if python3 -m unittest 2>red; then exit 1; fi
grep -q FileNotFoundError red
cat > generate.py <<'PYTHON'
from pathlib import Path
Path("generated.txt").write_text("verified\n")
PYTHON
python3 -m unittest
python3 -m compileall -q generate.py
rm generated.txt
if [[ -n $rig_verify_bin ]]; then
rig-verify run --app generator --ticket "$ticket" --contains generated.txt verified -- python3 generate.py >summary
report=$(python3 -c 'import json;print(json.load(open("summary"))["report"])')
grep -q 'Manual acceptance pending' "$report"
test -s "$(dirname "$report")/results.json"
else
    python3 generate.py
    grep -qx verified generated.txt
    mkdir -p .scratch/generator/verification/01-output
    dir=$(mktemp -d --tmpdir=.scratch/generator/verification/01-output attempt-XXXXXXXX)
    echo '*' > "$dir/.gitignore"
    report=$dir/report.md
    sed -e 's/{ticket}/01-output/' -e 's/{context}/Python CLI, rig-verify absent/' \
        -e 's/{checks}/python3 -m unittest failed with FileNotFoundError then passed. python3 -m compileall -q generate.py passed./' \
        -e 's/{criterion}/Create generated.txt/' -e 's/{command}/python3 generate.py/' \
        -e 's/{expected}/Exit 0, verified/' -e 's/{actual}/Exit 0, verified in generated.txt/' \
        -e 's/{result}/Pass/g' -e 's/{gaps}/None required/' \
        -e 's/{manual}/Run python3 generate.py and expect verified in generated.txt./' \
        "$template" > "$report"
    grep -q 'Manual acceptance pending' "$report"
    grep -q '^1. \[ \]' "$report"
    if grep -q '{' "$report"; then exit 1; fi
fi
sed -i -e 's/^status: ready$/status: verify/' -e 's/^Status ready/Status verify/' "$ticket"
echo "Evidence $report" >> "$ticket"
grep -q '^Keep existing formatting.' AGENTS.md
grep -qx untouched unrelated
grep -q '^1. \[ \]' "$ticket"
git check-ignore "$report"
git add --dry-run "$ticket" .scratch/generator/{roadmap,GLOSSARY,inbox}.md .scratch/generator/issues/archive/00-init.md .scratch/_feedback/01-sample.md
