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

TABLE_RE = re.compile(r"^\[([A-Za-z0-9_.-]+)\]\s*(?:#.*)?$")
text = open("cli/Cargo.toml", encoding="utf-8").read()
version = None
if tomllib is not None:
    version = (tomllib.loads(text).get("package") or {}).get("version")
else:
    in_package = False
    for line in text.splitlines():
        table = TABLE_RE.match(line)
        if table:
            in_package = table.group(1) == "package"
            continue
        if in_package:
            match = re.match(r'^version\s*=\s*"([^"]*)"', line.strip())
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
import os
import pathlib
import re
import sys

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11, e.g. the macOS system python3
    tomllib = None

TABLE_RE = re.compile(r"^\[([A-Za-z0-9_.-]+)\]\s*(?:#.*)?$")
old, new = sys.argv[1], sys.argv[2]
manifest = pathlib.Path("cli/Cargo.toml")
lockfile = pathlib.Path("cli/Cargo.lock")
manifest_text = manifest.read_text(encoding="utf-8")

version = None
name = None
if tomllib is not None:
    package = tomllib.loads(manifest_text).get("package") or {}
    version = package.get("version")
    name = package.get("name")
else:
    in_package = False
    for line in manifest_text.splitlines():
        table = TABLE_RE.match(line)
        if table:
            in_package = table.group(1) == "package"
            continue
        if not in_package:
            continue
        if version is None:
            match = re.match(r'^version\s*=\s*"([^"]*)"', line.strip())
            if match:
                version = match.group(1)
        if name is None:
            match = re.match(r'^name\s*=\s*"([^"]*)"', line.strip())
            if match:
                name = match.group(1)
if version != old:
    print(f"bump-version: expected {old}, found {version}", file=sys.stderr)
    raise SystemExit(1)
if not isinstance(name, str) or not name:
    print("bump-version: cli/Cargo.toml has no [package] name", file=sys.stderr)
    raise SystemExit(1)

lines = manifest_text.splitlines(keepends=True)
in_package = False
done = False
version_re = re.compile(r'^(\s*version\s*=\s*)"[^"]*"')
for index, line in enumerate(lines):
    table = TABLE_RE.match(line)
    if table:
        in_package = table.group(1) == "package"
        continue
    if in_package and not done:
        match = version_re.match(line)
        if match:
            lines[index] = line[: match.end(1)] + f'"{new}"' + line[match.end() :]
            done = True
if not done:
    print("bump-version: no [package] version line in cli/Cargo.toml", file=sys.stderr)
    raise SystemExit(1)
new_manifest = "".join(lines)

lock_text = lockfile.read_text(encoding="utf-8")
pattern = re.compile(
    r'(\[\[package\]\]\r?\nname = "' + re.escape(name) + r'"\r?\nversion = )"[^"]*"'
)
found = pattern.findall(lock_text)
if len(found) != 1:
    print(
        f"bump-version: expected one root package block for {name}, found {len(found)}",
        file=sys.stderr,
    )
    raise SystemExit(1)
new_lock = pattern.sub(rf'\1"{new}"', lock_text)

doc_pattern = re.compile(rf"(?<![\w.])v?{re.escape(old)}(?![\w.])")
marker = "docs-drift: historical-version"
new_docs = {}
for doc_name in ("SKILL.md", "README.md", "install.sh"):
    path = pathlib.Path(doc_name)
    if not path.is_file():
        continue
    lines = path.read_text(encoding="utf-8").splitlines(keepends=True)
    changed = False
    for index, line in enumerate(lines):
        if marker in line:
            continue
        replaced, count = doc_pattern.subn(
            lambda match: ("v" if match.group(0).startswith("v") else "") + new,
            line,
        )
        if count:
            lines[index] = replaced
            changed = True
    if changed:
        new_docs[path] = "".join(lines)

writes = [(manifest, new_manifest), (lockfile, new_lock), *new_docs.items()]
for path, _ in writes:
    if not path.is_file() or not os.access(path, os.W_OK):
        print(f"bump-version: {path} is not writable", file=sys.stderr)
        raise SystemExit(1)
for path, text in writes:
    path.write_text(text, encoding="utf-8")
PY

if ! python3 scripts/check-docs.py --check; then
  echo "bump-version: docs check failed after the bump" >&2
  exit 1
fi

echo "bump-version: cli $old -> $new; docs check ok"
echo "next: review the diff, commit it, then tag v$new and push the tag"
