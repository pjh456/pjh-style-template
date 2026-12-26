//! Example rule showing the required shape. Replace or delete it.

use crate::{Context, Finding, Rule, RuleMeta, Severity};

pub struct ExampleRule;

impl Rule for ExampleRule {
    fn meta(&self) -> RuleMeta {
        RuleMeta {
            code: "__TOPIC__.example.rule",
            title: "Example rule placeholder",
            severity: Severity::Warning,
        }
    }

    fn check(&self, ctx: &Context) -> anyhow::Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for file in ctx.files() {
            let path = file.path().to_string_lossy().replace('\\', "/");
            for (index, line) in file.text().lines().enumerate() {
                if line.contains("__TOPIC__.example.panic") {
                    panic!("example rule panic sentinel");
                }
                if line.contains("__TOPIC__.example.violation") {
                    findings.push(
                        Finding::new(path.clone(), index + 1, "example rule sentinel found")
                            .with_fix("remove the __TOPIC__.example.violation marker"),
                    );
                }
            }
        }
        Ok(findings)
    }
}
