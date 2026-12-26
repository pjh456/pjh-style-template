#!/usr/bin/env bash
# Generate a temporary skill from template/ and test its CLI.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/pjh-style-template.XXXXXX")
fake_server=""
trap 'kill "${fake_server:-}" 2>/dev/null || true; rm -rf "$tmp"' EXIT

bash -n "$root/scripts/new-skill.sh"
bash -n "$root/scripts/test-template.sh"
bash -n "$root/template/scripts/bump-version.sh"
sh -n "$root/template/install.sh"
python3 -c 'import ast, pathlib, sys; ast.parse(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))' "$root/template/scripts/check-docs.py"

# Portable single-occurrence file mutation (BSD sed -i is not portable).
replace_once() {
  python3 - "$@" <<'PY'
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
old, new = sys.argv[2], sys.argv[3]
text = path.read_text(encoding="utf-8")
if text.count(old) != 1:
    raise SystemExit(f"replace_once: {path}: {text.count(old)} matches for {old!r}")
path.write_text(text.replace(old, new), encoding="utf-8")
PY
}

# Assert the generated names in SKILL.md and cli/Cargo.toml.
assert_names() {
  local dir=$1 skill=$2 cli=$3 crate=$4
  if ! grep -q "^name: $skill\$" "$dir/SKILL.md"; then
    echo "test-template: $dir SKILL.md name is not $skill" >&2
    exit 1
  fi
  if ! grep -q "^name = \"$cli\"\$" "$dir/cli/Cargo.toml"; then
    echo "test-template: $dir cli package name is not $cli" >&2
    exit 1
  fi
  if ! grep -q "^name = \"$crate\"\$" "$dir/cli/Cargo.toml"; then
    echo "test-template: $dir crate name is not $crate" >&2
    exit 1
  fi
}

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

# Generator aliases: <topic>-style and pjh-<topic> resolve the same, and
# an existing empty destination is accepted.
mkdir -p "$tmp/empty-dest"
"$root/scripts/new-skill.sh" document-style "$tmp/empty-dest" >/dev/null
assert_names "$tmp/empty-dest" pjh-document-style pjh-document-cli pjh_document_cli
mkdir -p "$tmp/git-only/.git"
printf 'ref: refs/heads/main\n' > "$tmp/git-only/.git/HEAD"
"$root/scripts/new-skill.sh" reuse "$tmp/git-only" >/dev/null
assert_names "$tmp/git-only" pjh-reuse-style pjh-reuse-cli pjh_reuse_cli
"$root/scripts/new-skill.sh" pjh-pr "$tmp/pjh-pr" >/dev/null
assert_names "$tmp/pjh-pr" pjh-pr-style pjh-pr-cli pjh_pr_cli

"$root/scripts/new-skill.sh" document "$tmp/pjh-document-style" >/dev/null
assert_names "$tmp/pjh-document-style" pjh-document-style pjh-document-cli pjh_document_cli

cd "$tmp/pjh-document-style"

# Generated layout completeness.
for file in SKILL.md README.md LICENSE .gitignore \
  references/rules.md references/README.md templates/example.md templates/README.md \
  scripts/check-docs.py scripts/bump-version.sh install.sh \
  cli/Cargo.toml cli/Cargo.lock \
  cli/src/lib.rs cli/src/main.rs cli/src/context.rs cli/src/config.rs \
  cli/src/report.rs cli/src/format.rs cli/src/mcp.rs \
  cli/src/rules/mod.rs cli/src/rules/example.rs \
  cli/tests/cli.rs cli/tests/config.rs cli/tests/mcp.rs \
  .github/workflows/ci.yml .github/workflows/release.yml; do
  if [[ ! -f $file ]]; then
    echo "test-template: generated layout is missing $file" >&2
    exit 1
  fi
done

# The generator initializes the new repository on branch main.
if [[ $(git symbolic-ref --short HEAD) != main ]]; then
  echo "test-template: generated repo is not on branch main" >&2
  exit 1
fi

if grep -R --exclude-dir=.git -nE '__[A-Z_]+__' .; then
  echo "test-template: placeholder left in generated repository" >&2
  exit 1
fi

