//! Deterministic check report: rule filtering, metadata stamping, sorting,
//! and summary counting. Kept free of CLI parsing so other tools can reuse it.

use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};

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
/// metadata, sort findings, and count the summary. A panicking rule is
/// contained and reported as a rule error.
pub fn check_with_options(ctx: &Context, options: &CheckOptions) -> anyhow::Result<CheckReport> {
    let mut findings = Vec::new();
    for rule in rules() {
        let meta = rule.meta();
        if !selected(&meta, options) {
            continue;
        }
        // check takes only shared references, so asserting unwind safety
        // is sound here. The default panic hook prints extra stderr lines
        // around the payload, so silence it for the catch and restore it
        // after; the contained error line below is the only diagnostic.
        let hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        let caught = catch_unwind(AssertUnwindSafe(|| rule.check(ctx)));
        std::panic::set_hook(hook);
        let produced = match caught {
            Ok(result) => result?,
            Err(payload) => {
                anyhow::bail!(
                    "rule {} panicked: {}",
                    meta.code,
                    panic_payload_text(&payload)
                );
            }
        };
        for mut finding in produced {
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

/// Best-effort text of a panic payload for the contained-rule error.
fn panic_payload_text(payload: &Box<dyn Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "no payload text".to_string()
    }
}
