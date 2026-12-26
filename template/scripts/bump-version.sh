#!/usr/bin/env bash
# Bump the CLI version everywhere it is pinned, then run the drift check.
# Usage: bump-version.sh <X.Y.Z[-pre]>
set -euo pipefail

usage() {
  echo "usage: bump-version.sh <X.Y.Z[-pre]>" >&2
}

if [[ $# -ne 1 ]]; then
  usage
  exit 2
fi
new=$1
if [[ ! $new =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$ ]]; then
  echo "bump-version: invalid version: $new" >&2
  usage
  exit 2
fi

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
cd "$root"

old=$(python3 - <<'PY'
import re
import sys

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11, e.g. the macOS system python3
    tomllib = None

text = open("cli/Cargo.toml", encoding="utf-8").read()
version = None
if tomllib is not None:
    version = (tomllib.loads(text).get("package") or {}).get("version")
else:
    in_package = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_package = stripped == "[package]"
            continue
        if in_package:
            match = re.match(r'^version\s*=\s*"([^"]*)"', stripped)
            if match:
                version = match.group(1)
                break
if not isinstance(version, str) or not re.match(
    r"^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$", version
):
    print("bump-version: cli/Cargo.toml has no semver [package] version", file=sys.stderr)
    raise SystemExit(2)
print(version)
PY
)

if [[ $old == "$new" ]]; then
  echo "bump-version: cli/Cargo.toml is already at $new" >&2
  exit 1
fi

python3 - "$old" "$new" <<'PY'
import pathlib
import sys

old, new = sys.argv[1], sys.argv[2]
path = pathlib.Path("cli/Cargo.toml")
lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
old_line = f'version = "{old}"'
new_line = f'version = "{new}"'
in_package = False
done = False
for index, line in enumerate(lines):
    stripped = line.strip()
    if stripped.startswith("["):
        in_package = stripped == "[package]"
        continue
    if in_package and not done and line.startswith(old_line):
        lines[index] = new_line + line[len(old_line):]
        done = True
if not done:
    print(f"bump-version: no [package] {old_line} line in cli/Cargo.toml", file=sys.stderr)
    raise SystemExit(1)
path.write_text("".join(lines), encoding="utf-8")
PY

python3 - "$new" <<'PY'
import pathlib
import re
import sys

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11, e.g. the macOS system python3
    tomllib = None

new = sys.argv[1]
text = open("cli/Cargo.toml", encoding="utf-8").read()
if tomllib is not None:
    name = tomllib.loads(text)["package"]["name"]
else:
    name = None
    in_package = False
    for line in text.splitlines():
        stripped = line.strip()
        if stripped.startswith("["):
            in_package = stripped == "[package]"
            continue
        if in_package:
            match = re.match(r'^name\s*=\s*"([^"]*)"', stripped)
            if match:
                name = match.group(1)
                break
path = pathlib.Path("cli/Cargo.lock")
text = path.read_text(encoding="utf-8")
pattern = re.compile(
    r'(\[\[package\]\]\r?\nname = "' + re.escape(name) + r'"\r?\nversion = )"[^"]*"'
)
found = pattern.findall(text)
if len(found) != 1:
    print(
        f"bump-version: expected one root package block for {name}, found {len(found)}",
        file=sys.stderr,
    )
    raise SystemExit(1)
path.write_text(pattern.sub(rf'\1"{new}"', text), encoding="utf-8")
PY

python3 - "$old" "$new" <<'PY'
import pathlib
import re
import sys

old, new = sys.argv[1], sys.argv[2]
pattern = re.compile(rf"(?<![\w.])v?{re.escape(old)}(?![\w.])")
marker = "docs-drift: historical-version"
for name in ("SKILL.md", "README.md", "install.sh"):
    path = pathlib.Path(name)
    if not path.is_file():
        continue
    lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
    changed = False
    for index, line in enumerate(lines):
        if marker in line:
            continue
        replaced, count = pattern.subn(
            lambda match: ("v" if match.group(0).startswith("v") else "") + new,
            line,
        )
        if count:
            lines[index] = replaced
            changed = True
    if changed:
        path.write_text("".join(lines), encoding="utf-8")
PY

if ! python3 scripts/check-docs.py --check; then
  echo "bump-version: docs check failed after the bump" >&2
  exit 1
fi

echo "bump-version: cli $old -> $new; docs check ok"
echo "next: review the diff, commit it, then tag v$new and push the tag"