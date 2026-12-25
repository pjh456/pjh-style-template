//! Shared rendering of check reports and rule metadata. The CLI and the MCP
//! server both call these functions, so both produce byte-identical output.

use anyhow::Context as _;

use crate::{rules, CheckReport};

/// Report output format, shared by the CLI `--format` flag and the MCP
/// `format` argument.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReportFormat {
    /// One line per finding with an optional `fix:` line, then a summary
    /// line; `checked N files: ok` when there are no findings.
    #[default]
    Human,
    /// Pretty-printed `CheckReport` JSON.
    Json,
    /// One GitHub workflow-command line per finding, no summary.
    Github,
}

impl ReportFormat {
    /// Render the report as one string without a trailing newline.
    pub fn render(self, report: &CheckReport) -> anyhow::Result<String> {
        match self {
            ReportFormat::Human => Ok(render_human(report)),
            ReportFormat::Json => {
                serde_json::to_string_pretty(report).context("cannot serialize report")
            }
            ReportFormat::Github => Ok(render_github(report)),
        }
    }
}

fn render_human(report: &CheckReport) -> String {
    if report.findings.is_empty() {
        return format!("checked {} files: ok", report.files_checked);
    }
    let mut out = String::new();
    for finding in &report.findings {
        out.push_str(&format!(
            "{}:{}: {}: {} [{}]\n",
            finding.path,
            finding.line,
            finding.severity.as_str(),
            finding.message,
            finding.code
        ));
        if let Some(fix) = &finding.fix {
            out.push_str(&format!("  fix: {fix}\n"));
        }
    }
    out.push_str(&format!(
        "checked {} files: {} error(s), {} warning(s)",
        report.files_checked, report.summary.errors, report.summary.warnings
    ));
    out
}

fn render_github(report: &CheckReport) -> String {
    report
        .findings
        .iter()
        .map(|finding| {
            format!(
                "::{level} file={path},line={line}::{message} [{code}]",
                level = finding.severity.as_str(),
                path = finding.path,
                line = finding.line,
                message = finding.message,
                code = finding.code,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Pretty-printed JSON array of rule metadata, the `rules --json` output.
pub fn rules_json() -> anyhow::Result<String> {
    let metas: Vec<_> = rules().iter().map(|rule| rule.meta()).collect();
    serde_json::to_string_pretty(&metas).context("cannot serialize rules")
}
