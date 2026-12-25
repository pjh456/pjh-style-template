//! __CLI_BIN__ — CLI for __SKILL_NAME__.

use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use __CRATE_NAME__::{check, Severity};
use semver::Version;

#[derive(Parser)]
#[command(
    name = "__CLI_BIN__",
    version,
    about = "Checks for __SKILL_NAME__"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Check a repository and report findings.
    Check {
        /// Repository root.
        #[arg(default_value = ".")]
        root: PathBuf,
        /// Print findings as JSON.
        #[arg(long)]
        json: bool,
        /// Treat warnings as errors.
        #[arg(long)]
        strict: bool,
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
        Command::Check { root, json, strict } => run_check(&root, json, strict),
        Command::Require { min, json } => run_require(&min, json),
    }
}

fn run_check(root: &Path, json: bool, strict: bool) -> ExitCode {
    let report = check(root);
    if json {
        match serde_json::to_string_pretty(&report) {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("check: cannot serialize report: {error}");
                return ExitCode::from(2);
            }
        }
    } else if report.findings.is_empty() {
        println!("checked {} files: ok", report.files_checked);
    } else {
        for finding in &report.findings {
            let severity = match finding.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            };
            println!(
                "{}:{}: {}: {} [{}]",
                finding.path, finding.line, severity, finding.message, finding.code
            );
        }
        println!(
            "checked {} files: {} finding(s)",
            report.files_checked,
            report.findings.len()
        );
    }
    let failed = report.has_errors() || (strict && report.has_findings());
    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn run_require(min: &str, json: bool) -> ExitCode {
    let current = env!("CARGO_PKG_VERSION");
    let required = match Version::parse(min.trim_start_matches('v')) {
        Ok(version) => version,
        Err(error) => {
            eprintln!("require: invalid version {min:?}: {error}");
            return ExitCode::from(2);
        }
    };
    let actual = match Version::parse(current) {
        Ok(version) => version,
        Err(error) => {
            eprintln!("require: invalid current version {current:?}: {error}");
            return ExitCode::from(2);
        }
    };
    let ok = actual >= required;
    if json {
        println!("{{\"current\":\"{current}\",\"min\":\"{min}\",\"ok\":{ok}}}");
    } else if ok {
        println!("{current} >= {min}: ok");
    } else {
        println!("{current} < {min}: upgrade required");
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