# Install script: executable, POSIX-clean, argument contract, real names.
if [[ ! -x install.sh ]] || [[ ! -x scripts/bump-version.sh ]]; then
  echo "test-template: install.sh or bump-version.sh is not executable" >&2
  exit 1
fi
sh -n install.sh
bash -n scripts/bump-version.sh
if [[ $(sh install.sh --help) != *usage* ]]; then
  echo "test-template: install.sh --help has no usage text" >&2
  exit 1
fi
set +e
sh install.sh --nope >/dev/null 2>&1
unknown_arg_code=$?
sh install.sh --version >/dev/null 2>&1
missing_value_code=$?
set -e
if [[ $unknown_arg_code -ne 2 ]]; then
  echo "test-template: unknown arg exit code $unknown_arg_code, want 2" >&2
  exit 1
fi
if [[ $missing_value_code -ne 2 ]]; then
  echo "test-template: missing --version value exit code $missing_value_code, want 2" >&2
  exit 1
fi
grep -q 'pjh456/pjh-document-style' install.sh
grep -q 'pjh-document-cli' install.sh

cargo fmt --manifest-path cli/Cargo.toml --all -- --check
cargo clippy --manifest-path cli/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path cli/Cargo.toml --all-targets --locked

cargo build --manifest-path cli/Cargo.toml --locked

bin="$tmp/pjh-document-style/cli/target/debug/pjh-document-cli"
# Installer smoke: serve a fake release and install the built binary.
fake_target=
case $(uname -s)/$(uname -m) in
  Linux/x86_64 | Linux/amd64) fake_target=x86_64-unknown-linux-gnu ;;
  Linux/aarch64 | Linux/arm64) fake_target=aarch64-unknown-linux-gnu ;;
  Darwin/x86_64) fake_target=x86_64-apple-darwin ;;
  Darwin/arm64 | Darwin/aarch64) fake_target=aarch64-apple-darwin ;;
  *)
    echo "test-template: no fake release target for $(uname -s)/$(uname -m)" >&2
    exit 1
    ;;
esac
fake_stage="pjh-document-cli-v9.9.9-$fake_target"
mkdir -p "$tmp/fake-rel/v9.9.9/$fake_stage"
cp "$bin" "$tmp/fake-rel/v9.9.9/$fake_stage/pjh-document-cli"
(
  cd "$tmp/fake-rel/v9.9.9"
  tar -czf "$fake_stage.tar.gz" "$fake_stage"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$fake_stage.tar.gz" >"$fake_stage.tar.gz.sha256"
  else
    shasum -a 256 "$fake_stage.tar.gz" >"$fake_stage.tar.gz.sha256"
  fi
)
fake_port=$((RANDOM % 20000 + 20000))
python3 -m http.server "$fake_port" --bind 127.0.0.1 \
  --directory "$tmp/fake-rel" >/dev/null 2>&1 &
fake_server=$!
for _ in 1 2 3 4 5 6 7 8 9 10; do
  curl -fsS -o /dev/null "http://127.0.0.1:$fake_port/" 2>/dev/null && break
  sleep 0.5
done
if ! kill -0 "$fake_server" 2>/dev/null; then
  echo "test-template: fake server not ready (pid $fake_server exited)" >&2
  exit 1
fi
if ! curl -fsS -o /dev/null \
  "http://127.0.0.1:$fake_port/v9.9.9/$fake_stage.tar.gz.sha256" 2>/dev/null; then
  echo "test-template: fake server not ready at $fake_port" >&2
  exit 1
fi
PJH_RELEASE_BASE="http://127.0.0.1:$fake_port" PJH_VERSION=9.9.9 \
  sh install.sh --bin-dir "$tmp/inst-bin"
if [[ ! -x "$tmp/inst-bin/pjh-document-cli" ]]; then
  echo "test-template: installer did not place the binary" >&2
  exit 1
fi
# The example rule's panic sentinel lives in cli/src, so a root check over
# the generated sources panics the rule; shape-check a fixture instead.
printf 'shape probe\n' > shape.md
check_json=$("$bin" check --json shape.md)
if ! python3 -c 'import json, sys; data = json.loads(sys.argv[1]); assert data["schema_version"] == "1"; assert isinstance(data["files_checked"], int); assert isinstance(data["summary"]["errors"], int) and isinstance(data["summary"]["warnings"], int); assert isinstance(data["findings"], list)' "$check_json"; then
  echo "test-template: check report is not valid JSON" >&2
  exit 1
