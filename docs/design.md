# pjh-style-template design contract

Status: accepted as the Phase 0 contract. Phases 1-8 implement it in order.
A phase may only change behavior described here; contract changes require a
reviewed update to this document before code changes.

## Goals and non-goals

The template generates standalone `pjh-<topic>-style` skill repositories.
Every generated repository owns a self-contained Rust CLI crate, rule modules,
docs/templates, install and docs-drift scripts, tests, and thin caller
workflows for shared CI and release.

Short-term goals:

- Support repo/file/stdin inputs with deterministic reports and exit codes.
- Keep rule modules and the reporting core independent from CLI parsing so
  later tools (MCP, a merged style skill) can reuse them.
- Keep docs, rule catalog, and version references synchronized in CI.

Non-goals for the first template version:

- No cross-repository shared core crate yet. Rule modules stay portable by
  contract; extraction happens only after real skills show repeated needs.
- No plugin system, no daemon, no HTTP server, no auto-fix in Phases 1-2.

## Dependency policy

Runtime crates allowed by default: `anyhow`, `clap` (derive), `semver`,
`serde` (derive), `serde_json`. Phase 3 may add `toml` and `globset`.
Dev-dependencies allowed: `assert_cmd`, `tempfile`. Any other dependency needs
an explicit contract update first.

## Generated repository layout

```text
SKILL.md
README.md
LICENSE
.gitignore
references/{README.md,rules.md}
templates/{README.md,example.md}
scripts/{check-docs.py,bump-version.sh}
install.sh
cli/
  Cargo.toml
  Cargo.lock
  src/{lib.rs,main.rs,context.rs,config.rs,format.rs,report.rs,mcp.rs,
       rules/{mod.rs,example.rs}}
  tests/{cli.rs,config.rs,mcp.rs}
.github/workflows/{ci.yml,release.yml}
```

Placeholders: `__SKILL_NAME__`, `__TOPIC__`, `__CLI_BIN__`, `__CRATE_NAME__`.
Phase 5 may add `__OWNER__`; until then owner is `pjh456`.

## CLI contract

Commands: `check`, `rules`, `require`. Phase 6 adds `mcp`.

Exit codes:

- `0`: check passed, or version gate passed.
- `1`: check failed (errors, or any finding under `--strict`), or version gate
  failed.
- `2`: invalid arguments, invalid config/version, IO/UTF-8 error, rule error,
  or serialization error. Runtime errors print one diagnostic line to stderr
  beginning with `error: ` and never print a partial report; clap argument
  errors use clap's standard multi-line `error:` block.

### `check`

```text
__CLI_BIN__ check [PATH]... [--stdin] [--name <LOGICAL_PATH>]
    [--config <PATH>] [--strict] [--json] [--format human|json|github]
    [--only <PREFIX>]... [--skip <PREFIX>]...
```

- With no `PATH` and no `--stdin`, the input path defaults to `.`.
- `--stdin` reads one UTF-8 text document from stdin and conflicts with
  positional `PATH`. `--name` is only valid with `--stdin`, defaults to
  `<stdin>`, and names the logical source path in findings.
- Each positional `PATH` may be a directory or a regular file; multiple paths
  are allowed and combined into one context.
- Path display uses `/` separators, strips a leading `./`, and keeps the
  directory path prefix when a directory other than `.` is supplied (for
  example `docs/README.md`). Explicit file paths keep the supplied path
  normalized the same way.
- Explicit path errors (missing path, unreadable explicitly named file, non
  UTF-8 explicitly named file) exit `2`. During directory traversal, symlinks
  are skipped, non-UTF-8 regular files are skipped, and other IO errors exit
  `2`.
- Default skipped directory names: `.git`, `target`, `node_modules`, `dist`,
  `build`, `.cache`, `vendor`, `.venv`.
- `files_checked` is the number of loaded `SourceFile`s (stdin counts as one);
  a valid empty directory is allowed and reports `0` files.
- `--only` and `--skip` are repeatable non-empty rule-code prefixes. A rule
  runs only when it matches every `--only` prefix (if any) and no `--skip`
  prefix. Filtering match is `rule.code.starts_with(prefix)`.
- `--strict` makes any finding (warning or error) fail with exit `1`.
- `--format` selects output (default `human`). `--json` is a shorthand alias
  for `--format json` and conflicts with `--format`.
