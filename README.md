# pjh-style-template

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](https://github.com/the-shop/mitnc/blob/main/LICENSE)

Template repository for CLI-backed `pjh-*-style` skills. It holds the
skill skeleton, a Rust CLI model, a generator script, and the shared
GitHub Actions workflows that every generated skill calls.

## What it gives you

- `template/` — a complete new-skill repository: `SKILL.md`,
  `README.md`, `LICENSE`, `.gitignore`, the `references/` rule catalog,
  the `templates/` fill-in templates, `install.sh`, docs/version sync
  scripts, and thin caller workflows.
- `template/cli/` — a self-contained Rust CLI with a rule registry: one
  rule per module under `src/rules/`, shared `Context` and `Finding`
  types independent of CLI parsing, and `rules --markdown` to export
  the rule table for `references/rules.md`.
  - Inputs: directories, files, and stdin (`--stdin --name`), combined
    into one deterministic context.
  - Reports: schema-versioned JSON (`schema_version: "1"`) with
    `--format human|json|github`; `--json` is a shorthand for
    `--format json`.
  - Filtering: repeatable `--only`/`--skip` rule-code prefixes, plus
    `.pjh-style.toml` config with `ignore` globs and `rules.disable`.
  - Tests: `cli/tests/` covers the CLI surface, config handling, and
    the MCP server; `cli/Cargo.lock` and `--locked` pin the dependency
    tree.
- `scripts/new-skill.sh` — copies the template (excluding build
  artifacts), replaces placeholders, and initializes git. Example:
  `scripts/new-skill.sh document ../pjh-document-style` creates skill
  `pjh-document-style`, CLI `pjh-document-cli`, crate
  `pjh_document_cli`.
- `scripts/test-template.sh` — generator self-test: aliases, generated
  layout, leftover placeholders, CLI tests, CLI smokes, docs drift,
  the version bump, and the shared contract file diff between two
  generated skills.
- `.github/workflows/skill-ci.yml` — reusable workflow: formatting,
  clippy, tests on Ubuntu/macOS/Windows, and a docs/version drift job.
- `.github/workflows/skill-release.yml` — reusable workflow: verifies
  the tag against `cli/Cargo.toml` before building six targets with
  `--locked`, and uploads archives with SHA256 checksums.
- `.github/workflows/template-ci.yml` — syntax-checks the helper
  scripts and runs the self-test on every push and pull request.

## Structure

```text
.
├── .github/workflows/
│   ├── skill-ci.yml
│   ├── skill-release.yml
│   └── template-ci.yml
├── docs/
│   ├── design.md
│   └── merging.md
├── template/
│   ├── SKILL.md
│   ├── README.md
│   ├── LICENSE
│   ├── .gitignore
│   ├── install.sh
│   ├── references/
│   ├── templates/
│   ├── scripts/
│   │   ├── check-docs.py
│   │   └── bump-version.sh
│   ├── cli/
│   │   ├── Cargo.toml
│   │   ├── Cargo.lock
│   │   ├── src/
│   │   │   ├── lib.rs / main.rs / context.rs / config.rs
│   │   │   ├── report.rs / format.rs / mcp.rs
│   │   │   └── rules/
│   │   └── tests/
│   │       └── cli.rs / config.rs / mcp.rs
│   └── .github/workflows/
│       ├── ci.yml
│       └── release.yml
└── scripts/
    ├── new-skill.sh
    └── test-template.sh
```

## Create a skill

```sh
scripts/new-skill.sh <topic> [destination]
```

`<topic>` may carry the `pjh-` prefix and/or the `-style` suffix
(`document`, `document-style`, `pjh-document`, and
`pjh-document-style` all produce `pjh-document-style`); the bare name
must match `[a-z0-9]+(-[a-z0-9]+)*`. An existing empty destination is
accepted; a non-empty one is rejected. After generation:

1. Fill the real rules in `SKILL.md`, `references/`, and `templates/`.
2. To add a CLI rule, create one module under `cli/src/rules/`,
   implement `Rule` with `meta()` and `check()`, and register it in
   `cli/src/rules/mod.rs`. Then run
   `python3 scripts/check-docs.py --write` to regenerate
   `references/rules.md` from the CLI.
3. Run `cargo test --manifest-path cli/Cargo.toml --locked` and commit.

The CLI doubles as a stdio MCP server: `pjh-<topic>-cli mcp` exposes
`check` and `rules` tools over JSON-RPC 2.0, calling the library
directly.

Cut a release with `scripts/bump-version.sh X.Y.Z`, which updates
`cli/Cargo.toml`, the root package in `cli/Cargo.lock`, and every
version reference, then runs the docs drift check; commit the diff and
push the matching `vX.Y.Z` tag to publish.

Do not create new skills through GitHub's "Use this template" button:
the generated repository would copy the shared workflows into itself.
Use `scripts/new-skill.sh` so the new repository keeps only the thin
caller workflows.

## Shared CI

Every generated repository has two small callers:

```yaml
# .github/workflows/ci.yml
jobs:
  ci:
    uses: pjh456/pjh-style-template/.github/workflows/skill-ci.yml@v1
    with:
      cli_dir: cli
```

`skill-ci.yml` runs formatting, clippy, and tests on Ubuntu, macOS, and
Windows, plus a docs job that runs
`python3 scripts/check-docs.py --check` so `references/rules.md` and
the version references stay in sync with the CLI.

```yaml
# .github/workflows/release.yml
permissions:
  contents: write
jobs:
  release:
    uses: pjh456/pjh-style-template/.github/workflows/skill-release.yml@v1
    with:
      cli_dir: cli
      binary: pjh-<topic>-cli
```

`skill-release.yml` runs on `v*` tags. A verify job checks that the tag
equals the `cli/Cargo.toml` version before any build starts; the six
target jobs then build with `--locked`, stage each archive plus its
SHA256 checksum outside the source tree, and upload only those assets.
The verify parser requires Python 3.11+ `tomllib`; `check-docs.py` and
`bump-version.sh` have a line-parsing fallback when it is unavailable.

### Private repository access

Other private repositories can call these workflows only after this
repository grants access:

**Settings → Actions → General → Access → Accessible from repositories
owned by 'pjh456' user**

Caller repositories also need Actions enabled. The called workflows use
no secrets beyond the caller's `GITHUB_TOKEN`.

### Versioning

Callers reference `@v1`. Move the `v1` tag for compatible workflow
changes and create `v2` when inputs or behavior change incompatibly.

## Self-test

```sh
scripts/test-template.sh
```

Run this after changing `template/` or `scripts/`. It needs Bash,
Python 3.11+ (for `tomllib`), git, and the Rust toolchain with
`rustfmt` and `clippy`.

## License

Distributed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE),
SPDX identifier `LicenseRef-MITNC-1.0`. See [LICENSE](LICENSE) for the
full terms.