fi
if [[ "$("$bin" rules --markdown)" != *'`document.example.rule`'* ]]; then
  echo "test-template: rules markdown is missing the example rule" >&2
  exit 1
fi
if [[ "$("$bin" rules --json)" != *'"code": "document.example.rule"'* ]]; then
  echo "test-template: rules JSON is missing the example rule" >&2
  exit 1
fi
"$bin" rules >/dev/null
"$bin" require --min 0.1.0 >/dev/null
"$bin" require --min 0.1.0 --json >/dev/null

# Input layer: single file, stdin, and a missing path with no partial report.
printf '# probe\n' > probe.md
"$bin" check --strict probe.md >/dev/null
printf 'hello\n' | "$bin" check --stdin --strict --name probe.md >/dev/null

# Report contract: sentinel findings, formats, filtering, exit codes.
printf 'top\ndocument.example.violation marker\n' > sentinel.md
"$bin" check --json sentinel.md > "$tmp/sentinel.json"
if ! python3 -c 'import json, sys; data = json.load(open(sys.argv[1])); assert data["schema_version"] == "1"; assert data["summary"] == {"errors": 0, "warnings": 1}; f = data["findings"][0]; assert f["code"] == "document.example.rule"; assert f["severity"] == "warning"; assert f["path"] == "sentinel.md"; assert f["line"] == 2; assert f["message"] == "example rule sentinel found"; assert f["fix"] == "remove the document.example.violation marker"' "$tmp/sentinel.json"; then
  echo "test-template: sentinel JSON report is wrong" >&2
  exit 1
fi

set +e
"$bin" check --strict sentinel.md >/dev/null
strict_code=$?
"$bin" check --json --format human sentinel.md >/dev/null 2>&1
conflict_code=$?
set -e
if [[ $strict_code -ne 1 ]]; then
  echo "test-template: strict sentinel exit code $strict_code, want 1" >&2
  exit 1
fi
if [[ $conflict_code -ne 2 ]]; then
  echo "test-template: --json --format human exit code $conflict_code, want 2" >&2
  exit 1
fi

human=$("$bin" check sentinel.md)
if [[ "$human" != *"  fix: remove the document.example.violation marker"* ]]; then
  echo "test-template: human output is missing the fix line" >&2
  exit 1
fi
if [[ "$human" != *"0 error(s), 1 warning(s)"* ]]; then
  echo "test-template: human summary is wrong: $human" >&2
  exit 1
fi

github=$("$bin" check --format github sentinel.md)
if [[ "$github" != *"::warning file=sentinel.md,line=2::example rule sentinel found [document.example.rule]"* ]]; then
  echo "test-template: github output is wrong: $github" >&2
  exit 1
fi

count_findings() {
  local out code
  out=$("$bin" check --json "$@" sentinel.md 2>&1) && code=0 || code=$?
  if [[ $code -ne 0 ]]; then
    printf 'test-template: check failed (exit %s) for args %s: %s\n' \
      "$code" "$*" "$out" >&2
    printf '999999\n'
    return 0
  fi
  printf '%s\n' "$out" | grep -c '"code":' || true
}
if [[ $(count_findings --only document) -ne 1 ]]; then
  echo "test-template: --only document did not keep the finding" >&2
  exit 1
fi
if [[ $(count_findings --only nomatch) -ne 0 ]]; then
  echo "test-template: --only nomatch kept findings" >&2
  exit 1
fi
if [[ $(count_findings --skip document) -ne 0 ]]; then
  echo "test-template: --skip document kept findings" >&2
  exit 1
fi
if [[ $(count_findings --only document --skip document) -ne 0 ]]; then
  echo "test-template: --only with matching --skip kept findings" >&2
  exit 1
fi

