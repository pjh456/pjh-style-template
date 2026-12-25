//! __CLI_BIN__ — CLI for __SKILL_NAME__.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context as _;
use clap::{Parser, Subcommand, ValueEnum};
use semver::Version;
use __CRATE_NAME__::{
    check_with_options, rules, rules_markdown, CheckOptions, Config, Context, LoadOptions,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
enum Format {
    #[default]
    Human,
    Json,
    Github,
}

/// Output-side check arguments, bundled to keep `run_check` compact.
struct CheckArgs<'a> {
    /// `Some(name)`: read one document from stdin under this logical name.
    stdin: Option<&'a str>,
    format: Format,
    json: bool,
    strict: bool,
}

#[derive(Parser)]
#[command(name = "__CLI_BIN__", version, about = "Checks for __SKILL_NAME__")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check the given files or directories and report findings.
    Check {
        /// Files or directories to check; defaults to the current directory.
        #[arg(conflicts_with = "stdin")]
        paths: Vec<PathBuf>,
        /// Read one UTF-8 document from stdin instead of paths.
        #[arg(long)]
        stdin: bool,
        /// Logical path for the stdin document; requires --stdin.
        #[arg(long, requires = "stdin", default_value = "<stdin>")]
        name: String,
        /// Run only rules whose code starts with this prefix; repeatable.
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        only: Vec<String>,
        /// Skip rules whose code starts with this prefix; repeatable.
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        skip: Vec<String>,
        /// Load this config file instead of discovering .pjh-style.toml.
        #[arg(long, value_name = "PATH")]
        config: Option<PathBuf>,
        /// Output format: human, json, or github.
        #[arg(long, value_enum, default_value_t)]
        format: Format,
        /// Shorthand for --format json.
        #[arg(long, conflicts_with = "format")]
        json: bool,
        /// Treat warnings as errors.
        #[arg(long)]
        strict: bool,
    },
    /// List registered rules.
    Rules {
        /// Print the rule table as Markdown.
        #[arg(long, conflicts_with = "json")]
        markdown: bool,
        /// Print rule metadata as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Fail when this binary is older than the required version.
    Require {
        /// Minimum supported version, for example 0.1.0.
        #[arg(long)]
        min: String,
        /// Print the result as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Command::Check {
            paths,
            stdin,
            name,
            only,
            skip,
            config,
            format,
            json,
            strict,
        } => {
            let config = match load_config(config.as_deref()) {
                Ok(config) => config,
                Err(error) => return fail(&error),
            };
            let mut options = CheckOptions { only, skip };
            options.skip.extend(config.disable);
            let load = LoadOptions {
                ignore: config.ignore,
            };
            let args = CheckArgs {
                stdin: stdin.then_some(name.as_str()),
                format,
                json,
                strict,
            };
            match run_check(&paths, &load, options, args) {
                Ok(code) => code,
                Err(error) => fail(&error),
            }
        }
        Command::Rules { markdown, json } => run_rules(markdown, json),
        Command::Require { min, json } => run_require(&min, json),
    }
}

/// Print one diagnostic line and exit with the argument-error code.
/// Embedded newlines (e.g. TOML parse errors) collapse to spaces so the
/// diagnostic stays a single line.
fn fail(error: &anyhow::Error) -> ExitCode {
    let text = format!("{error:#}").replace(['\r', '\n'], " ");
    eprintln!("error: {text}");
    ExitCode::from(2)
}

/// Write one line to stdout, exiting quietly on a closed pipe (`| head`).
fn emit(line: &str) {
    emit_raw(&format!("{line}\n"));
}

fn emit_raw(text: &str) {
    let stdout = io::stdout();
    let mut out = stdout.lock();
    match out.write_all(text.as_bytes()) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => std::process::exit(0),
        Err(error) => {
            eprintln!("error: cannot write output: {error}");
            std::process::exit(2);
        }
    }
}

