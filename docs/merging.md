# Merging generated skills into one style skill

Status: Phase 8 planning record. `docs/design.md` stays the contract; this
document describes how the series of generated `pjh-<topic>-style` skills
folds into one complete personal style skill, and what a merge rehearsal
looks like. No code, config, or workflow change happens until a merge.

## When to merge

Do not merge or extract a shared core prematurely. Generated repositories
stay self-contained until one of these triggers fires:

- Two or more skills need the same non-rule change, meaning an edit to the
  shared contract files (`lib.rs`, `report.rs`, `format.rs`,
  `context.rs`, `config.rs`, `mcp.rs`, `main.rs`) that is not about rules.
- Config, MCP, or report contract duplication starts to hurt: drifted
  schemas, divergent exit codes, or copy-paste fixes across skills.
- The unified skill is actually starting: one repo, one CLI, one skill
  description covering several topics.

Until then, each generated repo evolves alone; a duplicated contract file
is cheaper than a speculative shared crate.

## Portable state before merging

Every rule module is already portable when the merge happens; verify all
of this first:

- Rules depend only on library types: `Context`, `Finding`, `Rule`,
  `RuleMeta`, `Severity`, and `anyhow::Result`. No CLI imports.
- Rule codes are namespaced `<topic>.<area>.<rule>`, so prefix filtering
  and `rules.disable` scope a domain without collisions.
- Config is the shared `.pjh-style.toml` (schema version 1).
- The report schema version is `"1"` everywhere.
- The MCP server calls the library directly, with no subprocess.

## Target unified architecture

One workspace repo:

- `crates/core` (`pjh-style-core`): `Context`/`SourceFile`/`LoadOptions`,
  `Config`, `Finding`/`Rule`/`RuleMeta`/`Severity`, report plus
  rendering, `check_with_options`, and the MCP JSON-RPC server
  primitives.
- Per-domain rule crates or modules: `commit`, `document`, `pr`,
  `review`, and later topics, each owning its `rules/` modules and its
  compile-time registry.
- A thin facade CLI binary, e.g. `pjh-style-cli`, plus the skill docs.
- `pjh-style-template` remains the source of scaffolding for new
  domains; it does not become the merged runtime.

Dependency choice stays high level until the merge: path dependencies
inside the workspace, git dependencies only when a domain crate must be
consumed outside the workspace, and no crates.io publishing plan.

### CLI grouping

Group by domain: `pjh-style <domain> check ...` and
`pjh-style <domain> rules ...`. Keep the shared flags, the exit codes
0/1/2, and JSON report schema `"1"` unchanged; `--only`/`--skip` prefix
filtering already scopes a domain via the namespaced rule codes.

Input types per domain: commit and PR rules take body text via stdin or
file, document rules take paths, and review rules will take a diff or
text (future). All of them reuse `Context`/`LoadOptions` and the
`.pjh-style.toml` discovery, so input handling does not fork per domain.

Keep each skill's standalone binary working during the transition; the
facade is added first, the old bins are removed last.

### MCP composition

Recommended: one shared `mcp` module that generates the tool list from
the same compile-time domain registry the CLI uses, exposing one tool
per domain per operation, named `<domain>_check` and `<domain>_rules`
(lowercase snake_case, the tool naming constraint), e.g. `commit_check`,
`document_rules`. Registry generation is preferred over a thin router
with a domain enum because it keeps one dispatch path: the envelope, the
`isError` semantics, and every input schema are built once, so schemas
cannot drift between domains. The router alternative stays viable if
per-domain argument shapes diverge enough to need separate handlers.

Preserve the report JSON and the `isError` semantics: tool failures
travel the `isError: true` channel, notifications get no response, and
the server keeps calling the library directly with no subprocess
shell-out.

### Config

One `.pjh-style.toml` remains valid across the merged skill.
`[rules].disable` prefixes are already namespaced per topic, and the
`ignore` globs are shared. Per-domain config sections are possible
future work, but only through a config schema version bump, never as new
silent keys.

### Docs and version sync

- One bump-version source: the workspace version, replacing the
  per-skill `cli/Cargo.toml` pin.
