#!/usr/bin/env bash
# Generate a temporary skill from template/ and test its CLI.
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/pjh-style-template.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

bash -n "$root/scripts/new-skill.sh"
bash -n "$root/scripts/test-template.sh"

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

if grep -R --exclude-dir=.git --exclude-dir=target -nE '__[A-Z_]+__' .; then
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

if [[ ! -f cli/src/lib.rs ]] || [[ ! -f cli/src/main.rs ]]; then
  echo "test-template: generated CLI sources are missing" >&2
  exit 1
fi

if [[ ! -f cli/Cargo.lock ]]; then
  echo "test-template: generated Cargo.lock is missing" >&2
  exit 1
fi

cargo fmt --manifest-path cli/Cargo.toml --all -- --check
cargo clippy --manifest-path cli/Cargo.toml --all-targets --locked -- -D warnings
cargo test --manifest-path cli/Cargo.toml --all-targets --locked

cargo build --manifest-path cli/Cargo.toml --locked

bin="$tmp/pjh-document-style/cli/target/debug/pjh-document-cli"
# Root check now finds sentinel text inside the generated cli/ sources, so
# this smoke only asserts the report shape, not a clean exit under --strict.
check_json=$("$bin" check --json)
if ! python3 -c 'import json, sys; data = json.loads(sys.argv[1]); assert data["schema_version"] == "1"; assert isinstance(data["files_checked"], int); assert isinstance(data["summary"]["errors"], int) and isinstance(data["summary"]["warnings"], int); assert isinstance(data["findings"], list)' "$check_json" 2>/dev/null; then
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
  "$bin" check --json "$@" sentinel.md | grep -c '"code":' || true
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

sed -i 's/require --min 0\.1\.0/require --min v9.9.9/' SKILL.md
set +e
ver_out=$(python3 scripts/check-docs.py --check --binary "$bin" 2>&1)
ver_code=$?
set -e
if [[ $ver_code -ne 1 ]] || [[ "$ver_out" != *SKILL.md* ]]; then
  echo "test-template: stale v-prefixed SKILL.md version check failed to report (code $ver_code)" >&2
  exit 1
fi
sed -i 's/require --min v9\.9\.9/require --min v0.1.0/' SKILL.md
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null
sed -i 's/require --min v0\.1\.0/require --min 0.1.0/' SKILL.md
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

bash scripts/bump-version.sh 0.2.0 >/dev/null
grep -q '^version = "0.2.0"' cli/Cargo.toml
if ! grep -A1 '^name = "pjh-document-cli"$' cli/Cargo.lock | grep -q '^version = "0.2.0"$'; then
  echo "test-template: Cargo.lock root version was not bumped" >&2
  exit 1
fi
cargo metadata --manifest-path cli/Cargo.toml --locked --no-deps --format-version 1 >/dev/null
grep -q 'require --min 0.2.0' SKILL.md
grep -q 'v0.2.0' README.md
python3 scripts/check-docs.py --check --binary "$bin" >/dev/null

echo "test-template: ok"