- Human output:
  - no findings: `checked N files: ok`
  - findings: one line per finding
    `path:line: severity: message [code]`, followed by an indented
    `  fix: ...` line when a fix exists, then
    `checked N files: E error(s), W warning(s)`.
  - `path`, `message`, and `fix` values render `\n` as `␊` so each
    finding stays on exactly one line.
- GitHub output: one workflow-command line per finding, no summary:
  `::error file=<path>,line=<line>::<message> [<code>]` or
  `::warning file=<path>,line=<line>::<message> [<code>]`. Message and
  path are percent-escaped for workflow commands: `%` becomes `%25`,
  `\r` becomes `%0D`, and `\n` becomes `%0A` in both; the path also
  escapes `:` as `%3A` and `,` as `%2C`.
- JSON output: pretty-printed `CheckReport` matching the schema below.
  Reports are printed even when the exit code is `1`.

### `rules`

- Default: `code: title (severity)` per rule.
- `--markdown`: exact Markdown table used by `references/rules.md`:

```markdown
| Code | Rule | Severity |
| --- | --- | --- |
| `code` | Title | warning |
```

- `--json`: pretty-printed JSON array of `RuleMeta` (`code`, `title`,
  `severity`), lowercase severity. `--markdown` and `--json` conflict.

### `require`

```text
__CLI_BIN__ require --min <VERSION> [--json]
```

- Accepts semver with an optional single leading `v`.
- Compares package version (`CARGO_PKG_VERSION`) with normal semver ordering.
- Failure exits `1` and prints an upgrade hint containing
  `CARGO_PKG_REPOSITORY`.
- Invalid `--min` exits `2`.
- `--json` prints `{"current":"...","min":"...","ok":true|false}`.

## Input model

```rust
pub struct LoadOptions {
    pub ignore: Vec<String>, // glob patterns; used from Phase 3, empty in Phase 1
}

pub struct SourceFile { /* private: path, text */ }
impl SourceFile {
    pub fn new(path: impl Into<std::path::PathBuf>, text: impl Into<String>) -> Self;
    pub fn path(&self) -> &std::path::Path;
    pub fn text(&self) -> &str;
}

pub struct Context { /* sorted files */ }
impl Context {
    pub fn from_paths(
        paths: &[std::path::PathBuf],
        options: &LoadOptions,
    ) -> anyhow::Result<Self>;
    pub fn from_text(name: impl Into<String>, text: impl Into<String>) -> Self;
    pub fn files(&self) -> &[SourceFile];
}
```

`Context::from_paths` is deterministic: files are sorted by display
path, and a display path loaded more than once (repeated or overlapping
explicit paths) is kept once.
`Context` and `SourceFile` must stay constructible without the CLI so tests and
future MCP/merged tools can call them directly.

## Rule model

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity { Error, Warning }

#[derive(Debug, Clone, Serialize)]
pub struct RuleMeta {
    pub code: &'static str,
    pub title: &'static str,
    pub severity: Severity,
}

pub trait Rule: Sync {
    fn meta(&self) -> RuleMeta;
    fn check(&self, ctx: &Context) -> anyhow::Result<Vec<Finding>>;
}

pub fn rules() -> &'static [&'static dyn Rule];
```

- `lib.rs` exposes `pub mod` for `config`, `context`, `format`, `mcp`,
  `report`, and `rules`, plus top-level re-exports of `Config`, `Context`,
  `LoadOptions`, `SourceFile`, `ReportFormat`, `rules_json`, `check`,
  `check_with_options`, `CheckOptions`, `CheckReport`, and `Summary`.
- Rule codes are unique, non-empty, and use `<topic>.<area>.<rule>` naming.
- `RuleMeta.severity` is the single source of truth. Rules build findings with
  `Finding::new(path, line, message)` (and optional `.with_fix("...")`); the
  runner stamps each finding's `code` and `severity` from the rule metadata
  before sorting. Placeholder code/severity inside a raw finding never
  appears in a report.
- Rule errors propagate as `anyhow::Error` and make the CLI exit `2`.
- A panicking rule is contained: `check_with_options` catches the panic
  per rule and reports it as a rule error naming the rule code and panic
  payload. The CLI exits `2`; the MCP server answers `isError: true` and
  keeps serving. The release profile must not set `panic = "abort"`.
- `ExampleRule` is the test fixture rule: code `__TOPIC__.example.rule`,
  title `Example rule placeholder`, severity `Warning`. For each line
  containing the sentinel `__TOPIC__.example.violation`, it emits one finding
  with that line number (1-based), message `example rule sentinel found`,
  and fix `remove the __TOPIC__.example.violation marker`. A line
  containing `__TOPIC__.example.panic` panics with `example rule panic
  sentinel` before the violation check.

## Report schema

```rust
#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    pub schema_version: &'static str, // "1"
    pub files_checked: usize,
    pub summary: Summary,
    pub findings: Vec<Finding>,
}