# MCP stdio server: the notification stays silent, tools/list names both
# tools, and check/rules answer as JSON-RPC lines with the CLI's report.
mkdir -p "$tmp/mcp"
printf 'top\ndocument.example.violation marker\n' > "$tmp/mcp/doc.md"
{
  printf '%s\n' '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
  printf '%s\n' '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"rules"}}'
  printf '%s\n' '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"check","arguments":{"path":"'"$tmp"'/mcp/doc.md"}}}'
} | "$bin" mcp > "$tmp/mcp.out"
if [[ $(wc -l < "$tmp/mcp.out") -ne 3 ]]; then
  echo "test-template: mcp server did not answer exactly 3 requests" >&2
  exit 1
fi
if ! python3 - "$tmp/mcp.out" <<'PY'
import json, sys
lines = [json.loads(line) for line in open(sys.argv[1])]
tools = sorted(tool["name"] for tool in lines[0]["result"]["tools"])
assert tools == ["check", "rules"], tools
rules = json.loads(lines[1]["result"]["content"][0]["text"])
assert any(rule["code"] == "document.example.rule" for rule in rules), rules
result = lines[2]["result"]
assert result["isError"] is False, result
report = json.loads(result["content"][0]["text"])
assert report["summary"]["warnings"] == 1, report
PY
then
  echo "test-template: mcp responses are wrong" >&2
  exit 1
fi

# MCP check-key guard: mcp.rs CHECK_KEYS, the generated README argument
# list, and the design doc argument list must stay the same ordered list.
python3 - "$root/docs/design.md" README.md cli/src/mcp.rs <<'PY'
import pathlib
import re
import sys

design = pathlib.Path(sys.argv[1]).read_text(encoding="utf-8")
readme = pathlib.Path(sys.argv[2]).read_text(encoding="utf-8")
mcp_rs = pathlib.Path(sys.argv[3]).read_text(encoding="utf-8")

keys = re.findall(
    r'"([a-z]+)"',
    re.search(r"CHECK_KEYS: \[&str; \d+\] = \[(.*?)\]", mcp_rs, re.S).group(1),
)
doc_keys = re.findall(
    r"`([a-z]+)`",
    re.search(r"optional args ((?:`[a-z]+`,?\s*)+)", readme).group(1),
)
design_keys = re.findall(r"([a-z]+)\?", re.search(r"args `\{([^}]*)\}", design).group(1))
if keys != doc_keys or keys != design_keys:
    raise SystemExit(
        f"test-template: MCP check keys drifted: "
        f"mcp={keys} readme={doc_keys} design={design_keys}"
    )
PY

# Configuration: discovery disables rules (stdin too), --config replaces
# discovery, and broken configs are exit-2 errors with no report.
printf 'version = 1\n\n[rules]\ndisable = ["document"]\n' > .pjh-style.toml
if [[ $(count_findings) -ne 0 ]]; then
  echo "test-template: discovered config did not disable the rule" >&2
  exit 1
fi
if [[ $(count_findings --only document) -ne 0 ]]; then
  echo "test-template: config disable lost to --only" >&2
  exit 1
fi
if [[ $(printf 'x\ndocument.example.violation\n' | "$bin" check --stdin --json | grep -c '"code":') -ne 0 ]]; then
  echo "test-template: stdin check ignored the discovered config" >&2
  exit 1
fi
printf 'version = 1\n' > plain.toml
if [[ $(count_findings --config plain.toml) -ne 1 ]]; then
  echo "test-template: --config did not replace discovery" >&2
  exit 1
fi
set +e
out=$("$bin" check --json --config missing.toml sentinel.md 2>"$tmp/cfg.err")
cfg_code=$?
printf 'version = 9\n' > bad.toml
"$bin" check --json --config bad.toml sentinel.md >/dev/null 2>&1
bad_cfg_code=$?
set -e
if [[ $cfg_code -ne 2 ]]; then
  echo "test-template: missing --config exit code $cfg_code, want 2" >&2
  exit 1
fi
if [[ -n $out ]] || ! grep -q '^error: ' "$tmp/cfg.err"; then
  echo "test-template: missing --config printed a report or no error line" >&2
  exit 1
fi
if [[ $bad_cfg_code -ne 2 ]]; then
  echo "test-template: bad config exit code $bad_cfg_code, want 2" >&2
  exit 1
fi

