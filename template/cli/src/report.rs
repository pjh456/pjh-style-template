//! Deterministic check report: rule filtering, metadata stamping, sorting,
//! and summary counting. Kept free of CLI parsing so other tools can reuse it.

use serde::Serialize;

use crate::context::Context;
use crate::{rules, Finding, RuleMeta, Severity};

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

#[derive(Debug, Clone, Default)]
pub struct CheckOptions {
    /// Run only rules whose code starts with every prefix listed here.
    pub only: Vec<String>,
    /// Skip rules whose code starts with any prefix listed here.
    pub skip: Vec<String>,
}

/// Run all registered rules with default options.
pub fn check(ctx: &Context) -> anyhow::Result<CheckReport> {
    check_with_options(ctx, &CheckOptions::default())
}

/// Run the rules selected by `options`, stamp each finding with the rule
/// metadata, sort findings, and count the summary.
pub fn check_with_options(ctx: &Context, options: &CheckOptions) -> anyhow::Result<CheckReport> {
    let mut findings = Vec::new();
    for rule in rules() {
        let meta = rule.meta();
        if !selected(&meta, options) {
            continue;
        }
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

/// A rule runs when it matches every `only` prefix (if any) and no `skip`
/// prefix. Matching is `code.starts_with(prefix)`.
fn selected(meta: &RuleMeta, options: &CheckOptions) -> bool {
    options
        .only
        .iter()
        .all(|prefix| meta.code.starts_with(prefix.as_str()))
        && options
            .skip
            .iter()
            .all(|prefix| !meta.code.starts_with(prefix.as_str()))
}
