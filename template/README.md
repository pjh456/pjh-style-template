# __SKILL_NAME__

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](https://github.com/the-shop/mitnc/blob/main/LICENSE)

Agent skill that writes and checks __TOPIC__ in pjh456's style. Trigger
it naturally with phrases like "pjh __TOPIC__ style" or "apply pjh
__TOPIC__ rules"; there is no need to name the skill.

## Features

- Rule-driven skill with a companion Rust CLI (`__CLI_BIN__`).
- Rules live in `references/` and are loaded only when needed.
- Fill-in templates live in `templates/` and keep the output shape
  consistent.
- `__CLI_BIN__ check --strict` is the deterministic gate for the style.
- Shared CI and release workflows come from `pjh-style-template`.

## Structure

- [SKILL.md](SKILL.md) — workflow, hard rules, and self-check; always
  loaded.
- `references/` — rule catalog; start at
  [references/README.md](references/README.md).
- `templates/` — fill-in templates; start at
  [templates/README.md](templates/README.md).
- [cli/](cli/Cargo.toml) — `__CLI_BIN__` library and binary; rules
  live in `cli/src/rules/`.

## Installation

Install the CLI with the installer (macOS and Linux, checksum
verified):

```sh
curl -fsSL https://raw.githubusercontent.com/pjh456/__SKILL_NAME__/main/install.sh | sh
```

It downloads the latest release for your platform, verifies the SHA-256
checksum, and installs into `~/.local/bin`. Pin a version or pick a
directory with `--version` and `--bin-dir`:

```sh
curl -fsSL https://raw.githubusercontent.com/pjh456/__SKILL_NAME__/main/install.sh | sh -s -- --version v0.1.0 --bin-dir ~/.local/bin
```

On Windows there is no installer path; download the `.zip` for your
target from the release page, extract it, and put the `.exe` on your
PATH.

Install the skill with the skills CLI:

```sh
npx skills add pjh456/__SKILL_NAME__
npx skills add pjh456/__SKILL_NAME__ -g
```

Build the CLI from a checkout:

```sh
cargo install --path cli
__CLI_BIN__ require --min 0.1.0
```

Release binaries are attached to `v*` tags.

## Checks

```sh
__CLI_BIN__ check --strict
__CLI_BIN__ rules --markdown
```

## MCP

`__CLI_BIN__ mcp` runs a stdio JSON-RPC 2.0 server that calls the CLI
library directly — no subprocess, one response line per request. Two
tools:

- `check`: optional args `path`, `text`, `name`, `config`, `only`,
  `skip`, `strict`, `format`. Checks the file or directory at `path`
  (default `.`, relative to the server working directory) or the
  in-memory `text` labelled by `name` (default `<stdin>`); the two are
  mutually exclusive. `config` loads one config file instead of
  discovery. `format` defaults to `json`. The result is `isError: true`
  when the check fails (any error, or warnings under `strict`) or on
  tool/config/IO errors.
- `rules`: no arguments; returns the rule metadata as a JSON array.

Notifications get no response; tool failures travel the `isError`
channel instead of ending the server.

## Docs sync

`references/rules.md` is generated from `__CLI_BIN__ rules --markdown`. Run
`python3 scripts/check-docs.py --write` to regenerate it, and
`python3 scripts/check-docs.py --check` (what CI runs) to fail when the
table drifts or when version references in `SKILL.md`, `README.md`, and
`install.sh` disagree with `cli/Cargo.toml`.

## Release

Cut a release with a version bump that syncs every reference in one
step:

```sh
scripts/bump-version.sh X.Y.Z
```

It updates `cli/Cargo.toml`, the root package in `cli/Cargo.lock`, and
the version references in `SKILL.md`, `README.md`, and `install.sh`,
then runs the docs drift check. Review the diff, commit it, and push
the matching `vX.Y.Z` tag to publish.

## Configuration

`__CLI_BIN__ check` reads `.pjh-style.toml`, discovered by walking upward
from the current directory. `--config <PATH>` loads exactly that file; a
missing or broken config exits `2` with one `error:` line and no report.

```toml
version = 1
ignore = ["__TOPIC__/**", "*.generated.md"]

[rules]
disable = ["__TOPIC__.example"]
```

- `version` must be `1`; unknown keys, invalid globs, and empty
  `rules.disable` entries are errors.
- `ignore` globs skip files found while walking directories; explicitly
  passed files are always checked.
- `rules.disable` drops rules by code prefix, even when `--only` matches.

## License

Distributed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE),
SPDX identifier `LicenseRef-MITNC-1.0`. See [LICENSE](LICENSE) for the
full terms.