set +e
out=$("$bin" check --json "$tmp/does-not-exist" 2>"$tmp/missing.err")
code=$?
set -e
if [[ $code -ne 2 ]]; then
  echo "test-template: missing path exit code $code, want 2" >&2
  exit 1
fi
if [[ -n $out ]]; then
  echo "test-template: missing path printed a report" >&2
  exit 1
fi
if ! grep -q '^error: ' "$tmp/missing.err"; then
  echo "test-template: missing path has no error line on stderr" >&2
  exit 1
fi

# Version gate: too-high min fails with an upgrade hint, bad min is an
# argument error.
set +e
hint=$("$bin" require --min 99.0.0)
code=$?
"$bin" require --min not-a-version >/dev/null 2>&1
bad_code=$?
set -e
if [[ $code -ne 1 ]]; then
  echo "test-template: too-high require exit code $code, want 1" >&2
  exit 1
fi
if [[ $hint != *https://github.com/pjh456/pjh-document-style* ]]; then
  echo "test-template: require hint is missing the repository URL" >&2
  exit 1
fi
if [[ $bad_code -ne 2 ]]; then
  echo "test-template: invalid require version exit code $bad_code, want 2" >&2
  exit 1
fi

# Docs sync: rules.md tracks CLI output, and version references track
# cli/Cargo.toml.
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null

printf 'stale row\n' >> references/rules.md
set +e
docs_out=$(python3 scripts/check-docs.py --check --binary "$bin" 2>&1)
docs_code=$?
set -e
if [[ $docs_code -ne 1 ]] || [[ "$docs_out" != *references/rules.md* ]]; then
  echo "test-template: dirty rules.md check failed to report (code $docs_code)" >&2
  exit 1
fi

python3 scripts/check-docs.py --write --binary "$bin" >/dev/null
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null

replace_once SKILL.md 'require --min 0.1.0' 'require --min v9.9.9'
set +e
ver_out=$(python3 scripts/check-docs.py --check --binary "$bin" 2>&1)
ver_code=$?
set -e
if [[ $ver_code -ne 1 ]] || [[ "$ver_out" != *SKILL.md* ]]; then
  echo "test-template: stale v-prefixed SKILL.md version check failed to report (code $ver_code)" >&2
  exit 1
fi
replace_once SKILL.md 'require --min v9.9.9' 'require --min v0.1.0'
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null
replace_once SKILL.md 'require --min v0.1.0' 'require --min 0.1.0'
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null

# Version bump: bad args are argument errors; a good bump rewrites
# Cargo.toml, Cargo.lock, and the doc references, and the drift check
# stays green.
set +e
bash scripts/bump-version.sh >/dev/null 2>&1
no_arg_code=$?
bash scripts/bump-version.sh 1.2 >/dev/null 2>&1
bad_bump_code=$?
set -e
if [[ $no_arg_code -ne 2 ]]; then
  echo "test-template: missing bump version exit code $no_arg_code, want 2" >&2
  exit 1
fi
if [[ $bad_bump_code -ne 2 ]]; then
  echo "test-template: bad bump version exit code $bad_bump_code, want 2" >&2
  exit 1
fi

cp cli/Cargo.toml "$tmp/Cargo.toml.compact"
python3 - <<'PY'
from pathlib import Path
path = Path("cli/Cargo.toml")
text = path.read_text(encoding="utf-8")
path.write_text(text.replace('version = "0.1.0"', 'version="0.1.0"'), encoding="utf-8")
PY
bash scripts/bump-version.sh 0.1.1 >/dev/null
grep -Eq '^version="0.1.1"' cli/Cargo.toml

cp cli/Cargo.lock "$tmp/Cargo.lock.root"
python3 - <<'PY'
from pathlib import Path
path = Path("cli/Cargo.lock")
text = path.read_text(encoding="utf-8")
head, marker, rest = text.partition("[[package]]\n")
block, marker, tail = rest.partition("[[package]]\n")
path.write_text(
    head + marker + block + marker + block + tail,
    encoding="utf-8",
)
PY
set +e
bash scripts/bump-version.sh 0.1.2 >"$tmp/atomic.out" 2>"$tmp/atomic.err"
atomic_code=$?
set -e
if [[ $atomic_code -ne 1 ]] || ! grep -q 'one root package block' "$tmp/atomic.err"; then
  echo "test-template: duplicate root lock did not fail bump (code $atomic_code)" >&2
  exit 1
fi
grep -Eq '^version="0.1.1"' cli/Cargo.toml
cp "$tmp/Cargo.lock.root" cli/Cargo.lock

bash scripts/bump-version.sh 0.2.0 >/dev/null
grep -Eq '^version="0.2.0"' cli/Cargo.toml
if ! grep -A1 '^name = "pjh-document-cli"$' cli/Cargo.lock | grep -q '^version = "0.2.0"$'; then
  echo "test-template: Cargo.lock root version was not bumped" >&2
  exit 1
fi
cargo metadata --manifest-path cli/Cargo.toml --locked --no-deps --format-version 1 >/dev/null
grep -q 'require --min 0.2.0' SKILL.md
grep -q 'v0.2.0' README.md
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null

# Shared contract drift guard: a second generated skill must produce the
# same twelve shared files after name normalization: Cargo.toml, eight
# src files excluding rules/example.rs, and three tests.
"$root/scripts/new-skill.sh" commit "$tmp/pjh-commit-style" >/dev/null
python3 - "$tmp/pjh-document-style" "$tmp/pjh-commit-style" <<'PY'
import pathlib
import re
import sys

first, second = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])

