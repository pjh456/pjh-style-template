# pjh-style-template

[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](https://github.com/the-shop/mitnc/blob/main/LICENSE)

Template repository for CLI-backed `pjh-*-style` skills. It holds the
skill skeleton, a Rust CLI model, a generator script, and the shared
GitHub Actions workflows that every generated skill calls.

## What it gives you

- `template/` — a complete new-skill repository: `SKILL.md`, `README.md`,
  `LICENSE`, `references/`, `templates/`, `.gitignore`, a Rust CLI crate,
  and thin caller workflows.
- `template/cli/` — rule registry design: one rule per module under
  `src/rules/`, a shared `Context`, `Finding` builders, and
  `cli rules --markdown` to export the rule table for
  `references/rules.md`.
- `scripts/new-skill.sh` — copies the template, replaces placeholders,
  and initializes git. Example:
  ```sh
  scripts/new-skill.sh document ../pjh-document-style
  ```
  Created names for that example are skill `pjh-document-style`, CLI
  `pjh-document-cli`, crate `pjh_document_cli`.
- `scripts/test-template.sh` — generates a temporary skill, checks for
  leftover placeholders, and runs formatting, clippy, tests, and CLI
  smoke checks.
- `.github/workflows/skill-ci.yml` — reusable workflow for formatting,
  clippy, and tests on Ubuntu, macOS, and Windows.
- `.github/workflows/skill-release.yml` — reusable workflow for tagged
  releases: builds six targets, checks the tag against `Cargo.toml`,
  and uploads archives with SHA256 checksums.
- `.github/workflows/template-ci.yml` — runs the generator self-test on
  every push and pull request.

## Structure

```text
.
├── .github/workflows/
│   ├── skill-ci.yml
│   ├── skill-release.yml
│   └── template-ci.yml
├── template/
│   ├── SKILL.md
│   ├── README.md
│   ├── LICENSE
│   ├── references/
│   ├── templates/
│   ├── cli/
│   └── .github/workflows/{ci.yml,release.yml}
└── scripts/
    ├── new-skill.sh
    └── test-template.sh
```

## Create a skill

```sh
scripts/new-skill.sh <topic> [destination]
```

The script strips an optional `pjh-` prefix and `-style` suffix from
`<topic>`, rejects names outside `[a-z0-9]+(-[a-z0-9]+)*`, and refuses
to write into a non-empty destination. After generation, fill the real
rules in `SKILL.md`, `references/`, and `templates/`, then commit.

To add a CLI rule, create one module under `cli/src/rules/`, implement
`Rule` with `meta()` and `check()`, and add it to the registry in
`cli/src/rules/mod.rs`. `check()` runs every registered rule and
`rules --markdown` prints the metadata table for `references/rules.md`.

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

Release runs on `v*` tags; the tag must equal the CLI crate version in
`cli/Cargo.toml`.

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

Run this after changing `template/` or `scripts/new-skill.sh`. It needs
Bash, Python 3, and the Rust toolchain with `rustfmt` and `clippy`.

## License

Distributed under the [MIT + NO CLAUDE License (MITNC-1.0)](LICENSE),
SPDX identifier `LicenseRef-MITNC-1.0`. See [LICENSE](LICENSE) for the
full terms.
