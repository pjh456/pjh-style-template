//! Rule library for __SKILL_NAME__.
//!
//! The binary in `main.rs` is a thin argument parser over this crate, so
//! rules stay unit-testable and other tools can embed them.

use serde::Serialize;

pub mod context;
pub mod rules;

pub use context::{Context, LoadOptions, SourceFile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub code: String,
    pub severity: Severity,
    pub path: String,
    pub line: usize,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

impl Finding {
    pub fn new(
        code: impl Into<String>,
        severity: Severity,
        path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Finding {
            code: code.into(),
            severity,
            path: path.into(),
            line,
            message: message.into(),
            fix: None,
        }
    }

    pub fn error(
        code: impl Into<String>,
        path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self::new(code, Severity::Error, path, line, message)
    }

    pub fn warning(
        code: impl Into<String>,
        path: impl Into<String>,
        line: usize,
        message: impl Into<String>,
    ) -> Self {
        Self::new(code, Severity::Warning, path, line, message)
    }

    pub fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RuleMeta {
    pub code: &'static str,
    pub title: &'static str,
    pub severity: Severity,
}

pub trait Rule: Sync {
    fn meta(&self) -> RuleMeta;
    fn check(&self, ctx: &Context) -> Vec<Finding>;
}

#[derive(Debug, Default, Serialize)]
pub struct CheckReport {
    pub files_checked: usize,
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

pub fn rules() -> &'static [&'static dyn Rule] {
    rules::all()
}

/// Run all registered rules against `ctx` and collect findings.
pub fn check(ctx: &Context) -> CheckReport {
    let mut report = CheckReport {
        files_checked: ctx.files().len(),
        findings: Vec::new(),
    };
    for rule in rules() {
        report.findings.extend(rule.check(ctx));
    }
    report
}

/// Render the registered rules as a Markdown table for `references/rules.md`.
pub fn rules_markdown() -> String {
    let mut out = String::from("| Code | Rule | Severity |\n| --- | --- | --- |\n");
    for rule in rules() {
        let meta = rule.meta();
        let severity = match meta.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        out.push_str(&format!(
            "| `{}` | {} | {} |\n",
            meta.code, meta.title, severity
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn empty_report_passes() {
        let report = CheckReport::default();
        assert!(!report.has_errors());
        assert!(!report.has_findings());
    }

    #[test]
    fn registry_has_unique_codes() {
        let mut codes = BTreeSet::new();
        for rule in rules() {
            let meta = rule.meta();
            assert!(!meta.code.is_empty());
            assert!(!meta.title.is_empty());
            assert!(
                codes.insert(meta.code),
                "duplicate rule code: {}",
                meta.code
            );
        }
    }

    #[test]
    fn rules_markdown_lists_registered_codes() {
        let markdown = rules_markdown();
        for rule in rules() {
            assert!(markdown.contains(rule.meta().code));
        }
    }

    #[test]
    fn findings_set_severity_and_fix() {
        let finding = Finding::error("example.rule", "README.md", 3, "bad value")
            .with_fix("replace the value");
        assert_eq!(finding.severity, Severity::Error);
        assert_eq!(finding.fix.as_deref(), Some("replace the value"));
        let report = CheckReport {
            files_checked: 1,
            findings: vec![finding],
        };
        assert!(report.has_errors());
    }
}
