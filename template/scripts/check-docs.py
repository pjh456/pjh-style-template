#!/usr/bin/env python3
"""Keep generated docs in sync with the CLI.

`references/rules.md` is exactly the output of `<cli> rules --markdown`,
and `SKILL.md`, `README.md`, and `install.sh` may only mention the
version pinned in `<cli-dir>/Cargo.toml`. `--write` regenerates
`references/rules.md`; `--check` (the default) fails on drift. CI runs
the check.
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # Python < 3.11, e.g. the macOS system python3
    tomllib = None

ROOT = Path(__file__).resolve().parents[1]
HISTORICAL_MARKER = "docs-drift: historical-version"
SEMVER = r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?"
TOKEN_RE = re.compile(rf"(?<![0-9A-Za-z])v?{SEMVER}\b")
PACKAGE_VERSION_RE = re.compile(rf"^{SEMVER}$")
MIN_GATE_RE = re.compile(rf"require\s+--min\s+v?{SEMVER}")
TABLE_RE = re.compile(r"^\[([A-Za-z0-9_.-]+)\]\s*(?:#.*)?$")


def fail_tool(message: str) -> None:
    print(f"check-docs: error: {message}", file=sys.stderr)
    raise SystemExit(2)


def run_rules_markdown(binary: str | None, manifest: Path) -> str:
    if binary is not None:
        path = Path(binary)
        if not path.is_file():
            resolved = shutil.which(binary)
            if resolved is None:
                fail_tool(f"binary not found: {binary}")
            path = Path(resolved)
        command = [str(path), "rules", "--markdown"]
    else:
        if not manifest.is_file():
            fail_tool(f"Cargo.toml not found: {manifest}")
        command = [
            "cargo",
            "run",
            "--quiet",
            "--locked",
            "--manifest-path",
            str(manifest),
            "--",
            "rules",
            "--markdown",
        ]
    try:
        done = subprocess.run(command, capture_output=True, text=True, check=False)
    except OSError as error:
        fail_tool(f"cannot run {command[0]}: {error}")
    if done.returncode != 0:
        detail = done.stderr.strip() or done.stdout.strip() or f"exit {done.returncode}"
        fail_tool(f"`{' '.join(command)}` failed: {detail}")
    return done.stdout


def scan_package_version(text: str) -> str | None:
    in_package = False
    for line in text.splitlines():
        table = TABLE_RE.match(line)
        if table:
            in_package = table.group(1) == "package"
            continue
        if in_package:
            match = re.match(r'^version\s*=\s*"([^"]*)"', line.strip())
            if match:
                return match.group(1)
    return None


def read_version(manifest: Path) -> str:
    try:
        text = manifest.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as error:
        fail_tool(f"cannot read {manifest}: {error}")
    if tomllib is not None:
        try:
            data = tomllib.loads(text)
        except tomllib.TOMLDecodeError as error:
            fail_tool(f"cannot read {manifest}: {error}")
        version = (data.get("package") or {}).get("version")
    else:
        version = scan_package_version(text)
    if not isinstance(version, str) or not PACKAGE_VERSION_RE.match(version):
        fail_tool(f"{manifest} has no semver [package] version")
    return version


def check_version_refs(version: str) -> list[str]:
    problems: list[str] = []
    for name in ("SKILL.md", "README.md", "install.sh"):
        path = ROOT / name
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        for number, line in enumerate(text.splitlines(), start=1):
            if HISTORICAL_MARKER in line:
                continue
            for token in TOKEN_RE.findall(line):
                bare = token[1:] if token.startswith("v") else token
                if bare != version:
                    problems.append(
                        f"{name}:{number}: version {token} != {version} in cli Cargo.toml"
                    )
        if name == "SKILL.md" and not MIN_GATE_RE.search(text):
            problems.append("SKILL.md: missing a `require --min <version>` gate")
    return problems


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="fail on drift (default)")
    mode.add_argument("--write", action="store_true", help="regenerate references/rules.md")
    parser.add_argument(
        "--cli-dir", default="cli", help="CLI crate directory under the repo root"
    )
    parser.add_argument(
        "--binary", help="run this CLI binary instead of `cargo run`"
    )
    args = parser.parse_args(argv)

    manifest = ROOT / args.cli_dir / "Cargo.toml"
    version = read_version(manifest)
    markdown = run_rules_markdown(args.binary, manifest)
    problems = check_version_refs(version)

    rules_path = ROOT / "references" / "rules.md"
    if args.write:
        rules_path.parent.mkdir(parents=True, exist_ok=True)
        rules_path.write_text(markdown, encoding="utf-8")
        print(f"check-docs: wrote {rules_path.relative_to(ROOT)}")
    else:
        current = rules_path.read_text(encoding="utf-8") if rules_path.is_file() else None
        if current != markdown:
            problems.append(
                "references/rules.md differs from `rules --markdown`; "
                "run scripts/check-docs.py --write"
            )

    if problems:
        for problem in problems:
            print(f"check-docs: {problem}", file=sys.stderr)
        return 1
    rule_count = sum(1 for line in markdown.splitlines()[2:] if line.startswith("|"))
    print(f"check-docs: ok (version {version}, {rule_count} rules)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
