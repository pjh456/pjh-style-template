//! Rule library for __SKILL_NAME__.
//!
//! The binary in `main.rs` is a thin argument parser over this crate, so
//! rules stay unit-testable and other tools can embed them.

use serde::Serialize;

pub mod config;
pub mod context;
pub mod format;
pub mod mcp;
pub mod report;
pub mod rules;

pub use config::Config;
pub use context::{Context, LoadOptions, SourceFile};
pub use format::{rules_json, ReportFormat};
pub use report::{check, check_with_options, CheckOptions, CheckReport, Summary};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    /// Lowercase name used in human, GitHub, and JSON output.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RuleMeta {
    pub code: &'static str,
    pub title: &'static str,
    pub severity: Severity,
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
    /// Build a raw finding. The runner stamps `code` and `severity` from the
    /// rule metadata, so rules never set them here.
    pub fn new(path: impl Into<String>, line: usize, message: impl Into<String>) -> Self {
        Finding {
            code: String::new(),
            severity: Severity::Warning,
            path: path.into(),
            line,
            message: message.into(),
            fix: None,
        }
    }

    pub fn with_fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

pub trait Rule: Sync {
    fn meta(&self) -> RuleMeta;
    fn check(&self, ctx: &Context) -> anyhow::Result<Vec<Finding>>;
}

pub fn rules() -> &'static [&'static dyn Rule] {
    rules::all()
}

/// Render the registered rules as a Markdown table for `references/rules.md`.
pub fn rules_markdown() -> String {
    let mut out = String::from("| Code | Rule | Severity |\n| --- | --- | --- |\n");
    for rule in rules() {
        let meta = rule.meta();
        out.push_str(&format!(
            "| `{}` | {} | {} |\n",
            meta.code,
            meta.title,
            meta.severity.as_str()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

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
    fn finding_new_leaves_meta_to_the_runner() {
        let finding = Finding::new("README.md", 3, "bad value").with_fix("replace the value");
        assert_eq!(finding.path, "README.md");
        assert_eq!(finding.line, 3);
        assert_eq!(finding.message, "bad value");
        assert_eq!(finding.fix.as_deref(), Some("replace the value"));
        assert!(finding.code.is_empty(), "runner stamps the code");
    }

    #[test]
    fn check_stamps_meta_sorts_and_summarizes() {
        let ctx = Context::from_text(
            "doc.md",
            "clean\n__TOPIC__.example.violation one\nmore\n__TOPIC__.example.violation two\n",
        );
        let report = check(&ctx).expect("check runs");
        assert_eq!(report.schema_version, "1");
        assert_eq!(report.files_checked, 1);
        assert_eq!(report.summary.errors, 0);
        assert_eq!(report.summary.warnings, 2);
        assert_eq!(report.findings.len(), 2);
        assert_eq!(report.findings[0].line, 2);
        assert_eq!(report.findings[1].line, 4);
        for finding in &report.findings {
            assert_eq!(finding.code, "__TOPIC__.example.rule");
            assert_eq!(finding.severity, Severity::Warning);
            assert_eq!(finding.message, "example rule sentinel found");
            assert_eq!(
                finding.fix.as_deref(),
                Some("remove the __TOPIC__.example.violation marker")
            );
        }
        assert!(report.has_findings());
        assert!(!report.has_errors());
    }

    #[test]
    fn check_with_options_filters_rules() {
        let ctx = Context::from_text("doc.md", "__TOPIC__.example.violation\n");
        let findings = |only: Vec<String>, skip: Vec<String>| {
            check_with_options(
                &ctx,
                &CheckOptions {
                    only,
                    skip: skip.clone(),
                },
            )
            .expect("check runs")
        };
        assert_eq!(
            findings(vec!["__TOPIC__".into()], Vec::new())
                .findings
                .len(),
            1
        );
        assert_eq!(
            findings(vec!["nomatch".into()], Vec::new()).findings.len(),
            0
        );
        assert_eq!(
            findings(Vec::new(), vec!["__TOPIC__".into()])
                .findings
                .len(),
            0
        );
        assert_eq!(
            findings(vec!["__TOPIC__".into()], vec!["__TOPIC__".into()])
                .findings
                .len(),
            0
        );
    }
}