pub struct CheckOptions {
    pub only: Vec<String>,
    pub skip: Vec<String>,
}

pub fn check_with_options(
    ctx: &Context,
    options: &CheckOptions,
) -> anyhow::Result<CheckReport>;
pub fn check(ctx: &Context) -> anyhow::Result<CheckReport>;
```

JSON example:

```json
{
  "schema_version": "1",
  "files_checked": 1,
  "summary": { "errors": 0, "warnings": 1 },
  "findings": [
    {
      "code": "document.example.rule",
      "severity": "warning",
      "path": "README.md",
      "line": 3,
      "message": "example rule sentinel found",
      "fix": "remove the document.example.violation marker"
    }
  ]
}
```

Findings sort by `(path, line, code, message)`. `fix` is omitted when absent.
`summary` counts final findings by effective severity.

## Configuration (Phase 3)

File name: `.pjh-style.toml`, discovered from cwd upward; `--config <path>`
overrides discovery. Schema version 1:

```toml
version = 1
ignore = ["vendor/**", "*.generated.md"]

[rules]
disable = ["document.example"]
```

- Unknown keys, empty `rules.disable` entries, and invalid globs exit `2`.
- `ignore` globs apply to directory traversal path display. A directory
  whose display path matches an ignore glob is pruned with its whole
  subtree; explicitly passed files are never pruned.
- Effective rule selection: matches `--only` if given, and matches neither
  `--skip` nor `rules.disable` prefixes.

## Docs and version sync (Phase 4)

Generated repositories include `scripts/check-docs.py`:

- `--write` regenerates `references/rules.md` from `rules --markdown`.
- `--check` exits `1` when `references/rules.md` differs from CLI output or
  when `cli/Cargo.toml` version disagrees with current version references
  (`SKILL.md` `require --min`, README/install examples).
- CI runs `--check`.

## Install and release (Phase 5)

- Generated `install.sh` supports Linux/macOS x86_64/aarch64, `--version`,
  `--bin-dir`, checksum verification with `sha256sum` or `shasum -a 256`.
  `PJH_RELEASE_BASE` overrides the release download base URL, which the
  template self-test uses to install from a local fake release.
- `scripts/bump-version.sh <semver>` updates catalog version references and
  runs the drift check.
- Shared `skill-release.yml` verifies tag equals `Cargo.toml` version before
  building, builds with `--locked`, stages the tree in a runner-temp
  directory, writes the archive and its checksum into the repo-root `dist/`
  (gitignored), uploads only those assets, and uses portable checksum
  tooling. Its version check uses Python 3.11+ `tomllib` and has no
  fallback; `check-docs.py` and `bump-version.sh` fall back to line parsing
  when `tomllib` is unavailable.
- Generated `SKILL.md` distinguishes missing CLI from outdated CLI and gives
  the exact install/upgrade command.

## MCP (Phase 6)

`__CLI_BIN__ mcp` runs a stdio JSON-RPC 2.0 MCP server directly over the
library, with no subprocess calls and no non-JSON-RPC stdout. Initial tools:

- `check`: args `{path?, text?, name?, config?, only?, skip?, strict?,
  format?}`. `config` loads exactly that config file instead of
  discovering `.pjh-style.toml` from the server working directory.
- `rules`: no args, returns metadata JSON.

Tool errors use `isError: true`; notifications receive no response.

## Merge readiness (Phase 8)

Rule modules remain CLI-free, config names are shared (`.pjh-style.toml`),
report schema is versioned, and the MCP adapter calls library APIs. A merged
skill can copy `rules/*.rs` modules and compose domain subcommands/MCP tools
without rewriting rule logic.