- Rule docs are generated per domain from that domain's
  `rules --markdown`; `check-docs` extends to check one table per
  domain.
- The release workflow needs to build a workspace or multiple binaries;
  that is a follow-up done when merging, not today.
- The tested single-skill workflows and scripts stay the baseline; the
  merge changes them only where the workspace forces it.

## Mechanical migration steps

Fold one generated skill into the unified repo:

1. Copy `cli/src/rules/*.rs` domain modules, including their rule tests,
   into the domain crate; replace `crate::{...}` imports with the core
   re-exports.
2. Register the rules in the domain registry; keep `RuleMeta`
   codes, titles, and severities exactly as they were.
3. Replace `ExampleRule` sentinel behavior and its tests with the real
   rule fixtures.
4. Regenerate `references/rules.md` with `rules --markdown`; keep the
   `scripts/check-docs.py` rules-table and version checks in place.
5. Move the CLI flags and behaviors onto the shared facade subcommand.
6. Update the MCP tool list from the registry.
7. Adapt the old skill's tests (`cli.rs`, `config.rs`, `mcp.rs`) to the
   domain; the shared contract tests move to core once.

## Contracts that must not drift

- `CheckReport` JSON schema version `"1"`, with `fix` omitted when
  absent.
- Severity string values `error` and `warning`.
- Findings sort order `(path, line, code, message)`.
- Exit codes 0 (pass), 1 (check failed), 2 (argument/config/IO error).
- A panicking rule is contained as a rule error: exit `2` on the CLI,
  `isError: true` on MCP, server keeps serving.
- Single-line `error: ` diagnostics on stderr for exit-2 failures.
- GitHub output percent-escapes message and path values.
- Config schema version 1 with `deny_unknown_fields`.
- MCP `initialize`/`tools/list`/`tools/call` envelope and the tool
  error `isError` channel.

## Merge acceptance rehearsal

Generate two temp skills and prove the shared contract is identical
before moving any code:

```sh
scripts/new-skill.sh document <tmp>/pjh-document-style
scripts/new-skill.sh commit <tmp>/pjh-commit-style
```

Then check:

1. Normalize the skill/bin/crate/topic names in
   `cli/src/{lib,report,format,context,config,mcp,main}.rs` of both
   skills and diff them; the shared contract must be byte-identical.
2. Build both CLIs with `--locked`, run them on the same fixture, and
   compare the JSON reports (modulo topic code and line number) and the
   exit codes 0/1/2.
3. Compare config behavior (`rules.disable` by prefix, bad version
   exits 2) and the MCP `initialize`/`tools/list`/`rules` responses.
4. Run `scripts/test-template.sh` as the baseline generator check.

The intended result: every generated skill starts from the identical
shared contract; only rules, docs, and topic names differ.

### Rehearsal record (2026-12-25, `document` + `commit`)

Ran the steps above with two temp skills, then deleted the temp
directory. Results: the 12 shared files (Cargo.toml, eight src files
excluding `rules/example.rs`, and three tests) were identical after name
normalization; both CLIs built with `--locked`; JSON reports on one
two-sentinel fixture were identical after topic/line normalization; exit
codes matched (clean 0, `--strict` 1, missing path 2); `rules.disable`
and bad-config-version behavior matched; MCP responses were identical
after normalization; `scripts/test-template.sh` passed (56 tests).

The shared-file diff of step 1 is now automated: `scripts/test-template.sh`
generates a second skill (topic `commit`), normalizes the skill/bin/crate/
topic names, and diffs the 12 shared files (Cargo.toml, eight src files
excluding `rules/example.rs`, and three tests) on every run.

## Risks and boundaries

- No plugin system or runtime registry loading; the compile-time domain
  registry is enough.
- Merged crates invite core/rule version skew and a more complex release
  workflow; keep each skill standalone until the unified skill is truly
  ready.
- Diff/commit/review rules will need richer input metadata (base
  branch, commit trailers, diff hunks) later; add it as backward
  compatible API additions, or bump the report/config schema
  intentionally.