/// Load the explicit `--config` file, or discover `.pjh-style.toml` from the
/// working directory upward; an empty config when none is found.
fn load_config(path: Option<&Path>) -> anyhow::Result<Config> {
    match path {
        Some(path) => Config::load(path),
        None => {
            let cwd = std::env::current_dir().context("cannot resolve the working directory")?;
            Ok(Config::discover(&cwd)?.unwrap_or_default())
        }
    }
}

fn run_check(
    paths: &[PathBuf],
    load: &LoadOptions,
    options: CheckOptions,
    args: CheckArgs<'_>,
) -> anyhow::Result<ExitCode> {
    let ctx = match args.stdin {
        Some(name) => {
            let mut text = String::new();
            io::stdin()
                .read_to_string(&mut text)
                .context("cannot read stdin as UTF-8 text")?;
            Context::from_text(name, text)
        }
        None => {
            let paths = if paths.is_empty() {
                vec![PathBuf::from(".")]
            } else {
                paths.to_vec()
            };
            Context::from_paths(&paths, load)?
        }
    };
    let report = check_with_options(&ctx, &options)?;
    let json = args.json || args.format == Format::Json;
    if json {
        let text = serde_json::to_string_pretty(&report).context("cannot serialize report")?;
        emit(&text);
    } else if args.format == Format::Github {
        for finding in &report.findings {
            emit(&format!(
                "::{level} file={path},line={line}::{message} [{code}]",
                level = finding.severity.as_str(),
                path = finding.path,
                line = finding.line,
                message = finding.message,
                code = finding.code,
            ));
        }
    } else if report.findings.is_empty() {
        emit(&format!("checked {} files: ok", report.files_checked));
    } else {
        for finding in &report.findings {
            emit(&format!(
                "{}:{}: {}: {} [{}]",
                finding.path,
                finding.line,
                finding.severity.as_str(),
                finding.message,
                finding.code
            ));
            if let Some(fix) = &finding.fix {
                emit(&format!("  fix: {fix}"));
            }
        }
        emit(&format!(
            "checked {} files: {} error(s), {} warning(s)",
            report.files_checked, report.summary.errors, report.summary.warnings
        ));
    }
    let failed = report.has_errors() || (args.strict && report.has_findings());
    Ok(if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn run_rules(markdown: bool, json: bool) -> ExitCode {
    if markdown {
        emit_raw(&rules_markdown());
        return ExitCode::SUCCESS;
    }
    if json {
        let metas: Vec<_> = rules().iter().map(|rule| rule.meta()).collect();
        match serde_json::to_string_pretty(&metas) {
            Ok(text) => emit(&text),
            Err(error) => {
                eprintln!("error: cannot serialize rules: {error}");
                return ExitCode::from(2);
            }
        }
        return ExitCode::SUCCESS;
    }
    for rule in rules() {
        let meta = rule.meta();
        emit(&format!(
            "{}: {} ({})",
            meta.code,
            meta.title,
            meta.severity.as_str()
        ));
    }
    ExitCode::SUCCESS
}

fn run_require(min: &str, json: bool) -> ExitCode {
    let current = env!("CARGO_PKG_VERSION");
    let trimmed = min.strip_prefix('v').unwrap_or(min);
    let required = match Version::parse(trimmed) {
        Ok(version) => version,
        Err(error) => {
            eprintln!("error: invalid version {min:?}: {error}");
            return ExitCode::from(2);
        }
    };
    let actual = match Version::parse(current) {
        Ok(version) => version,
        Err(error) => {
            eprintln!("error: invalid current version {current:?}: {error}");
            return ExitCode::from(2);
        }
    };
    let ok = actual >= required;
    if json {
        let payload = serde_json::json!({ "current": current, "min": min, "ok": ok });
        emit(&payload.to_string());
    } else if ok {
        emit(&format!("{current} >= {min}: ok"));
    } else {
        emit(&format!(
            "{current} < {min}: upgrade required, see {}",
            env!("CARGO_PKG_REPOSITORY")
        ));
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