def normalize(path: pathlib.Path, skill: str, cli: str, crate: str, topic: str) -> str:
    text = path.read_text(encoding="utf-8")
    for old, new in [(skill, "SKILL"), (cli, "BIN"), (crate, "CRATE")]:
        text = text.replace(old, new)
    # Only topic-shaped tokens: dotted rule codes and standalone quoted
    # strings (plain and TOML-escaped). English words in comments stay.
    text = re.sub(rf"{re.escape(topic)}\.(?=[a-z])", "TOPIC.", text)
    text = text.replace(f'\\"{topic}\\"', f'\\"TOPIC\\"')
    text = text.replace(f'"{topic}"', '"TOPIC"')
    text = text.replace(f'\\"{topic}.', f'\\"TOPIC.')
    text = text.replace(f'"{topic}.', '"TOPIC.')
    # The self-test bumps the first repo's version; pin only the Cargo
    # version pins out of the diff, not version-like strings in sources.
    if path.name == "Cargo.toml":
        match = re.search(r'^version\s*=\s*"[^"]+"', text, re.M)
        if match:
            text = text[: match.start()] + 'version = "VER"' + text[match.end() :]
    elif path.name == "Cargo.lock":
        text = re.sub(
            r'(\[\[package\]\]\r?\nname = "BIN"\r?\nversion = )"[^"]+"',
            r'\1"VER"',
            text,
            count=1,
        )
    # rustfmt wraps on pre-normalization line width, so topic length leaks
    # into indentation and line breaks; compare with whitespace removed.
    return re.sub(r"\s+", "", text)

def collect(root: pathlib.Path, skill: str, cli: str, crate: str, topic: str) -> dict:
    files = {}
    for path in sorted(root.rglob("*")):
        rel = path.relative_to(root)
        parts = rel.parts
        if parts[0] != "cli" or not path.is_file():
            continue
        if len(parts) == 2:
            if parts[1] != "Cargo.toml":
                continue
        elif parts[1] not in ("src", "tests"):
            continue
        # The example rule is topic-specific by design.
        if rel.as_posix() == "cli/src/rules/example.rs":
            continue
        files[rel.as_posix()] = normalize(path, skill, cli, crate, topic)
    return files

left = collect(first, "pjh-document-style", "pjh-document-cli", "pjh_document_cli", "document")
right = collect(second, "pjh-commit-style", "pjh-commit-cli", "pjh_commit_cli", "commit")
if sorted(left) != sorted(right):
    raise SystemExit(f"test-template: cli file sets drifted: {sorted(set(left) ^ set(right))}")
for name in sorted(left):
    if left[name] != right[name]:
        raise SystemExit(f"test-template: shared contract file drifted: {name}")
print("test-template: shared contract files are identical")
PY

echo "test-template: ok"
