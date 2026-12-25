//! Deterministic check report: metadata stamping, sorting, and summary
//! counting. Kept free of CLI parsing so other tools can reuse it.

use serde::Serialize;

use crate::context::Context;
use crate::{rules, Finding, Severity};

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    /// Report schema version; currently `"1"`.
    pub schema_version: &'static str,
    pub files_checked: usize,
    pub summary: Summary,
    pub findings: Vec<Finding>,
}

impl CheckReport {
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.severity == Severity::Error)
    }

    pub fn has_findings(&self) -> bool {
        !self.findings.is_empty()
    }
}

/// Run all registered rules, stamp each finding with the rule metadata,
/// sort findings, and count the summary.
pub fn check(ctx: &Context) -> anyhow::Result<CheckReport> {
    let mut findings = Vec::new();
    for rule in rules() {
        let meta = rule.meta();
        for mut finding in rule.check(ctx)? {
            finding.code = meta.code.to_string();
            finding.severity = meta.severity;
            findings.push(finding);
        }
    }
    findings.sort_by(|left, right| {
        (
            left.path.as_str(),
            left.line,
            left.code.as_str(),
            left.message.as_str(),
        )
            .cmp(&(
                right.path.as_str(),
                right.line,
                right.code.as_str(),
                right.message.as_str(),
            ))
    });
    let mut summary = Summary {
        errors: 0,
        warnings: 0,
    };
    for finding in &findings {
        match finding.severity {
            Severity::Error => summary.errors += 1,
            Severity::Warning => summary.warnings += 1,
        }
    }
    Ok(CheckReport {
        schema_version: "1",
        files_checked: ctx.files().len(),
        summary,
        findings,
    })
}
