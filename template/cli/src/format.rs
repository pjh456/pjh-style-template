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
            one_line(&finding.path),
            finding.line,
            finding.severity.as_str(),
            one_line(&finding.message),
            finding.code
        ));
        if let Some(fix) = &finding.fix {
            out.push_str(&format!("  fix: {}\n", one_line(fix)));
        }
    }
    out.push_str(&format!(
        "checked {} files: {} error(s), {} warning(s)",
        report.files_checked, report.summary.errors, report.summary.warnings
    ));
    out
}

/// Render one value as a single line: every `\n` becomes the visible `␊`
/// glyph so one finding always stays on exactly one output line.
fn one_line(text: &str) -> String {
    text.replace('\n', "␊")
}

fn render_github(report: &CheckReport) -> String {
    report
        .findings
        .iter()
        .map(|finding| {
            format!(
                "::{level} file={path},line={line}::{message} [{code}]",
                level = finding.severity.as_str(),
                path = escape_github_param(&finding.path),
                line = finding.line,
                message = escape_github_message(&finding.message),
                code = finding.code,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Escape a workflow-command message value: `%`, `\r`, and `\n` are
/// percent-encoded so one finding stays one line.
fn escape_github_message(text: &str) -> String {
    escape_github(text, false)
}

/// Escape a workflow-command parameter value (`file=`): also encodes `:`
/// and `,` so the parameter split survives odd paths.
fn escape_github_param(text: &str) -> String {
    escape_github(text, true)
}

fn escape_github(text: &str, params: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '%' => out.push_str("%25"),
            '\r' => out.push_str("%0D"),
            '\n' => out.push_str("%0A"),
            ':' if params => out.push_str("%3A"),
            ',' if params => out.push_str("%2C"),
            _ => out.push(ch),
        }
    }
    out
}

/// Pretty-printed JSON array of rule metadata, the `rules --json` output.
pub fn rules_json() -> anyhow::Result<String> {
    let metas: Vec<_> = rules().iter().map(|rule| rule.meta()).collect();
    serde_json::to_string_pretty(&metas).context("cannot serialize rules")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{report::Summary, Finding, Severity};

    #[test]
    fn human_output_keeps_each_finding_on_one_line() {
        let report = CheckReport {
            schema_version: "1",
            files_checked: 1,
            summary: Summary {
                errors: 0,
                warnings: 1,
            },
            findings: vec![Finding {
                code: "t.a.r".to_string(),
                severity: Severity::Warning,
                path: "a\nb.md".to_string(),
                line: 2,
                message: "x\ny".to_string(),
                fix: Some("fix\nline".to_string()),
            }],
        };
        assert_eq!(
            render_human(&report),
            "a␊b.md:2: warning: x␊y [t.a.r]\n  fix: fix␊line\n\
             checked 1 files: 0 error(s), 1 warning(s)"
        );
    }

    #[test]
    fn github_output_escapes_message_and_path_values() {
        let report = CheckReport {
            schema_version: "1",
            files_checked: 1,
            summary: Summary {
                errors: 1,
                warnings: 0,
            },
            findings: vec![Finding {
                code: "t.a.r".to_string(),
                severity: Severity::Error,
                path: "a,b:c.md".to_string(),
                line: 2,
                message: "x\ny%z\rw".to_string(),
                fix: None,
            }],
        };
        assert_eq!(
            render_github(&report),
            "::error file=a%2Cb%3Ac.md,line=2::x%0Ay%25z%0Dw [t.a.r]"
        );
    }
}
