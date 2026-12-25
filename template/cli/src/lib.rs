//! Rule library for __SKILL_NAME__.
//!
//! The binary in `main.rs` is a thin argument parser over this crate, so
//! rules stay unit-testable and other tools can embed them.

use serde::Serialize;
use std::path::Path;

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

/// Run all rules against `root` and collect findings.
///
/// Replace this stub with the first rules for __SKILL_NAME__.
pub fn check(_root: &Path) -> CheckReport {
    CheckReport::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_report_passes() {
        let report = CheckReport::default();
        assert!(!report.has_errors());
        assert!(!report.has_findings());
    }
}
