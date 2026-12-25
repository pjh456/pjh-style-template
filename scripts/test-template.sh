#!/usr/bin/env bash
# Generate a temporary skill from template/ and test its CLI.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/pjh-style-template.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

bash -n "$root/scripts/new-skill.sh"

if "$root/scripts/new-skill.sh" 'bad topic' "$tmp/bad" >/dev/null 2>&1; then
  echo "test-template: invalid topic was accepted" >&2
  exit 1
fi

mkdir -p "$tmp/existing"
touch "$tmp/existing/file"
if "$root/scripts/new-skill.sh" document "$tmp/existing" >/dev/null 2>&1; then
  echo "test-template: non-empty destination was accepted" >&2
  exit 1
fi

"$root/scripts/new-skill.sh" document "$tmp/pjh-document-style" >/dev/null

cd "$tmp/pjh-document-style"

if grep -R --exclude-dir=.git -nE '__[A-Z_]+__' .; then
  echo "test-template: placeholder left in generated repository" >&2
  exit 1
fi

if [[ ! -f cli/src/lib.rs ]] || [[ ! -f cli/src/main.rs ]]; then
  echo "test-template: generated CLI sources are missing" >&2
  exit 1
fi

cargo fmt --manifest-path cli/Cargo.toml --all -- --check
cargo clippy --manifest-path cli/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path cli/Cargo.toml --all-targets

cargo build --manifest-path cli/Cargo.toml

bin="$tmp/pjh-document-style/cli/target/debug/pjh-document-cli"
if [[ "$("$bin" check --strict --json)" != *'"files_checked": 0'* ]]; then
  echo "test-template: check report is not valid JSON" >&2
  exit 1
fi
"$bin" require --min 0.1.0 >/dev/null
"$bin" require --min 0.1.0 --json >/dev/null

echo "test-template: ok"
