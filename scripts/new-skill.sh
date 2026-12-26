#!/usr/bin/env bash
# Create a new pjh-<topic>-style skill from template/.
# Usage: new-skill.sh <topic> [destination]
set -euo pipefail

usage() {
  echo "usage: new-skill.sh <topic> [destination]" >&2
}

if [[ $# -lt 1 || $# -gt 2 ]]; then
  usage
  exit 2
fi

topic=$1
topic=${topic#pjh-}
topic=${topic%-style}
if [[ ! $topic =~ ^[a-z0-9]+(-[a-z0-9]+)*$ ]]; then
  echo "new-skill: topic must match [a-z0-9]+(-[a-z0-9]+)*: $1" >&2
  exit 2
fi

skill="pjh-${topic}-style"
cli="pjh-${topic}-cli"
crate="pjh_${topic//-/_}_cli"
dest=${2:-"$skill"}

script_dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
template_dir=$(cd "$script_dir/../template" && pwd)

cleanup_dest() {
  if [[ -e "$dest/.git" ]]; then
    find "$dest" -mindepth 1 -maxdepth 1 ! -name .git -exec rm -rf {} +
  else
    rm -rf "$dest"
  fi
}

if [[ -e "$dest" ]]; then
  if [[ ! -d "$dest" ]] ||
    [[ -n "$(find "$dest" -mindepth 1 -maxdepth 1 ! -name .git -print -quit)" ]]; then
    echo "new-skill: destination exists and is not empty: $dest" >&2
    exit 1
  fi
fi

mkdir -p "$dest"
python3 - "$template_dir" "$dest" <<'PY'
import shutil
import sys

shutil.copytree(
    sys.argv[1],
    sys.argv[2],
    dirs_exist_ok=True,
    ignore=shutil.ignore_patterns(".git", "target", "__pycache__", "*.pyc"),
)
PY

if ! python3 - "$dest" "$topic" "$skill" "$cli" "$crate" <<'PY'
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
topic, skill, cli, crate = sys.argv[2:6]
replacements = {
    "__SKILL_NAME__": skill,
    "__CLI_BIN__": cli,
    "__CRATE_NAME__": crate,
    "__TOPIC__": topic,
}

leftovers = []
for path in sorted(root.rglob("*")):
    if not path.is_file():
        continue
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        continue
    new_text = text
    for key, value in replacements.items():
        new_text = new_text.replace(key, value)
    if new_text != text:
        path.write_text(new_text, encoding="utf-8")
    for key in replacements:
        if key in new_text:
            leftovers.append(f"{path.relative_to(root)}: {key}")

if leftovers:
    print("\n".join(leftovers), file=sys.stderr)
    raise SystemExit(1)
PY
then
  cleanup_dest
  exit 1
fi

if command -v cargo >/dev/null 2>&1 && command -v rustfmt >/dev/null 2>&1; then
  if ! cargo fmt --manifest-path "$dest/cli/Cargo.toml" --all >/dev/null; then
    cleanup_dest
    exit 1
  fi
fi

if command -v git >/dev/null 2>&1; then
  if ! git -C "$dest" init -q -b main; then
    if ! git -C "$dest" init -q ||
      ! git -C "$dest" symbolic-ref HEAD refs/heads/main; then
      cleanup_dest
      exit 1
    fi
  fi
fi

cat <<EOF
created $dest
  skill: $skill
  cli:   $cli
next:
  fill the real rules in SKILL.md, references/, and templates/
  cd $dest
  python3 scripts/check-docs.py --write
  cargo test --manifest-path cli/Cargo.toml --locked
  git add . && git commit
EOF
